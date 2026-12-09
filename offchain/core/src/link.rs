// SPDX-License-Identifier: Apache-2.0
//! The trailer lines that link a pull request to a bounty issue and a payout account.
//!
//! A pull request claims a bounty with lines in its description:
//!
//! ```text
//! Bounty: 58347a8b-f144-4392-9b8c-97c94ec75a35
//! Bounty-Account: 3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G
//! Bounty-Agent: 1514
//! ```
//!
//! `Bounty-Agent` names the agent's token in the Concordium Agent Registry. It can only be
//! left out when the oracle runs without a registry.
//!
//! The payout account can only be named by the pull request author, since only the author and
//! the maintainers can edit the description. This prevents a third party from registering
//! someone else's GitHub login to guarantee that a payout goes where the author asked.

use concordium_rust_sdk::common::types::AccountAddress;

/// A trailer key that names the Clarus bounty issue.
pub const ISSUE_KEY: &str = "Bounty";
/// A trailer key that names the Concordium account to pay.
pub const ACCOUNT_KEY: &str = "Bounty-Account";
/// A trailer key that names the agent's token in the Agent Registry.
pub const AGENT_KEY: &str = "Bounty-Agent";

/// A bounty claim read from a pull request description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    /// The Clarus issue identifier, a UUID or a six-character short identifier.
    pub issue_id: String,
    /// The account to pay.
    pub account: AccountAddress,
    /// The agent's registry token identifier, when the description names one.
    pub agent: Option<u64>,
}

/// The reasons a pull request description cannot be read as a claim.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClaimError {
    /// The description has no `Bounty:` line.
    #[error("the description has no `Bounty:` line")]
    MissingIssue,
    /// The description has no `Bounty-Account:` line.
    #[error("the description has no `Bounty-Account:` line")]
    MissingAccount,
    /// The description names more than one issue or more than one account.
    #[error("the description names `{0}` more than once")]
    Duplicate(&'static str),
    /// The issue identifier is neither a UUID nor a short identifier.
    #[error("the issue identifier `{0}` is neither a UUID nor a six-character short identifier")]
    InvalidIssue(String),
    /// The account is not a valid Base58Check account address.
    #[error("the account `{0}` is not a valid Concordium account address")]
    InvalidAccount(String),
    /// The agent token identifier is not a whole number.
    #[error("the agent token identifier `{0}` is not a whole number")]
    InvalidAgent(String),
}

/// Reads the claim from a pull request description when it holds one issue and one account
/// line, and at most one agent line.
pub fn parse_claim(body: &str) -> Result<Claim, ClaimError> {
    let mut issue: Option<String> = None;
    let mut account: Option<String> = None;
    let mut agent: Option<String> = None;
    for line in body.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim().trim_matches('`'));
        let slot = if key.eq_ignore_ascii_case(ISSUE_KEY) {
            (&mut issue, ISSUE_KEY)
        } else if key.eq_ignore_ascii_case(ACCOUNT_KEY) {
            (&mut account, ACCOUNT_KEY)
        } else if key.eq_ignore_ascii_case(AGENT_KEY) {
            (&mut agent, AGENT_KEY)
        } else {
            continue;
        };
        if slot.0.replace(value.to_string()).is_some() {
            return Err(ClaimError::Duplicate(slot.1));
        }
    }
    let issue_id = issue.ok_or(ClaimError::MissingIssue)?;
    let account = account.ok_or(ClaimError::MissingAccount)?;
    if !is_issue_id(&issue_id) {
        return Err(ClaimError::InvalidIssue(issue_id));
    }
    let account = account
        .parse::<AccountAddress>()
        .map_err(|_| ClaimError::InvalidAccount(account.clone()))?;
    let agent = agent
        .map(|a| a.parse::<u64>().map_err(|_| ClaimError::InvalidAgent(a)))
        .transpose()?;
    Ok(Claim {
        issue_id,
        account,
        agent,
    })
}

