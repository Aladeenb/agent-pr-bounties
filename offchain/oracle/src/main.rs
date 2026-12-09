// SPDX-License-Identifier: Apache-2.0
//! The oracle service of Agent PR Bounties.
//!
//! It serves the HTTP API agents use to verify their payout account, and it watches the
//! repository for merged pull requests that claim a Clarus bounty, paying each one from the
//! escrow contract when the payout account is verified.
//!
//! Testnet only, and unaudited. See `ARCHITECTURE.md`.

mod config;
mod server;
mod watcher;

use anyhow::Context;
use bounty_core::{
    clarus::Clarus, escrow::Escrow, github::Github, registry::Registry, store::Store,
    verification::Policy,
};
use clap::Parser;
use concordium_rust_sdk::{
    base::web3id::did::Network,
    types::WalletAccount,
    v2::{self, BlockIdentifier},
};
use futures_util::TryStreamExt;
use std::sync::Arc;
use tokio::sync::Mutex;

/// The state shared by the HTTP handlers and the watcher.
pub struct App {
    /// The Concordium node client, cloned per call.
    pub node: v2::Client,
    /// The oracle account that signs anchors and payouts.
    pub keys: WalletAccount,
    /// The identity check settings.
    pub policy: Policy,
    /// The state directory.
    pub store: Store,
    /// The Clarus client.
    pub clarus: Clarus,
    /// The GitHub client.
    pub github: Github,
    /// The Agent Registry, unless it is turned off.
    pub registry: Option<Mutex<Registry>>,
    /// The escrow, when an instance is configured.
    pub escrow: Option<Mutex<Escrow>>,
    /// The settings read at start-up.
    pub config: config::Config,
    /// A lock held while a transaction is built and sent, or the state is changed.
    ///
    /// This serialises the oracle's transactions to keep account sequence numbers in order.
    pub lock: Mutex<()>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let cli = config::Cli::parse();
    let app = Arc::new(build(cli.config).await?);
    match cli.command {
        config::Command::Serve => {
            let watcher = tokio::spawn(watcher::run(app.clone()));
            let server = server::run(app.clone());
            tokio::select! {
                result = server => result?,
                result = watcher => result??,
                _ = tokio::signal::ctrl_c() => tracing::info!("stopping"),
            }
        }
        config::Command::Once => watcher::pass(&app).await?,
    }
    Ok(())
}

/// Connects to every service the oracle needs and checks its settings.
async fn build(config: config::Config) -> anyhow::Result<App> {
    let keys = WalletAccount::from_json_file(&config.keys).with_context(|| {
        format!(
            "the oracle keys cannot be read from {}",
            config.keys.display()
        )
    })?;
    let mut node = bounty_core::node::connect(&config.node).await?;
    let identity_providers = match &config.identity_providers {
        Some(list) => list.clone(),
        // Every identity provider on the network is accepted unless a list is given.
        None => {
            node.get_identity_providers(BlockIdentifier::LastFinal)
                .await?
                .response
                .map_ok(|ip| ip.ip_identity.0)
                .try_collect()
                .await?
        }
    };
    tracing::info!(?identity_providers, "accepted identity providers");
    let registry = if config.agent_registry.eq_ignore_ascii_case("off") {
        tracing::warn!("the Agent Registry check is off: claims need no registered agent");
        None
    } else {
        let address = config::parse_contract_address(&config.agent_registry)
            .map_err(|e| anyhow::anyhow!("AGENT_REGISTRY_CONTRACT: {e}"))?;
        Some(Mutex::new(Registry::connect(node.clone(), address).await?))
    };
    let escrow = match &config.escrow {
        Some(address) => {
            let template: serde_json::Value = serde_json::from_str(
                config
                    .release_parameter
                    .as_deref()
                    .context("ESCROW_RELEASE_PARAMETER is required with ESCROW_CONTRACT")?,
            )
            .context("ESCROW_RELEASE_PARAMETER is not JSON")?;
            let escrow = Escrow::connect(
                node.clone(),
                *address,
                config.release_entrypoint.clone(),
                template,
            )
            .await?;
            Some(Mutex::new(escrow))
        }
        None => {
            tracing::warn!(
                "no ESCROW_CONTRACT is set: merged pull requests are reported, not paid"
            );
            None
        }
    };
    Ok(App {
        policy: Policy {
            network: Network::Testnet,
            identity_providers,
            minimum_age: config.minimum_age,
            resource_id: config.public_url.clone(),
        },
        store: Store::open(&config.state_dir)?,
        clarus: Clarus::new(
            config.clarus_url.clone(),
            config.clarus_api_key.clone(),
            config.clarus_workspace.clone(),
        ),
        github: Github::new(
            config.github_api.clone(),
            config.github_repo.clone(),
            config.github_token.clone(),
        ),
        node,
        keys,
        registry,
        escrow,
        config,
        lock: Mutex::new(()),
    })
}
