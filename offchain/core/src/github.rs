// SPDX-License-Identifier: Apache-2.0
//! A client for the GitHub REST API, used to find merged pull requests.

use anyhow::Context;
use serde::Deserialize;

/// A GitHub client bound to one repository.
#[derive(Clone)]
pub struct Github {
    http: reqwest::Client,
    api: String,
    repo: String,
    token: Option<String>,
}

/// A merged pull request, with the fields the oracle reads.
#[derive(Debug, Clone, PartialEq)]
pub struct MergedPull {
    /// The pull request number.
    pub number: u64,
    /// The GitHub login of the author.
    pub author: String,
    /// The description, empty when the author left it blank.
    pub body: String,
    /// The pull request page.
    pub url: String,
    /// The time it was merged.
    pub merged_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize)]
struct Pull {
    number: u64,
    user: User,
    body: Option<String>,
    html_url: String,
    merged_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Deserialize)]
struct User {
    login: String,
}

impl Github {
    /// Creates a client for `repo`, written `owner/name`.
    ///
    /// A token is only needed for a private repository or a higher rate limit.
    pub fn new(api: String, repo: String, token: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("agent-pr-bounties-oracle")
            .build()
            .expect("a reqwest client with a user agent can always be built");
        Self {
            http,
            api,
            repo,
            token,
        }
    }

    /// Returns the merged pull requests among the `count` most recently updated closed ones.
    pub async fn recently_merged(&self, count: u8) -> anyhow::Result<Vec<MergedPull>> {
        let url = format!(
            "{}/repos/{}/pulls?state=closed&sort=updated&direction=desc&per_page={count}",
            self.api, self.repo
        );
        let mut request = self
            .http
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let pulls: Vec<Pull> = request
            .send()
            .await
            .context("the GitHub pull request list could not be fetched")?
            .error_for_status()?
            .json()
            .await
            .context("the GitHub pull request list has an unexpected shape")?;
        Ok(merged(pulls))
    }
}

/// Keeps the merged pull requests, oldest merge first, to pay them in the order they landed.
fn merged(pulls: Vec<Pull>) -> Vec<MergedPull> {
    let mut merged: Vec<MergedPull> = pulls
        .into_iter()
        .filter_map(|p| {
            Some(MergedPull {
                merged_at: p.merged_at?,
                number: p.number,
                author: p.user.login,
                body: p.body.unwrap_or_default(),
                url: p.html_url,
            })
        })
        .collect();
    merged.sort_by_key(|p| p.merged_at);
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- merged ---

    #[test]
    fn closed_pull_requests_that_were_not_merged_are_dropped() {
        let pulls: Vec<Pull> = serde_json::from_str(
            r#"[
                {"number": 3, "user": {"login": "a"}, "body": null, "html_url": "u3", "merged_at": "2026-12-09T10:00:00Z"},
                {"number": 2, "user": {"login": "b"}, "body": "x", "html_url": "u2", "merged_at": null},
                {"number": 1, "user": {"login": "c"}, "body": "y", "html_url": "u1", "merged_at": "2026-12-08T10:00:00Z"}
            ]"#,
        )
        .unwrap();
        let numbers: Vec<u64> = merged(pulls).iter().map(|p| p.number).collect();
        assert_eq!(numbers, vec![1, 3]);
    }
}
