// SPDX-License-Identifier: Apache-2.0
//! A client for the Clarus MCP endpoint, the public API of the Clarus issue tracker.
//!
//! Each call is one stateless JSON-RPC `tools/call` request. The endpoint answers with either
//! a JSON body or a server-sent event stream that carries one JSON-RPC message, and the tool
//! result is a JSON document inside the first text content item.

use anyhow::{anyhow, bail, Context};
use serde::Deserialize;
use serde_json::{json, Value};

/// A protocol version the Clarus endpoint answered `initialize` with on 9 December 2026.
pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";

/// A Clarus client bound to one workspace.
#[derive(Clone)]
pub struct Clarus {
    http: reqwest::Client,
    url: String,
    api_key: String,
    workspace: String,
}

/// A Clarus issue, with the fields the oracle reads.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// The issue UUID.
    pub id: String,
    /// The six-character identifier shown in the app.
    pub short_id: String,
    /// The issue title.
    pub title: String,
    /// The status, for example `TODO` or `DONE`.
    pub status: String,
    /// The project the issue belongs to.
    pub project_id: Option<String>,
    /// The label names on the issue.
    #[serde(default)]
    pub labels: Vec<String>,
}

#[derive(Deserialize)]
struct SearchResult {
    issues: Vec<Issue>,
}

impl Clarus {
    /// Creates a client for one workspace of the endpoint at `url`.
    pub fn new(url: String, api_key: String, workspace: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            url,
            api_key,
            workspace,
        }
    }

    /// Returns one issue by UUID or short identifier.
    pub async fn get_issue(&self, issue_id: &str) -> anyhow::Result<Issue> {
        let value = self
            .call("get_issue", json!({ "issueId": issue_id }))
            .await?;
        serde_json::from_value(value).context("the Clarus issue has an unexpected shape")
    }

    /// Returns the issues of a project that match `query` and carry the label `label`.
    ///
    /// The search returns issues without their labels, so each match is read again in full.
    pub async fn labelled_issues(
        &self,
        project_id: &str,
        query: &str,
        label: &str,
    ) -> anyhow::Result<Vec<Issue>> {
        let found: SearchResult = serde_json::from_value(
            self.call(
                "search_issues",
                json!({ "projectId": project_id, "query": query, "limit": 50 }),
            )
            .await?,
        )
        .context("the Clarus search result has an unexpected shape")?;
        let mut issues = Vec::new();
        for summary in found.issues {
            let issue = self.get_issue(&summary.id).await?;
            if issue.labels.iter().any(|l| l.eq_ignore_ascii_case(label)) {
                issues.push(issue);
            }
        }
        Ok(issues)
    }

    /// Posts a comment on an issue.
    pub async fn comment(&self, issue_id: &str, content: &str) -> anyhow::Result<()> {
        self.call(
            "add_issue_comment",
            json!({ "issueId": issue_id, "content": content }),
        )
        .await
        .map(drop)
    }

    /// Moves an issue to `status`.
    pub async fn set_status(&self, issue_id: &str, status: &str) -> anyhow::Result<()> {
        self.call(
            "set_issue_status",
            json!({ "issueId": issue_id, "status": status }),
        )
        .await
        .map(drop)
    }

    /// Calls one Clarus tool and returns its JSON result.
    async fn call(&self, tool: &str, mut arguments: Value) -> anyhow::Result<Value> {
        arguments["workspace"] = Value::String(self.workspace.clone());
        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        let response = self
            .http
            .post(&self.url)
            .bearer_auth(&self.api_key)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", MCP_PROTOCOL_VERSION)
            .json(&request)
            .send()
            .await
            .with_context(|| format!("the Clarus call `{tool}` could not be sent"))?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            bail!("the Clarus call `{tool}` returned HTTP {status}");
        }
        tool_result(&body).with_context(|| format!("the Clarus call `{tool}` failed"))
    }
}

/// Reads the tool result from a JSON-RPC response, given as JSON or as an event stream.
pub fn tool_result(body: &str) -> anyhow::Result<Value> {
    let message: Value = match body.trim_start().starts_with('{') {
        true => serde_json::from_str(body)?,
        false => {
            let data: String = body
                .lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .map(str::trim_start)
                .collect::<Vec<_>>()
                .join("\n");
            serde_json::from_str(&data).context("the event stream carries no JSON-RPC message")?
        }
    };
    if let Some(error) = message.get("error") {
        bail!("JSON-RPC error: {error}");
    }
    let result = message
        .get("result")
        .ok_or_else(|| anyhow!("the JSON-RPC message has no result"))?;
    let text = result["content"]
        .as_array()
        .and_then(|items| items.iter().find_map(|item| item["text"].as_str()))
        .ok_or_else(|| anyhow!("the tool result has no text content"))?;
    if result["isError"].as_bool() == Some(true) {
        bail!("{text}");
    }
    Ok(serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- tool_result ---

    #[test]
    fn a_result_in_an_event_stream_is_read() {
        let body = "event: message\ndata: {\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"id\\\":\\\"a\\\"}\"}]},\"jsonrpc\":\"2.0\",\"id\":1}\n\n";
        assert_eq!(tool_result(body).unwrap(), json!({ "id": "a" }));
    }

    #[test]
    fn a_result_in_a_json_body_is_read() {
        let body = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"success\":true}"}]}}"#;
        assert_eq!(tool_result(body).unwrap(), json!({ "success": true }));
    }

    #[test]
    fn a_tool_error_is_returned_as_an_error() {
        let body = r#"{"jsonrpc":"2.0","id":1,"result":{"isError":true,"content":[{"type":"text","text":"Issue not found"}]}}"#;
        assert_eq!(
            tool_result(body).unwrap_err().to_string(),
            "Issue not found"
        );
    }

    #[test]
    fn a_json_rpc_error_is_returned_as_an_error() {
        let body = r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32602,"message":"bad"}}"#;
        assert!(tool_result(body).is_err());
    }

    #[test]
    fn an_issue_from_clarus_is_read_with_its_labels() {
        let issue: Issue = serde_json::from_value(json!({
            "id": "58347a8b-f144-4392-9b8c-97c94ec75a35",
            "shortId": "58347A",
            "title": "Build the off-chain service and agent CLI",
            "status": "TODO",
            "projectId": "f651c2ca-321a-421e-87e2-c8694840c074",
            "labels": ["off-chain"],
            "assignee": "ignored",
        }))
        .unwrap();
        assert_eq!(issue.labels, vec!["off-chain"]);
    }
}
