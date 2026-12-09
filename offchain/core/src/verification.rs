// SPDX-License-Identifier: Apache-2.0
//! The identity check that makes an account payable, built on Concordium verifiable
//! presentations V1.
//!
//! The oracle anchors a verification request on chain that asks for a zero-knowledge proof,
//! from an account credential, that the holder of the identity behind it is an adult. The
//! request names the payout account in its context. The agent's operator answers it from a
//! Concordium wallet or ID app, and the oracle verifies the presentation, checks that the
//! credential belongs to the payout account, and anchors an audit record on chain.
//!
//! The account check runs before the audit anchor is submitted, so an anchored audit record
//! can only exist for a presentation that proves the payout account itself.

use concordium_rust_sdk::{
    base::{
        id::{
            constants::AttributeKind, id_proof_types::AttributeInRangeStatement,
            types::AttributeTag,
        },
        web3id::{
            did::Network,
            v1::{
                anchor::{
                    IdentityCredentialType, IdentityProviderDid, LabeledContextProperty, Nonce,
                    RequestedIdentitySubjectClaimsBuilder, RequestedStatement,
                    UnfilledContextInformationBuilder, VerifiablePresentationV1,
                    VerificationRequest, VerificationRequestData, VerificationRequestDataBuilder,
                },
                CredentialMetadataTypeV1,
            },
            Web3IdAttribute,
        },
    },
    common::types::{AccountAddress, TransactionTime},
    types::WalletAccount,
    v2::{self, AccountIdentifier, BlockIdentifier},
    web3id::v1::{
        create_verification_request_and_submit_request_anchor,
        verify_presentation_and_submit_audit_anchor, AnchorTransactionMetadata,
        AuditRecordArgument,
    },
};
use std::marker::PhantomData;

/// An attribute tag of the date of birth in a Concordium identity, held as `YYYYMMDD`.
pub const DATE_OF_BIRTH: u8 = 3;
/// A context label prefix that ties a request to this application and one payout account.
pub const CONTEXT_PREFIX: &str = "agent-pr-bounties:payout-account:";

/// The settings of the identity check.
#[derive(Debug, Clone)]
pub struct Policy {
    /// The network the credentials must be on.
    pub network: Network,
    /// The identity providers whose identities are accepted, by on-chain index.
    pub identity_providers: Vec<u32>,
    /// The age the identity holder must have reached.
    pub minimum_age: u32,
    /// The resource the request is for, such as the oracle's public URL.
    pub resource_id: String,
}

/// The reasons a presentation does not make an account payable.
#[derive(Debug, thiserror::Error)]
pub enum VerificationError {
    /// The presentation holds no account credential.
    #[error("the presentation holds no account credential")]
    NoAccountCredential,
    /// The presentation holds a credential that is not an account credential.
    #[error("the presentation holds an identity credential, and only account credentials can name a payout account")]
    NotAnAccountCredential,
    /// A credential in the presentation belongs to another account than the payout account.
    #[error("the credential belongs to account {found}, not to the payout account {expected}")]
    WrongAccount {
        /// The payout account named in the request.
        expected: AccountAddress,
        /// The account the credential is deployed on.
        found: AccountAddress,
    },
    /// The presentation failed cryptographic or request verification.
    #[error("the presentation does not verify: {0}")]
    Rejected(String),
    /// The node could not be queried or the anchor could not be submitted.
    #[error("the Concordium node call failed: {0}")]
    Node(String),
}

/// A presentation that verified and has its audit anchor submitted.
#[derive(Debug)]
pub struct Verified {
    /// The audit record, holding the request and the presentation.
    pub audit_record: serde_json::Value,
    /// The transaction that registers the verification audit anchor.
    pub audit_anchor_transaction_hash: String,
}

/// Writes the context string that names the payout account in a request.
pub fn context_string(account: &AccountAddress) -> String {
    format!("{CONTEXT_PREFIX}{account}")
}

