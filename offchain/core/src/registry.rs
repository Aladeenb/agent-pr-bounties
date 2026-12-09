// SPDX-License-Identifier: Apache-2.0
//! The lookup of an agent in the Concordium Agent Registry (CIS-8004).
//!
//! Each agent is a token of the registry contract with an owner account, an optional payment
//! wallet and a status. The oracle only pays a claim that names an active agent whose payment
//! wallet, or owner account when no wallet is set, is the payout account.
//!
//! The parameter and the answer of `agentOf` are encoded and decoded with the schema embedded
//! in the registry module. This keeps the lookup tied to the deployed contract rather than to
//! a copy of its types.

use anyhow::{anyhow, bail, Context};
use concordium_rust_sdk::{
    common::types::{AccountAddress, Amount},
    contract_client::{ContractClient, ViewError},
    smart_contracts::common::{schema::Type, Cursor, OwnedParameter},
    types::{smart_contracts::InvokeContractResult, ContractAddress},
    v2::{self, BlockIdentifier},
};
use serde_json::Value;

/// A registry instance on testnet, read on 9 December 2026 as `init_CIS-8004` at `<12802,0>`.
pub const TESTNET_REGISTRY: ContractAddress = ContractAddress {
    index: 12802,
    subindex: 0,
};

/// A marker type for the registry's contract client.
pub enum RegistryContract {}

/// A connection to the registry instance, with its `agentOf` types.
pub struct Registry {
    client: ContractClient<RegistryContract>,
    parameter: Type,
    answer: Type,
}

/// An agent as recorded in the registry, with the fields the oracle reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// The registry token identifier.
    pub token_id: u64,
    /// The account that owns the agent token.
    pub owner_account: AccountAddress,
    /// The account the agent is paid to, when the owner set one.
    pub agent_wallet: Option<AccountAddress>,
    /// Whether the agent is active rather than revoked.
    pub active: bool,
}

impl Agent {
    /// Returns the account the agent can be paid to: its wallet, or its owner without one.
    pub fn payee(&self) -> AccountAddress {
        self.agent_wallet.unwrap_or(self.owner_account)
    }
}

impl Registry {
    /// Connects to the registry instance and reads the `agentOf` types from its schema.
    pub async fn connect(node: v2::Client, address: ContractAddress) -> anyhow::Result<Self> {
        let client = ContractClient::create(node, address)
            .await
            .with_context(|| format!("the agent registry {address} cannot be read"))?;
        let schema = client
            .schema
            .as_ref()
            .clone()
            .ok_or_else(|| anyhow!("the agent registry module has no embedded schema"))?;
        let contract = client.contract_name.as_contract_name().contract_name();
        let parameter = schema
            .get_receive_param_schema(contract, "agentOf")
            .map_err(|e| anyhow!("the registry schema has no `agentOf` parameter: {e:?}"))?;
        let answer = schema
            .get_receive_return_value_schema(contract, "agentOf")
            .map_err(|e| anyhow!("the registry schema has no `agentOf` answer: {e:?}"))?;
        Ok(Self {
            client,
            parameter,
            answer,
        })
    }

    /// Returns the agent with `token_id`, or nothing when no such token exists.
    pub async fn agent(&mut self, token_id: u64) -> anyhow::Result<Option<Agent>> {
        let bytes = self
            .parameter
            .serial_value(&Value::String(token_hex(token_id)))
            .map_err(|e| anyhow!("the token identifier cannot be encoded: {e}"))?;
        let parameter = OwnedParameter::try_from(bytes)?;
        let result = self
            .client
            .invoke_raw::<ViewError>(
                "agentOf",
                Amount::zero(),
                None,
                parameter,
                BlockIdentifier::LastFinal,
            )
            .await
            .map_err(|e| anyhow!("the registry refused `agentOf`: {e}"))?;
        let InvokeContractResult::Success {
            return_value: Some(value),
            ..
        } = result
        else {
            bail!("the registry answered `agentOf` without a value");
        };
        let json = self
            .answer
            .to_json(&mut Cursor::new(value.value.as_slice()))
            .map_err(|e| anyhow!("the registry answer cannot be decoded: {e:?}"))?;
        parse_agent(&json)
    }
}

