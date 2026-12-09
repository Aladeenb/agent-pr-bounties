// SPDX-License-Identifier: Apache-2.0
//! The connection to a Concordium node.

use anyhow::Context;
use concordium_rust_sdk::v2;

/// Connects to the node gRPC endpoint at `url`, over TLS when the scheme is `https`.
///
/// The public testnet endpoint only speaks TLS, and tonic does not turn TLS on from the
/// scheme alone. This sets it explicitly to keep `https` URLs working.
pub async fn connect(url: &str) -> anyhow::Result<v2::Client> {
    let mut endpoint = v2::Endpoint::from_shared(url.to_string())
        .with_context(|| format!("`{url}` is not a valid node URL"))?;
    if url.starts_with("https://") {
        endpoint =
            endpoint.tls_config(tonic::transport::ClientTlsConfig::new().with_webpki_roots())?;
    }
    v2::Client::new(endpoint)
        .await
        .with_context(|| format!("the Concordium node at {url} cannot be reached"))
}
