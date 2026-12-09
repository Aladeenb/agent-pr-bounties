// SPDX-License-Identifier: Apache-2.0
//! Checks against the live services, skipped by default since they need the network and keys.
//!
//! Run them with `cargo test -p bounty-core --test live -- --ignored`, with `CLARUS_API_KEY`,
//! `CLARUS_WORKSPACE`, `CLARUS_ISSUE_ID` and `GITHUB_REPO` set.

use bounty_core::{clarus::Clarus, github::Github};
use concordium_rust_sdk::v2::BlockIdentifier;
use futures_util::TryStreamExt;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

#[tokio::test]
#[ignore = "needs a Clarus API key"]
async fn a_clarus_issue_is_read_through_the_mcp_endpoint() {
    let clarus = Clarus::new(
        "https://app.clar.team/api/mcp".into(),
        env("CLARUS_API_KEY"),
        env("CLARUS_WORKSPACE"),
    );
    let issue = clarus.get_issue(&env("CLARUS_ISSUE_ID")).await.unwrap();
    assert_eq!(issue.id, env("CLARUS_ISSUE_ID"));
    assert!(!issue.title.is_empty());
}

#[tokio::test]
#[ignore = "needs the network"]
async fn merged_pull_requests_are_listed_from_github() {
    let github = Github::new("https://api.github.com".into(), env("GITHUB_REPO"), None);
    let merged = github.recently_merged(10).await.unwrap();
    assert!(merged.iter().all(|p| !p.url.is_empty()));
}

#[tokio::test]
#[ignore = "needs the network"]
async fn the_testnet_node_lists_its_identity_providers() {
    let mut node = bounty_core::node::connect("https://grpc.testnet.concordium.com:20000")
        .await
        .unwrap();
    let providers: Vec<u32> = node
        .get_identity_providers(BlockIdentifier::LastFinal)
        .await
        .unwrap()
        .response
        .map_ok(|ip| ip.ip_identity.0)
        .try_collect()
        .await
        .unwrap();
    println!("testnet identity providers: {providers:?}");
    assert!(!providers.is_empty());
}

#[tokio::test]
#[ignore = "needs the network"]
async fn a_testnet_agent_is_read_from_the_agent_registry() {
    let node = bounty_core::node::connect("https://grpc.testnet.concordium.com:20000")
        .await
        .unwrap();
    let mut registry =
        bounty_core::registry::Registry::connect(node, bounty_core::registry::TESTNET_REGISTRY)
            .await
            .unwrap();
    // Token 1514 was registered on 26 November 2026 and read as active on 9 December 2026.
    let agent = registry.agent(1514).await.unwrap().unwrap();
    assert_eq!(agent.token_id, 1514);
    println!(
        "agent 1514: active={} payee={}",
        agent.active,
        agent.payee()
    );
    assert_eq!(registry.agent(u64::MAX).await.unwrap(), None);
}
