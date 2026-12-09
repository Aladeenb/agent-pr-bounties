// SPDX-License-Identifier: Apache-2.0
//! The HTTP bodies exchanged between the oracle service and the agent CLI.

use serde::{Deserialize, Serialize};

/// A request body used to ask the oracle for a verification request for one account.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateVerificationRequest {
    /// The Concordium account the agent wants to be paid to, in Base58Check.
    pub account: String,
}

/// A response body that carries a verification request anchored on chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationRequestCreated {
    /// The identifier the agent sends back with its presentation.
    pub request_id: String,
    /// The verification request in the JSON form that a Concordium wallet or ID app reads.
    pub request: serde_json::Value,
    /// The transaction that registers the verification request anchor on chain.
    pub anchor_transaction_hash: String,
}

/// A request body used to hand the oracle a verifiable presentation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitPresentation {
    /// The identifier returned with the verification request.
    pub request_id: String,
    /// The verifiable presentation produced by the wallet or ID app for that request.
    pub presentation: serde_json::Value,
}

/// A response body that reports whether an account can be paid.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStatus {
    /// The account the status is about.
    pub account: String,
    /// Whether the account holds a successful, anchored verification.
    pub verified: bool,
    /// The identifier of the stored audit record, when the account is verified.
    pub audit_record_id: Option<String>,
    /// The transaction that registers the verification audit anchor, when verified.
    pub audit_anchor_transaction_hash: Option<String>,
    /// The time the verification succeeded, when verified.
    pub verified_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A response body that describes an agent in the Agent Registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentInfo {
    /// The registry token identifier.
    pub token_id: u64,
    /// The account that owns the agent token.
    pub owner_account: String,
    /// The payment wallet set by the owner, if any.
    pub agent_wallet: Option<String>,
    /// Whether the agent is active rather than revoked.
    pub active: bool,
    /// The account a claim for this agent must name: the wallet, or the owner without one.
    pub payee: String,
}

/// A response item that describes one open bounty issue in Clarus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bounty {
    /// The Clarus issue identifier to write in the pull request.
    pub issue_id: String,
    /// The short identifier shown in the Clarus app.
    pub short_id: String,
    /// The issue title.
    pub title: String,
    /// The Clarus status of the issue.
    pub status: String,
}

/// A response item that records one payout sent by the oracle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Payout {
    /// The pull request number in the watched repository.
    pub pr_number: u64,
    /// The pull request page.
    pub pr_url: String,
    /// The Clarus issue the bounty belongs to.
    pub issue_id: String,
    /// The account that was paid.
    pub account: String,
    /// The escrow update transaction.
    pub transaction_hash: String,
    /// The time the transaction was sent.
    pub paid_at: chrono::DateTime<chrono::Utc>,
}

/// A response body that carries the reason a request was refused.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    /// The reason, in one sentence.
    pub error: String,
}
