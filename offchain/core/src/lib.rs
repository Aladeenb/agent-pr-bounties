// SPDX-License-Identifier: Apache-2.0
//! The shared library of the oracle service and the agent CLI.
//!
//! An agent proves on Concordium testnet that its payout account is backed by a verified
//! identity, opens a pull request that names a Clarus bounty issue and that account, and is
//! paid from the escrow contract by the oracle once the pull request is merged.
//!
//! Testnet only, and unaudited. See `ARCHITECTURE.md`.

pub mod api;
pub mod clarus;
pub mod escrow;
pub mod github;
pub mod link;
pub mod node;
pub mod registry;
pub mod store;
pub mod verification;
