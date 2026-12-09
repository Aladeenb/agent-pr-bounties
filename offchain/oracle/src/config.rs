// SPDX-License-Identifier: Apache-2.0
//! The oracle's settings, read from flags or environment variables.
//!
//! Secrets can only be given as environment variables or files, never as defaults, so that no
//! key or token is ever written into the repository.

use clap::{Parser, Subcommand};
use concordium_rust_sdk::types::ContractAddress;
use std::path::PathBuf;

/// The oracle command line.
#[derive(Parser)]
#[command(
    version,
    about = "Pays verified agents for merged pull requests (testnet only)"
)]
pub struct Cli {
    #[command(flatten)]
    pub config: Config,
    #[command(subcommand)]
    pub command: Command,
}

/// The oracle subcommands.
#[derive(Subcommand)]
pub enum Command {
    /// Serves the agent API and watches for merged pull requests.
    Serve,
    /// Runs one watcher pass and exits.
    Once,
}

/// The oracle settings.
#[derive(Parser, Clone)]
pub struct Config {
    /// The gRPC endpoint of a Concordium testnet node.
    #[arg(
        long,
        env = "CONCORDIUM_NODE",
        default_value = "https://grpc.testnet.concordium.com:20000"
    )]
    pub node: String,
    /// The wallet export of the oracle account, which signs anchors and payouts.
    #[arg(long, env = "ORACLE_KEYS")]
    pub keys: PathBuf,
    /// The directory that holds the oracle state and audit records.
    #[arg(long, env = "ORACLE_STATE_DIR", default_value = "state")]
    pub state_dir: PathBuf,
    /// The address the HTTP API listens on.
    #[arg(long, env = "ORACLE_LISTEN", default_value = "127.0.0.1:8080")]
    pub listen: String,
    /// The public URL of the oracle, written into each verification request.
    #[arg(
        long,
        env = "ORACLE_PUBLIC_URL",
        default_value = "http://127.0.0.1:8080"
    )]
    pub public_url: String,
    /// The identity provider indices accepted, comma-separated. Every provider when unset.
    #[arg(long, env = "ORACLE_IDENTITY_PROVIDERS", value_delimiter = ',')]
    pub identity_providers: Option<Vec<u32>>,
    /// The age the identity behind a payout account must have reached.
    #[arg(long, env = "ORACLE_MINIMUM_AGE", default_value_t = 18)]
    pub minimum_age: u32,
    /// The seconds between two watcher passes.
    #[arg(long, env = "ORACLE_POLL_SECONDS", default_value_t = 60)]
    pub poll_seconds: u64,

    /// The Clarus MCP endpoint.
    #[arg(
        long,
        env = "CLARUS_URL",
        default_value = "https://app.clar.team/api/mcp"
    )]
    pub clarus_url: String,
    /// The Clarus API key.
    #[arg(long, env = "CLARUS_API_KEY", hide_env_values = true)]
    pub clarus_api_key: String,
    /// The Clarus workspace slug.
    #[arg(long, env = "CLARUS_WORKSPACE")]
    pub clarus_workspace: String,
    /// The Clarus project that holds the bounty issues.
    #[arg(long, env = "CLARUS_PROJECT_ID")]
    pub clarus_project_id: String,
    /// The label that marks a Clarus issue as a bounty.
    #[arg(long, env = "CLARUS_BOUNTY_LABEL", default_value = "bounty")]
    pub bounty_label: String,

    /// The GitHub REST API base URL.
    #[arg(long, env = "GITHUB_API", default_value = "https://api.github.com")]
    pub github_api: String,
    /// The watched repository, written `owner/name`.
    #[arg(long, env = "GITHUB_REPO")]
    pub github_repo: String,
    /// A GitHub token, needed only for a private repository or a higher rate limit.
    #[arg(long, env = "GITHUB_TOKEN", hide_env_values = true)]
    pub github_token: Option<String>,

    /// The Agent Registry (CIS-8004) instance, written `index,subindex`, or `off`.
    ///
    /// The default is the testnet instance. With a registry, a claim must name an active agent
    /// whose payee is the payout account.
    #[arg(long, env = "AGENT_REGISTRY_CONTRACT", default_value = "12802,0")]
    pub agent_registry: String,

    /// The escrow instance, written `index` or `index,subindex`. Payouts are off when unset.
    #[arg(long, env = "ESCROW_CONTRACT", value_parser = parse_contract_address)]
    pub escrow: Option<ContractAddress>,
    /// The escrow entrypoint the oracle calls to pay a bounty.
    #[arg(long, env = "ESCROW_RELEASE_ENTRYPOINT", default_value = "release")]
    pub release_entrypoint: String,
    /// The JSON parameter template of that entrypoint, with placeholders. See `escrow.rs`.
    #[arg(long, env = "ESCROW_RELEASE_PARAMETER")]
    pub release_parameter: Option<String>,
}

/// Reads a contract address written `index` or `index,subindex`, with optional angle brackets.
pub fn parse_contract_address(value: &str) -> Result<ContractAddress, String> {
    let trimmed = value.trim().trim_start_matches('<').trim_end_matches('>');
    let mut parts = trimmed.split(',').map(str::trim);
    let number = |s: Option<&str>| -> Result<u64, String> {
        s.unwrap_or("0")
            .parse()
            .map_err(|_| format!("`{value}` is not a contract address written index,subindex"))
    };
    let index = number(parts.next())?;
    let subindex = number(parts.next())?;
    if parts.next().is_some() {
        return Err(format!("`{value}` has more than two parts"));
    }
    Ok(ContractAddress::new(index, subindex))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- parse_contract_address ---

    #[test]
    fn an_index_alone_has_subindex_zero() {
        assert_eq!(
            parse_contract_address("12345"),
            Ok(ContractAddress::new(12345, 0))
        );
    }

    #[test]
    fn the_explorer_form_with_brackets_is_read() {
        assert_eq!(
            parse_contract_address("<12345,0>"),
            Ok(ContractAddress::new(12345, 0))
        );
    }

    #[test]
    fn a_three_part_address_is_refused() {
        assert!(parse_contract_address("1,2,3").is_err());
    }
}
