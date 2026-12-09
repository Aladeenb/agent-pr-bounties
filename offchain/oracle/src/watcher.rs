// SPDX-License-Identifier: Apache-2.0
//! The loop that pays merged pull requests.
//!
//! A merged pull request is paid only when its description claims a bounty, the payout
//! account is verified, and the Clarus issue carries the bounty label, sits in the configured
//! project and is not yet done. A payout is recorded before Clarus is told, so a Clarus
//! failure can never lead to a second payout for the same pull request.

use crate::App;
use bounty_core::{
    api::Payout,
    escrow::PayoutArgs,
    github::MergedPull,
    link::{self, ClaimError},
    registry::Agent,
};
use concordium_rust_sdk::common::types::AccountAddress;
use std::{sync::Arc, time::Duration};

/// The number of recently updated closed pull requests read on each pass.
const PULLS_PER_PASS: u8 = 50;

/// The outcome of looking at one merged pull request.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The pull request was paid in this pass.
    Paid(String),
    /// The pull request was paid in an earlier pass.
    AlreadyPaid,
    /// The pull request claims no bounty.
    NoClaim,
    /// The pull request claims a bounty that cannot be paid, for the stated reason.
    Refused(String),
}

/// Runs a pass every poll interval, logging a failed pass and carrying on.
pub async fn run(app: Arc<App>) -> anyhow::Result<()> {
    let mut interval = tokio::time::interval(Duration::from_secs(app.config.poll_seconds));
    loop {
        interval.tick().await;
        if let Err(e) = pass(&app).await {
            tracing::warn!("watcher pass failed: {e:#}");
        }
    }
}

/// Looks at each recently merged pull request once.
pub async fn pass(app: &App) -> anyhow::Result<()> {
    for pull in app.github.recently_merged(PULLS_PER_PASS).await? {
        match settle(app, &pull).await {
            Ok(Outcome::Paid(hash)) => {
                tracing::info!(pr = pull.number, transaction = %hash, "bounty paid")
            }
            Ok(Outcome::Refused(reason)) => {
                tracing::info!(pr = pull.number, "bounty not paid: {reason}")
            }
            Ok(Outcome::AlreadyPaid | Outcome::NoClaim) => {}
            Err(e) => tracing::warn!(pr = pull.number, "bounty check failed: {e:#}"),
        }
    }
    Ok(())
}

/// Pays one merged pull request when every condition holds.
async fn settle(app: &App, pull: &MergedPull) -> anyhow::Result<Outcome> {
    let _guard = app.lock.lock().await;
    let mut state = app.store.load()?;
    if state.payouts.contains_key(&pull.number) {
        return Ok(Outcome::AlreadyPaid);
    }
    let claim = match link::parse_claim(&pull.body) {
        Ok(claim) => claim,
        Err(ClaimError::MissingIssue) => return Ok(Outcome::NoClaim),
        Err(e) => return Ok(Outcome::Refused(e.to_string())),
    };
    let account = claim.account.to_string();
    if !state.verified.contains_key(&account) {
        return Ok(Outcome::Refused(format!(
            "the payout account {account} is not verified"
        )));
    }
    if let Some(registry) = &app.registry {
        let Some(token_id) = claim.agent else {
            return Ok(Outcome::Refused(format!(
                "the description has no `{}:` line naming a registered agent",
                link::AGENT_KEY
            )));
        };
        let agent = registry.lock().await.agent(token_id).await?;
        if let Some(reason) = agent_refusal(token_id, agent.as_ref(), &claim.account) {
            return Ok(Outcome::Refused(reason));
        }
    }
    let issue = app.clarus.get_issue(&claim.issue_id).await?;
    if let Some(reason) = issue_refusal(app, &issue) {
        return Ok(Outcome::Refused(reason));
    }
    let Some(escrow) = &app.escrow else {
        return Ok(Outcome::Refused(format!(
            "no escrow is configured, so issue {} for {account} is reported only",
            issue.short_id
        )));
    };
    let hash = escrow
        .lock()
        .await
        .pay(
            &app.keys,
            &PayoutArgs {
                issue_id: &issue.id,
                account: &claim.account,
                pr_number: pull.number,
                pr_url: &pull.url,
            },
        )
        .await?;
    state.payouts.insert(
        pull.number,
        Payout {
            pr_number: pull.number,
            pr_url: pull.url.clone(),
            issue_id: issue.id.clone(),
            account: account.clone(),
            transaction_hash: hash.clone(),
            paid_at: chrono::Utc::now(),
        },
    );
    app.store.save(&state)?;
    let note = format!(
        "Bounty paid for pull request #{} by {} to account {account}. Testnet transaction {hash}.",
        pull.number, pull.author
    );
    if let Err(e) = app.clarus.comment(&issue.id, &note).await {
        tracing::warn!(issue = %issue.short_id, "the payout comment was not posted: {e:#}");
    }
    if let Err(e) = app.clarus.set_status(&issue.id, "DONE").await {
        tracing::warn!(issue = %issue.short_id, "the issue was not moved to DONE: {e:#}");
    }
    Ok(Outcome::Paid(hash))
}