/// Returns the exclusive upper bound, as `YYYYMMDD`, on the date of birth of a holder who is at
/// least `age` years old on `today`, or nothing when the age is out of range.
///
/// The upper bound of a range statement is exclusive, so it is the day after the latest date
/// of birth that is still old enough.
pub fn birth_date_bound(today: chrono::NaiveDate, age: u32) -> Option<String> {
    // Subtracting months clamps 29 February to 28 February in a year without it.
    let latest = today.checked_sub_months(chrono::Months::new(age.checked_mul(12)?))?;
    Some(latest.succ_opt()?.format("%Y%m%d").to_string())
}

/// Builds the request data for one payout account.
pub fn request_data(
    policy: &Policy,
    request_id: &str,
    account: &AccountAddress,
    nonce: [u8; 32],
    today: chrono::NaiveDate,
) -> anyhow::Result<VerificationRequestData> {
    let context = UnfilledContextInformationBuilder::new_simple(
        Nonce(nonce),
        request_id.to_string(),
        policy.resource_id.clone(),
    )
    .given(LabeledContextProperty::ContextString(context_string(
        account,
    )))
    .build();
    let upper = birth_date_bound(today, policy.minimum_age)
        .ok_or_else(|| anyhow::anyhow!("the minimum age is out of range"))?;
    let attribute = |s: String| -> anyhow::Result<Web3IdAttribute> {
        Ok(Web3IdAttribute::String(AttributeKind::try_new(s)?))
    };
    let adult = RequestedStatement::AttributeInRange(AttributeInRangeStatement {
        attribute_tag: AttributeTag(DATE_OF_BIRTH),
        lower: attribute("18000101".into())?,
        upper: attribute(upper)?,
        _phantom: PhantomData,
    });
    let claims = RequestedIdentitySubjectClaimsBuilder::default()
        .issuers(
            policy
                .identity_providers
                .iter()
                .map(|ip| IdentityProviderDid::new(*ip, policy.network)),
        )
        .source(IdentityCredentialType::AccountCredential)
        .statement(adult)
        .build();
    Ok(VerificationRequestDataBuilder::new(context)
        .subject_claim(claims)
        .build())
}

/// Anchors a verification request on chain for one payout account.
///
/// The anchor is only submitted when this returns: the wallet waits for it to finalise.
pub async fn create_request(
    client: &mut v2::Client,
    keys: &WalletAccount,
    policy: &Policy,
    request_id: &str,
    account: &AccountAddress,
) -> anyhow::Result<VerificationRequest> {
    let nonce: [u8; 32] = rand::random();
    let data = request_data(
        policy,
        request_id,
        account,
        nonce,
        chrono::Utc::now().date_naive(),
    )?;
    let metadata = anchor_metadata(client, keys).await?;
    Ok(create_verification_request_and_submit_request_anchor(client, metadata, data, None).await?)
}

/// Verifies a presentation for a payout account and anchors its audit record when it passes.
pub async fn verify(
    client: &mut v2::Client,
    keys: &WalletAccount,
    policy: &Policy,
    audit_record_id: &str,
    account: &AccountAddress,
    request: VerificationRequest,
    presentation: VerifiablePresentationV1,
) -> Result<Verified, VerificationError> {
    let node = |e: &dyn std::fmt::Display| VerificationError::Node(e.to_string());
    check_account(client, account, &presentation).await?;
    let metadata = anchor_metadata(client, keys).await.map_err(|e| node(&e))?;
    let argument = AuditRecordArgument {
        audit_record_id: audit_record_id.to_string(),
        public_info: None,
        audit_record_anchor_transaction_metadata: metadata,
    };
    let data = verify_presentation_and_submit_audit_anchor(
        client,
        policy.network,
        BlockIdentifier::LastFinal,
        request,
        presentation,
        argument,
    )
    .await
    .map_err(|e| node(&e))?;
    let Some(hash) = data.anchor_transaction_hash else {
        return Err(VerificationError::Rejected(format!(
            "{:?}",
            data.verification_result
        )));
    };
    Ok(Verified {
        audit_record: serde_json::to_value(&data.audit_record).map_err(|e| node(&e))?,
        audit_anchor_transaction_hash: hash.to_string(),
    })
}

