// SPDX-License-Identifier: Apache-2.0
//! The oracle's payout call to the escrow contract.
//!
//! The contract is written by the owner, so this module makes no assumption about its
//! parameter types. The entrypoint name and a JSON parameter template are configured, the
//! placeholders in the template are filled for each payout, and the parameter is encoded
//! with the schema embedded in the deployed module. This keeps the oracle working across
//! contract revisions without a code change, to guarantee one contract interface: its own
//! schema.
//!
//! Placeholders, replaced in every JSON string of the template:
//! `{issue_id}`, `{account}`, `{pr_number}` and `{pr_url}`.

use anyhow::{anyhow, Context};
use concordium_rust_sdk::{
    common::types::{AccountAddress, Amount},
    contract_client::{ContractClient, ViewError},
    smart_contracts::common::OwnedParameter,
    types::{ContractAddress, WalletAccount},
    v2,
};
use serde_json::Value;

/// A marker type for the escrow's contract client.
pub enum EscrowContract {}

/// The escrow instance and the payout call configured for it.
pub struct Escrow {
    client: ContractClient<EscrowContract>,
    entrypoint: String,
    template: Value,
}

/// The values filled into the parameter template for one payout.
#[derive(Debug, Clone)]
pub struct PayoutArgs<'a> {
    /// The Clarus issue the bounty belongs to.
    pub issue_id: &'a str,
    /// The account to pay.
    pub account: &'a AccountAddress,
    /// The merged pull request number.
    pub pr_number: u64,
    /// The merged pull request page.
    pub pr_url: &'a str,
}

impl Escrow {
    /// Connects to the escrow instance and reads its name and embedded schema from the chain.
    pub async fn connect(
        client: v2::Client,
        address: ContractAddress,
        entrypoint: String,
        template: Value,
    ) -> anyhow::Result<Self> {
        let client = ContractClient::create(client, address)
            .await
            .with_context(|| format!("the escrow instance {address} cannot be read"))?;
        let escrow = Self {
            client,
            entrypoint,
            template,
        };
        // A template that cannot be encoded fails at start-up rather than at the first payout.
        escrow.parameter(&PayoutArgs {
            issue_id: "00000000-0000-0000-0000-000000000000",
            account: &AccountAddress([0; 32]),
            pr_number: 0,
            pr_url: "https://github.com/",
        })?;
        Ok(escrow)
    }

    /// Dry-runs the payout, then sends it and returns the transaction hash.
    ///
    /// A payout the contract would refuse is never sent, so it costs no energy.
    pub async fn pay(
        &mut self,
        keys: &WalletAccount,
        args: &PayoutArgs<'_>,
    ) -> anyhow::Result<String> {
        let parameter = self.parameter(args)?;
        let builder = self
            .client
            .dry_run_update_raw::<ViewError>(
                &self.entrypoint,
                Amount::zero(),
                keys.address,
                parameter,
            )
            .await
            .map_err(|e| anyhow!("the escrow refuses the payout in a dry run: {e}"))?;
        let handle = builder
            .send(keys)
            .await
            .context("the payout transaction could not be sent")?;
        Ok(handle.hash().to_string())
    }

    /// Encodes the payout parameter with the module's embedded schema.
    fn parameter(&self, args: &PayoutArgs<'_>) -> anyhow::Result<OwnedParameter> {
        let schema = self
            .client
            .schema
            .as_ref()
            .as_ref()
            .ok_or_else(|| anyhow!("the escrow module has no embedded schema"))?;
        let contract = self.client.contract_name.as_contract_name().contract_name();
        let ty = schema
            .get_receive_param_schema(contract, &self.entrypoint)
            .map_err(|e| {
                anyhow!(
                    "the schema has no parameter for `{contract}.{}`: {e:?}",
                    self.entrypoint
                )
            })?;
        let json = fill(&self.template, args);
        let bytes = ty
            .serial_value(&json)
            .map_err(|e| anyhow!("the parameter template does not match the schema: {e}"))?;
        OwnedParameter::try_from(bytes).map_err(|e| anyhow!("the parameter is too large: {e}"))
    }
}

/// Replaces the placeholders in every string of the template.
pub fn fill(template: &Value, args: &PayoutArgs<'_>) -> Value {
    match template {
        Value::String(s) => Value::String(
            s.replace("{issue_id}", args.issue_id)
                .replace("{account}", &args.account.to_string())
                .replace("{pr_number}", &args.pr_number.to_string())
                .replace("{pr_url}", args.pr_url),
        ),
        Value::Array(items) => Value::Array(items.iter().map(|v| fill(v, args)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), fill(v, args)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // --- fill ---

    #[test]
    fn placeholders_are_filled_at_every_depth() {
        let account = AccountAddress([1; 32]);
        let args = PayoutArgs {
            issue_id: "58347A",
            account: &account,
            pr_number: 12,
            pr_url: "https://github.com/o/r/pull/12",
        };
        let template = json!({
            "issue": "{issue_id}",
            "to": { "Account": ["{account}"] },
            "memo": "PR #{pr_number} {pr_url}",
            "amount": 5,
        });
        assert_eq!(
            fill(&template, &args),
            json!({
                "issue": "58347A",
                "to": { "Account": [account.to_string()] },
                "memo": "PR #12 https://github.com/o/r/pull/12",
                "amount": 5,
            })
        );
    }
}
