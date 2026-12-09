// SPDX-License-Identifier: Apache-2.0
//! The oracle's state on disk: open verification requests, verified accounts and payouts.
//!
//! The state is one JSON file, rewritten through a temporary file and a rename so that a crash
//! cannot leave it half written. Audit records sit next to it, one file each, since they hold
//! the verifiable presentations that the verifier keeps private.

use crate::api::Payout;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// A verification request the oracle anchored and has not yet seen a presentation for.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingRequest {
    /// The account the request was made for.
    pub account: String,
    /// The verification request, as sent to the agent.
    pub request: serde_json::Value,
    /// The time the request was anchored.
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// An account that passed verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VerifiedAccount {
    /// The identifier of the audit record file.
    pub audit_record_id: String,
    /// The transaction that registers the verification audit anchor on chain.
    pub audit_anchor_transaction_hash: String,
    /// The time the verification succeeded.
    pub verified_at: chrono::DateTime<chrono::Utc>,
}

/// The whole oracle state.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct State {
    /// The open verification requests, keyed by request identifier.
    #[serde(default)]
    pub pending: BTreeMap<String, PendingRequest>,
    /// The verified accounts, keyed by account address.
    #[serde(default)]
    pub verified: BTreeMap<String, VerifiedAccount>,
    /// The payouts sent, keyed by pull request number.
    #[serde(default)]
    pub payouts: BTreeMap<u64, Payout>,
}

/// A handle to the state directory.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Opens the state directory, creating it and its audit folder when missing.
    pub fn open(dir: impl Into<PathBuf>) -> anyhow::Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(dir.join("audit"))
            .with_context(|| format!("the state directory {} cannot be created", dir.display()))?;
        Ok(Self { dir })
    }

    /// Reads the state, or an empty state when nothing was saved yet.
    pub fn load(&self) -> anyhow::Result<State> {
        match std::fs::read(self.state_path()) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("the state file cannot be read"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(e).context("the state file cannot be opened"),
        }
    }

    /// Saves the state, replacing the previous file in one rename.
    pub fn save(&self, state: &State) -> anyhow::Result<()> {
        write_atomically(&self.state_path(), &serde_json::to_vec_pretty(state)?)
    }

    /// Saves one audit record under its identifier.
    pub fn save_audit_record(&self, id: &str, record: &serde_json::Value) -> anyhow::Result<()> {
        anyhow::ensure!(
            id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "the audit record identifier `{id}` holds characters that cannot be a file name"
        );
        let path = self.dir.join("audit").join(format!("{id}.json"));
        write_atomically(&path, &serde_json::to_vec_pretty(record)?)
    }

    fn state_path(&self) -> PathBuf {
        self.dir.join("state.json")
    }
}

/// Writes `bytes` to a sibling temporary file, then renames it over `path`.
fn write_atomically(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).with_context(|| format!("{} cannot be written", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("{} cannot be replaced", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- load and save ---

    #[test]
    fn an_empty_directory_loads_as_an_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.load().unwrap(), State::default());
    }

    #[test]
    fn a_saved_state_loads_back_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut state = State::default();
        state.verified.insert(
            "acc".into(),
            VerifiedAccount {
                audit_record_id: "r1".into(),
                audit_anchor_transaction_hash: "h".into(),
                verified_at: chrono::Utc::now(),
            },
        );
        state.payouts.insert(
            7,
            Payout {
                pr_number: 7,
                pr_url: "u".into(),
                issue_id: "i".into(),
                account: "acc".into(),
                transaction_hash: "t".into(),
                paid_at: chrono::Utc::now(),
            },
        );
        store.save(&state).unwrap();
        assert_eq!(store.load().unwrap(), state);
        assert!(!dir.path().join("state.json.tmp").exists());
    }

    // --- save_audit_record ---

    #[test]
    fn an_audit_record_id_with_a_path_separator_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(store
            .save_audit_record("../escape", &serde_json::json!({}))
            .is_err());
        assert!(store
            .save_audit_record("r-1", &serde_json::json!({}))
            .is_ok());
    }
}