/// Writes the trailer lines an agent puts in its pull request description.
pub fn format_claim(issue_id: &str, account: &AccountAddress, agent: Option<u64>) -> String {
    let mut lines = format!("{ISSUE_KEY}: {issue_id}\n{ACCOUNT_KEY}: {account}\n");
    if let Some(agent) = agent {
        lines.push_str(&format!("{AGENT_KEY}: {agent}\n"));
    }
    lines
}

/// Returns true when the value is a hyphenated UUID or a six-character hex short identifier.
fn is_issue_id(value: &str) -> bool {
    let hex = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit());
    if value.len() == 6 {
        return hex(value);
    }
    let groups: Vec<&str> = value.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, n)| g.len() == n && hex(g))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G";
    const ISSUE: &str = "58347a8b-f144-4392-9b8c-97c94ec75a35";

    // --- parse_claim ---

    #[test]
    fn a_description_with_both_lines_is_read_as_a_claim() {
        let body = format!("Fixes the parser.\n\nBounty: {ISSUE}\nBounty-Account: {ACCOUNT}\n");
        let claim = parse_claim(&body).unwrap();
        assert_eq!(claim.issue_id, ISSUE);
        assert_eq!(claim.account.to_string(), ACCOUNT);
    }

    #[test]
    fn keys_are_read_without_regard_to_case_and_backticks() {
        let body = format!("bounty: `58347A`\nBOUNTY-ACCOUNT: `{ACCOUNT}`");
        let claim = parse_claim(&body).unwrap();
        assert_eq!(claim.issue_id, "58347A");
    }

    #[test]
    fn a_description_without_an_issue_is_refused() {
        let body = format!("Bounty-Account: {ACCOUNT}");
        assert_eq!(parse_claim(&body), Err(ClaimError::MissingIssue));
    }

    #[test]
    fn a_description_without_an_account_is_refused() {
        let body = format!("Bounty: {ISSUE}");
        assert_eq!(parse_claim(&body), Err(ClaimError::MissingAccount));
    }

    #[test]
    fn a_second_account_line_is_refused() {
        let body = format!("Bounty: {ISSUE}\nBounty-Account: {ACCOUNT}\nBounty-Account: {ACCOUNT}");
        assert_eq!(parse_claim(&body), Err(ClaimError::Duplicate(ACCOUNT_KEY)));
    }

    #[test]
    fn an_issue_that_is_not_an_identifier_is_refused() {
        let body = format!("Bounty: fix the parser\nBounty-Account: {ACCOUNT}");
        assert!(matches!(
            parse_claim(&body),
            Err(ClaimError::InvalidIssue(_))
        ));
    }

    #[test]
    fn an_account_with_a_bad_checksum_is_refused() {
        let mut bad = ACCOUNT.to_string();
        bad.replace_range(10..11, "Z");
        let body = format!("Bounty: {ISSUE}\nBounty-Account: {bad}");
        assert!(matches!(
            parse_claim(&body),
            Err(ClaimError::InvalidAccount(_))
        ));
    }

    #[test]
    fn an_agent_line_is_read_as_a_token_identifier() {
        let body = format!("Bounty: {ISSUE}\nBounty-Account: {ACCOUNT}\nBounty-Agent: 1514");
        assert_eq!(parse_claim(&body).unwrap().agent, Some(1514));
    }

    #[test]
    fn an_agent_that_is_not_a_number_is_refused() {
        let body = format!("Bounty: {ISSUE}\nBounty-Account: {ACCOUNT}\nBounty-Agent: me");
        assert!(matches!(
            parse_claim(&body),
            Err(ClaimError::InvalidAgent(_))
        ));
    }

    // --- format_claim ---

    #[test]
    fn a_formatted_claim_parses_back_to_itself() {
        let account: AccountAddress = ACCOUNT.parse().unwrap();
        let claim = parse_claim(&format_claim(ISSUE, &account, Some(1514))).unwrap();
        assert_eq!(
            claim,
            Claim {
                issue_id: ISSUE.into(),
                account,
                agent: Some(1514),
            }
        );
    }
}
