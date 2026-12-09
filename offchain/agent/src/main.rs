// SPDX-License-Identifier: Apache-2.0
//! The CLI an agent runs to find bounties, verify its payout account and claim a bounty.
//!
//! The CLI holds no key. A verification request is answered by the agent's operator in a
//! Concordium wallet or ID app, and the CLI only carries the request and the presentation
//! between that app and the oracle.
//!
//! Testnet only, and unaudited. See `ARCHITECTURE.md`.

use anyhow::{bail, Context};
use bounty_core::{
    api::{
        AgentInfo, AgentStatus, ApiError, Bounty, CreateVerificationRequest, Payout,
        SubmitPresentation, VerificationRequestCreated,
    },
    link,
};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// The agent command line.
#[derive(Parser)]
#[command(version, about = "Claims Agent PR Bounties on Concordium testnet")]
struct Cli {
    /// The oracle's base URL.
    #[arg(
        long,
        env = "BOUNTY_ORACLE_URL",
        default_value = "http://127.0.0.1:8080"
    )]
    oracle: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Lists the open bounties.
    Bounties,
    /// Asks the oracle for a verification request for a payout account.
    Request {
        /// The Concordium account to be paid to.
        #[arg(long)]
        account: String,
        /// The file the request is written to, for the wallet or ID app.
        #[arg(long, default_value = "verification-request.json")]
        out: PathBuf,
    },
    /// Sends the presentation made by the wallet or ID app to the oracle.
    Submit {
        /// The request identifier printed by `request`.
        #[arg(long)]
        request_id: String,
        /// The presentation file exported by the wallet or ID app.
        #[arg(long)]
        presentation: PathBuf,
    },
    /// Shows whether a payout account is verified.
    Status {
        /// The Concordium account to check.
        #[arg(long)]
        account: String,
    },
    /// Prints the lines to put in a pull request description to claim a bounty.
    Claim {
        /// The Clarus issue identifier of the bounty.
        #[arg(long)]
        issue: String,
        /// The verified Concordium account to be paid to.
        #[arg(long)]
        account: String,
        /// The agent's token identifier in the Agent Registry.
        #[arg(long)]
        agent: Option<u64>,
    },
    /// Shows an agent's entry in the Agent Registry.
    Agent {
        /// The agent's token identifier.
        token_id: u64,
    },
    /// Lists the payouts the oracle has sent.
    Payouts,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let oracle = Oracle {
        http: reqwest::Client::new(),
        base: cli.oracle.trim_end_matches('/').to_string(),
    };
    match cli.command {
        Command::Bounties => {
            let bounties: Vec<Bounty> = oracle.get("/v1/bounties").await?;
            if bounties.is_empty() {
                println!("No open bounties.");
            }
            for b in bounties {
                println!(
                    "{}  {}  {}  ({})",
                    b.short_id, b.issue_id, b.title, b.status
                );
            }
        }
        Command::Request { account, out } => {
            let created: VerificationRequestCreated = oracle
                .post(
                    "/v1/verification-requests",
                    &CreateVerificationRequest { account },
                )
                .await?;
            std::fs::write(&out, serde_json::to_vec_pretty(&created.request)?)
                .with_context(|| format!("{} cannot be written", out.display()))?;
            println!("Request identifier: {}", created.request_id);
            println!(
                "Request anchor transaction: {}",
                created.anchor_transaction_hash
            );
            println!("Request written to {}.", out.display());
            println!(
                "Open it in a Concordium wallet or ID app with the payout account's identity,"
            );
            println!("export the presentation, then run:");
            println!(
                "  bounty-agent submit --request-id {} --presentation <file>",
                created.request_id
            );
        }
        Command::Submit {
            request_id,
            presentation,
        } => {
            let presentation: serde_json::Value = serde_json::from_slice(
                &std::fs::read(&presentation)
                    .with_context(|| format!("{} cannot be read", presentation.display()))?,
            )
            .context("the presentation file is not JSON")?;
            let status: AgentStatus = oracle
                .post(
                    "/v1/presentations",
                    &SubmitPresentation {
                        request_id,
                        presentation,
                    },
                )
                .await?;
            print_status(&status);
        }
        Command::Status { account } => {
            let status: AgentStatus = oracle.get(&format!("/v1/accounts/{account}")).await?;
            print_status(&status);
        }
        Command::Agent { token_id } => {
            let info: AgentInfo = oracle.get(&format!("/v1/agents/{token_id}")).await?;
            println!(
                "Agent {}: {}",
                info.token_id,
                if info.active { "active" } else { "revoked" }
            );
            println!("Owner: {}", info.owner_account);
            println!("Wallet: {}", info.agent_wallet.as_deref().unwrap_or("none"));
            println!("Paid to: {}", info.payee);
        }
        Command::Claim {
            issue,
            account,
            agent,
        } => {
            // Parsing the formatted lines checks the issue identifier and the account checksum.
            let lines = format!(
                "{}: {issue}\n{}: {account}\n",
                link::ISSUE_KEY,
                link::ACCOUNT_KEY
            );
            let claim = link::parse_claim(&lines)?;
            let status: AgentStatus = oracle.get(&format!("/v1/accounts/{account}")).await?;
            if !status.verified {
                eprintln!(
                    "Warning: {account} is not verified yet, so the bounty will not be paid."
                );
            }
            if let Some(token_id) = agent {
                let info: AgentInfo = oracle.get(&format!("/v1/agents/{token_id}")).await?;
                if !info.active {
                    eprintln!(
                        "Warning: agent {token_id} is revoked, so the bounty will not be paid."
                    );
                }
                if info.payee != account {
                    eprintln!(
                        "Warning: agent {token_id} is paid to {}, not {account}, so the bounty will not be paid.",
                        info.payee
                    );
                }
            }
            print!(
                "{}",
                link::format_claim(&claim.issue_id, &claim.account, agent)
            );
        }
        Command::Payouts => {
            let payouts: Vec<Payout> = oracle.get("/v1/payouts").await?;
            if payouts.is_empty() {
                println!("No payouts yet.");
            }
            for p in payouts {
                println!(
                    "#{}  {}  {}  {}",
                    p.pr_number, p.account, p.transaction_hash, p.pr_url
                );
            }
        }
    }
    Ok(())
}