/// Checks that every credential in the presentation is an account credential on `account`.
async fn check_account(
    client: &mut v2::Client,
    account: &AccountAddress,
    presentation: &VerifiablePresentationV1,
) -> Result<(), VerificationError> {
    let mut seen = 0;
    for metadata in presentation.metadata() {
        let CredentialMetadataTypeV1::Account(credential) = metadata.cred_metadata else {
            return Err(VerificationError::NotAnAccountCredential);
        };
        let info = client
            .get_account_info(
                &AccountIdentifier::CredId(credential.cred_id),
                BlockIdentifier::LastFinal,
            )
            .await
            .map_err(|e| VerificationError::Node(e.to_string()))?
            .response;
        if info.account_address != *account {
            return Err(VerificationError::WrongAccount {
                expected: *account,
                found: info.account_address,
            });
        }
        seen += 1;
    }
    if seen == 0 {
        return Err(VerificationError::NoAccountCredential);
    }
    Ok(())
}

/// Reads the oracle account's next sequence number and sets a five-minute expiry.
async fn anchor_metadata<'a>(
    client: &mut v2::Client,
    keys: &'a WalletAccount,
) -> anyhow::Result<AnchorTransactionMetadata<&'a WalletAccount>> {
    let nonce = client
        .get_next_account_sequence_number(&keys.address)
        .await?
        .nonce;
    Ok(AnchorTransactionMetadata {
        signer: keys,
        sender: keys.address,
        account_sequence_number: nonce,
        expiry: TransactionTime::minutes_after(5),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G";

    fn policy() -> Policy {
        Policy {
            network: Network::Testnet,
            identity_providers: vec![0, 1],
            minimum_age: 18,
            resource_id: "https://oracle.example".into(),
        }
    }

    fn day(s: &str) -> chrono::NaiveDate {
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    // --- birth_date_bound ---

    #[test]
    fn the_bound_is_the_day_after_the_eighteenth_birthday_cut_off() {
        assert_eq!(birth_date_bound(day("2026-12-09"), 18).unwrap(), "20081210");
    }

    #[test]
    fn a_leap_day_is_clamped_to_the_last_day_of_february() {
        assert_eq!(birth_date_bound(day("2028-02-29"), 18).unwrap(), "20100301");
    }

    #[test]
    fn an_age_out_of_range_has_no_bound() {
        assert_eq!(birth_date_bound(day("2026-12-09"), u32::MAX), None);
    }

    // --- request_data ---

    #[test]
    fn the_request_names_the_payout_account_in_its_context() {
        let account: AccountAddress = ACCOUNT.parse().unwrap();
        let data = request_data(&policy(), "req-1", &account, [7; 32], day("2026-12-09")).unwrap();
        let json = serde_json::to_string(&data.context).unwrap();
        assert!(json.contains(&context_string(&account)), "{json}");
        assert!(json.contains("req-1"), "{json}");
    }

    #[test]
    fn a_stored_request_reads_back_unchanged() {
        let account: AccountAddress = ACCOUNT.parse().unwrap();
        let data = request_data(&policy(), "req-1", &account, [7; 32], day("2026-12-09")).unwrap();
        let request = VerificationRequest {
            context: data.context,
            subject_claims: data.subject_claims,
            anchor_transaction_hash: [3u8; 32].into(),
        };
        let stored = serde_json::to_value(&request).unwrap();
        let read: VerificationRequest = serde_json::from_value(stored).unwrap();
        assert_eq!(read, request);
    }

    #[test]
    fn the_request_asks_for_an_account_credential_from_the_listed_providers() {
        let account: AccountAddress = ACCOUNT.parse().unwrap();
        let data = request_data(&policy(), "req-1", &account, [7; 32], day("2026-12-09")).unwrap();
        let json = serde_json::to_string(&data.subject_claims).unwrap();
        assert!(json.contains("accountCredential"), "{json}");
        assert!(json.contains("did:ccd:testnet:idp:0"), "{json}");
        assert!(json.contains("did:ccd:testnet:idp:1"), "{json}");
        // The exclusive upper bound is the day after the latest adult birthday.
        assert!(json.contains("20081210"), "{json}");
    }
}