/// Writes a token identifier as the registry stores it: eight bytes, little-endian, in hex.
pub fn token_hex(token_id: u64) -> String {
    hex::encode(token_id.to_le_bytes())
}

/// Reads an agent from the schema JSON of an `agentOf` answer.
pub fn parse_agent(json: &Value) -> anyhow::Result<Option<Agent>> {
    if json.get("None").is_some() {
        return Ok(None);
    }
    let view = json
        .pointer("/Some/0")
        .ok_or_else(|| anyhow!("the registry answer is neither None nor Some"))?;
    let account = |v: Option<&Value>| -> anyhow::Result<AccountAddress> {
        v.and_then(Value::as_str)
            .ok_or_else(|| anyhow!("the registry answer has no account where one is expected"))?
            .parse()
            .map_err(|_| anyhow!("the registry answer holds an invalid account"))
    };
    let token_bytes = hex::decode(
        view["token_id"]
            .as_str()
            .ok_or_else(|| anyhow!("the registry answer has no token identifier"))?,
    )?;
    let token_id = u64::from_le_bytes(
        token_bytes
            .try_into()
            .map_err(|_| anyhow!("the token identifier is not eight bytes"))?,
    );
    let agent_wallet = match view["agent_wallet"].pointer("/Some/0") {
        Some(v) => Some(account(Some(v))?),
        None => None,
    };
    Ok(Some(Agent {
        token_id,
        owner_account: account(view.get("owner_account"))?,
        agent_wallet,
        active: view["status"].get("Active").is_some(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OWNER: &str = "43JZTBYtNQmzy9JfG8x7TyTo5hdLhvYd4HR1x4HLyCBpfgTZkt";
    const WALLET: &str = "3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G";

    /// Returns an `agentOf` answer in the shape the testnet registry gave for token 1514.
    fn answer(wallet: Option<&str>, status: &str) -> Value {
        json!({ "Some": [{
            "agent_uri": { "Some": ["https://example.org/agent-card.json"] },
            "agent_wallet": match wallet { Some(w) => json!({ "Some": [w] }), None => json!({ "None": [] }) },
            "external_reference": { "None": [] },
            "metadata_hash": { "None": [] },
            "on_chain_metadata": [],
            "owner_account": OWNER,
            "registered_at": "2026-11-26T07:40:30.495+00:00",
            "revocation_reason": { "None": [] },
            "revoked_at": { "None": [] },
            "status": { status: [] },
            "token_id": "ea05000000000000"
        }]})
    }

    // --- token_hex ---

    #[test]
    fn a_token_identifier_is_written_little_endian() {
        assert_eq!(token_hex(1514), "ea05000000000000");
    }

    // --- parse_agent ---

    #[test]
    fn an_active_agent_with_a_wallet_is_paid_to_the_wallet() {
        let agent = parse_agent(&answer(Some(WALLET), "Active"))
            .unwrap()
            .unwrap();
        assert_eq!(agent.token_id, 1514);
        assert!(agent.active);
        assert_eq!(agent.payee().to_string(), WALLET);
    }

    #[test]
    fn an_agent_without_a_wallet_is_paid_to_its_owner() {
        let agent = parse_agent(&answer(None, "Active")).unwrap().unwrap();
        assert_eq!(agent.payee().to_string(), OWNER);
    }

    #[test]
    fn a_revoked_agent_is_read_as_inactive() {
        let agent = parse_agent(&answer(None, "Revoked")).unwrap().unwrap();
        assert!(!agent.active);
    }

    #[test]
    fn an_unknown_token_is_read_as_no_agent() {
        assert_eq!(parse_agent(&json!({ "None": [] })).unwrap(), None);
    }
}