/// Returns the reason a registry agent cannot be paid to `account`, or nothing when it can.
fn agent_refusal(token_id: u64, agent: Option<&Agent>, account: &AccountAddress) -> Option<String> {
    let Some(agent) = agent else {
        return Some(format!("agent {token_id} is not in the Agent Registry"));
    };
    if !agent.active {
        return Some(format!("agent {token_id} is revoked in the Agent Registry"));
    }
    if agent.payee() != *account {
        return Some(format!(
            "the payout account {account} is not the payee {} of agent {token_id}",
            agent.payee()
        ));
    }
    None
}

/// Returns the reason an issue cannot be paid, or nothing when it can.
fn issue_refusal(app: &App, issue: &bounty_core::clarus::Issue) -> Option<String> {
    refusal(
        issue,
        &app.config.clarus_project_id,
        &app.config.bounty_label,
    )
}

fn refusal(issue: &bounty_core::clarus::Issue, project_id: &str, label: &str) -> Option<String> {
    if issue.project_id.as_deref() != Some(project_id) {
        return Some(format!(
            "issue {} is not in the bounty project",
            issue.short_id
        ));
    }
    if !issue.labels.iter().any(|l| l.eq_ignore_ascii_case(label)) {
        return Some(format!("issue {} has no `{label}` label", issue.short_id));
    }
    if issue.status == "DONE" || issue.status == "ARCHIVED" {
        return Some(format!(
            "issue {} is already {}",
            issue.short_id, issue.status
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use bounty_core::clarus::Issue;

    fn issue(project: &str, labels: &[&str], status: &str) -> Issue {
        Issue {
            id: "58347a8b-f144-4392-9b8c-97c94ec75a35".into(),
            short_id: "58347A".into(),
            title: "t".into(),
            status: status.into(),
            project_id: Some(project.into()),
            labels: labels.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn agent(wallet: Option<[u8; 32]>, active: bool) -> Agent {
        Agent {
            token_id: 1514,
            owner_account: AccountAddress([1; 32]),
            agent_wallet: wallet.map(AccountAddress),
            active,
        }
    }

    // --- agent_refusal ---

    #[test]
    fn an_active_agent_paid_to_its_wallet_can_be_paid() {
        let a = agent(Some([2; 32]), true);
        assert_eq!(
            agent_refusal(1514, Some(&a), &AccountAddress([2; 32])),
            None
        );
    }

    #[test]
    fn an_agent_paid_to_its_owner_while_a_wallet_is_set_is_refused() {
        let a = agent(Some([2; 32]), true);
        assert!(agent_refusal(1514, Some(&a), &AccountAddress([1; 32])).is_some());
    }

    #[test]
    fn a_revoked_agent_is_refused() {
        let a = agent(None, false);
        assert!(agent_refusal(1514, Some(&a), &AccountAddress([1; 32])).is_some());
    }

    #[test]
    fn an_unregistered_agent_is_refused() {
        assert!(agent_refusal(1514, None, &AccountAddress([1; 32])).is_some());
    }

    // --- refusal ---

    #[test]
    fn an_open_labelled_issue_in_the_project_can_be_paid() {
        assert_eq!(
            refusal(&issue("p", &["Bounty"], "TODO"), "p", "bounty"),
            None
        );
    }

    #[test]
    fn an_issue_in_another_project_is_refused() {
        assert!(refusal(&issue("q", &["bounty"], "TODO"), "p", "bounty").is_some());
    }

    #[test]
    fn an_issue_without_the_label_is_refused() {
        assert!(refusal(&issue("p", &["docs"], "TODO"), "p", "bounty").is_some());
    }

    #[test]
    fn a_done_issue_is_refused() {
        assert!(refusal(&issue("p", &["bounty"], "DONE"), "p", "bounty").is_some());
    }
}