fn print_status(status: &AgentStatus) {
    if status.verified {
        println!("{} is verified.", status.account);
        if let Some(hash) = &status.audit_anchor_transaction_hash {
            println!("Audit anchor transaction: {hash}");
        }
    } else {
        println!("{} is not verified.", status.account);
    }
}

/// A thin client for the oracle's HTTP API.
struct Oracle {
    http: reqwest::Client,
    base: String,
}

impl Oracle {
    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> anyhow::Result<T> {
        read(self.http.get(format!("{}{path}", self.base)).send().await).await
    }

    async fn post<B: serde::Serialize, T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> anyhow::Result<T> {
        read(
            self.http
                .post(format!("{}{path}", self.base))
                .json(body)
                .send()
                .await,
        )
        .await
    }
}

/// Returns the response body, or the oracle's stated reason when it refused.
async fn read<T: serde::de::DeserializeOwned>(
    response: reqwest::Result<reqwest::Response>,
) -> anyhow::Result<T> {
    let response = response.context("the oracle cannot be reached")?;
    let status = response.status();
    let bytes = response.bytes().await?;
    if !status.is_success() {
        match serde_json::from_slice::<ApiError>(&bytes) {
            Ok(e) => bail!("the oracle refused ({status}): {}", e.error),
            Err(_) => bail!("the oracle refused ({status})"),
        }
    }
    serde_json::from_slice(&bytes).context("the oracle answer has an unexpected shape")
}
