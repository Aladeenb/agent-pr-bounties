// SPDX-License-Identifier: Apache-2.0
//! The HTTP API agents call to verify their payout account and to read bounties.

use crate::App;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bounty_core::{
    api::{
        AgentInfo, AgentStatus, ApiError, Bounty, CreateVerificationRequest, Payout,
        SubmitPresentation, VerificationRequestCreated,
    },
    store::{PendingRequest, VerifiedAccount},
    verification::{self, VerificationError},
};
use concordium_rust_sdk::{
    base::web3id::v1::anchor::{VerifiablePresentationV1, VerificationRequest},
    common::types::AccountAddress,
    v2::BlockIdentifier,
};
use std::sync::Arc;

/// An error answered with a status code and a one-sentence reason.
struct Refusal(StatusCode, String);

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { error: self.1 })).into_response()
    }
}

impl From<anyhow::Error> for Refusal {
    fn from(e: anyhow::Error) -> Self {
        tracing::error!("{e:#}");
        Refusal(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"))
    }
}

type Answer<T> = Result<Json<T>, Refusal>;

/// Serves the API until the listener fails.
pub async fn run(app: Arc<App>) -> anyhow::Result<()> {
    let router = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/v1/verification-requests", post(create_request))
        .route("/v1/presentations", post(submit_presentation))
        .route("/v1/accounts/{account}", get(account_status))
        .route("/v1/agents/{token_id}", get(agent_info))
        .route("/v1/bounties", get(bounties))
        .route("/v1/payouts", get(payouts))
        .with_state(app.clone());
    let listener = tokio::net::TcpListener::bind(&app.config.listen).await?;
    tracing::info!("listening on {}", app.config.listen);
    axum::serve(listener, router).await?;
    Ok(())
}

/// The most open verification requests the oracle keeps at once.
///
/// Each request costs the oracle a transaction fee. This caps the fees an anonymous caller can
/// spend to keep the oracle account funded for payouts.
const MAX_PENDING: usize = 100;
/// The minutes an open request is handed out again instead of anchoring a new one.
const REUSE_MINUTES: i64 = 30;

/// Anchors a verification request for the account in the body.
///
/// An open request for the same account younger than `REUSE_MINUTES` is returned again, and
/// the account must exist on chain.
async fn create_request(
    State(app): State<Arc<App>>,
    Json(body): Json<CreateVerificationRequest>,
) -> Answer<VerificationRequestCreated> {
    let account = parse_account(&body.account)?;
    let _guard = app.lock.lock().await;
    let mut state = app.store.load()?;
    let now = chrono::Utc::now();
    state
        .pending
        .retain(|_, p| now - p.created_at < chrono::Duration::days(1));
    if let Some((id, open)) = state.pending.iter().find(|(_, p)| {
        p.account == account.to_string()
            && now - p.created_at < chrono::Duration::minutes(REUSE_MINUTES)
    }) {
        return Ok(Json(VerificationRequestCreated {
            request_id: id.clone(),
            anchor_transaction_hash: open.request["transactionRef"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            request: open.request.clone(),
        }));
    }
    if state.pending.len() >= MAX_PENDING {
        return Err(Refusal(
            StatusCode::TOO_MANY_REQUESTS,
            "too many verification requests are open, try again later".into(),
        ));
    }
    let mut node = app.node.clone();
    node.get_account_info(&account.into(), BlockIdentifier::LastFinal)
        .await
        .map_err(|_| {
            Refusal(
                StatusCode::BAD_REQUEST,
                format!("the account {account} does not exist on chain"),
            )
        })?;
    let request_id = hex::encode(rand::random::<[u8; 16]>());
    let request =
        verification::create_request(&mut node, &app.keys, &app.policy, &request_id, &account)
            .await?;
    let anchor_transaction_hash = request.anchor_transaction_hash.to_string();
    let request = serde_json::to_value(&request).map_err(anyhow::Error::from)?;
    state.pending.insert(
        request_id.clone(),
        PendingRequest {
            account: account.to_string(),
            request: request.clone(),
            created_at: now,
        },
    );
    app.store.save(&state)?;
    tracing::info!(%account, %request_id, %anchor_transaction_hash, "verification request anchored");
    Ok(Json(VerificationRequestCreated {
        request_id,
        request,
        anchor_transaction_hash,
    }))
}

/// Verifies a presentation and marks its account as verified when it passes.
async fn submit_presentation(
    State(app): State<Arc<App>>,
    Json(body): Json<SubmitPresentation>,
) -> Answer<AgentStatus> {
    let _guard = app.lock.lock().await;
    let mut state = app.store.load()?;
    let pending = state
        .pending
        .get(&body.request_id)
        .cloned()
        .ok_or_else(|| {
            Refusal(
                StatusCode::NOT_FOUND,
                "the request identifier is unknown or already used".into(),
            )
        })?;
    let account = parse_account(&pending.account)?;
    let request: VerificationRequest =
        serde_json::from_value(pending.request).map_err(anyhow::Error::from)?;
    let presentation: VerifiablePresentationV1 = serde_json::from_value(body.presentation)
        .map_err(|e| {
            Refusal(
                StatusCode::BAD_REQUEST,
                format!("the presentation cannot be read: {e}"),
            )
        })?;
    let verified = verification::verify(
        &mut app.node.clone(),
        &app.keys,
        &app.policy,
        &body.request_id,
        &account,
        request,
        presentation,
    )
    .await
    .map_err(|e| match e {
        VerificationError::Node(_) => Refusal(StatusCode::BAD_GATEWAY, e.to_string()),
        _ => Refusal(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()),
    })?;
    app.store
        .save_audit_record(&body.request_id, &verified.audit_record)?;
    let record = VerifiedAccount {
        audit_record_id: body.request_id.clone(),
        audit_anchor_transaction_hash: verified.audit_anchor_transaction_hash,
        verified_at: chrono::Utc::now(),
    };
    state.pending.remove(&body.request_id);
    state.verified.insert(account.to_string(), record.clone());
    app.store.save(&state)?;
    tracing::info!(%account, anchor = %record.audit_anchor_transaction_hash, "account verified");
    Ok(Json(status(&account.to_string(), Some(&record))))
}

/// Reports whether an account is verified.
async fn account_status(
    State(app): State<Arc<App>>,
    Path(account): Path<String>,
) -> Answer<AgentStatus> {
    let account = parse_account(&account)?.to_string();
    let state = app.store.load()?;
    Ok(Json(status(&account, state.verified.get(&account))))
}

/// Describes an agent in the Agent Registry.
async fn agent_info(State(app): State<Arc<App>>, Path(token_id): Path<u64>) -> Answer<AgentInfo> {
    let registry = app.registry.as_ref().ok_or_else(|| {
        Refusal(
            StatusCode::NOT_FOUND,
            "the oracle runs without an Agent Registry".into(),
        )
    })?;
    let agent = registry
        .lock()
        .await
        .agent(token_id)
        .await?
        .ok_or_else(|| {
            Refusal(
                StatusCode::NOT_FOUND,
                format!("agent {token_id} is not in the Agent Registry"),
            )
        })?;
    Ok(Json(AgentInfo {
        token_id,
        owner_account: agent.owner_account.to_string(),
        agent_wallet: agent.agent_wallet.map(|w| w.to_string()),
        active: agent.active,
        payee: agent.payee().to_string(),
    }))
}

/// Lists the open bounty issues in the configured Clarus project.
async fn bounties(State(app): State<Arc<App>>) -> Answer<Vec<Bounty>> {
    let label = &app.config.bounty_label;
    let issues = app
        .clarus
        .labelled_issues(&app.config.clarus_project_id, label, label)
        .await?;
    Ok(Json(
        issues
            .into_iter()
            .filter(|i| i.status != "DONE" && i.status != "ARCHIVED")
            .map(|i| Bounty {
                issue_id: i.id,
                short_id: i.short_id,
                title: i.title,
                status: i.status,
            })
            .collect(),
    ))
}

/// Lists the payouts the oracle has sent.
async fn payouts(State(app): State<Arc<App>>) -> Answer<Vec<Payout>> {
    Ok(Json(app.store.load()?.payouts.into_values().collect()))
}

fn parse_account(value: &str) -> Result<AccountAddress, Refusal> {
    value.trim().parse().map_err(|_| {
        Refusal(
            StatusCode::BAD_REQUEST,
            format!("`{value}` is not a valid Concordium account address"),
        )
    })
}

fn status(account: &str, record: Option<&VerifiedAccount>) -> AgentStatus {
    AgentStatus {
        account: account.to_string(),
        verified: record.is_some(),
        audit_record_id: record.map(|r| r.audit_record_id.clone()),
        audit_anchor_transaction_hash: record.map(|r| r.audit_anchor_transaction_hash.clone()),
        verified_at: record.map(|r| r.verified_at),
    }
}
