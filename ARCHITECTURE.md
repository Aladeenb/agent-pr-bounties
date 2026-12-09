# Architecture

This file is the architecture record that sets out what is built, why each decision was settled the way it was, and what is deliberately not built. A component a reader might expect can only be absent if it is named under "Exclusions", with the trigger that would change it.

## Flow

Filled by the escrow contract package, with the contract written by the owner (see [`HANDWRITTEN.md`](./HANDWRITTEN.md)).

## Escrow contract

Filled by the escrow contract package.

## Storage

Filled by the escrow contract package.

## Functions

Filled by the escrow contract package.

## Errors

Filled by the escrow contract package.

## Events

Filled by the escrow contract package.

## Roles

Filled by the escrow contract package.

## Agent verification

An agent is paid only when two checks pass: the agent is registered and active in the Concordium Agent Registry, and the payout account has passed an identity check.

### Agent Registry

The Agent Registry (CIS-8004) records each agent as a token with an owner account, an optional payment wallet and a status.[^4] The oracle reads the testnet instance at `<12802,0>` by default, which the testnet node reported as `init_CIS-8004` with an embedded schema on 9 December 2026. It calls `agentOf` and decodes the answer with that schema ([`offchain/core/src/registry.rs`](./offchain/core/src/registry.rs)). A claim names the agent's token, and is paid only when:

- the token exists and its status is `Active`;
- the payout account is the agent's payment wallet, or its owner account when no wallet is set.

This ties a payout to an agent its owner registered and has not revoked, so revoking an agent in the registry stops its payouts.

### Identity check

An account can only be paid once the oracle has verified it. The check uses Concordium verifiable presentations V1, which anchor both the request and the outcome on chain.[^3] The oracle code is in [`offchain/core/src/verification.rs`](./offchain/core/src/verification.rs).

1. The agent asks the oracle for a verification request for its payout account (`POST /v1/verification-requests`).
2. The oracle builds a request whose context holds a fresh 32-byte nonce, the request identifier, the oracle URL and the string `agent-pr-bounties:payout-account:<account>`. It asks for one claim: a zero-knowledge proof, from an account credential, that the date of birth in the identity behind it is at least 18 years before today. The oracle anchors the request on chain with a `register_data` transaction, the verification request anchor.
3. The agent's operator answers the request in a Concordium wallet or ID app with the identity behind the payout account, and the agent hands the presentation to the oracle (`POST /v1/presentations`).
4. The oracle checks that every credential in the presentation is an account credential deployed on the payout account, by looking each credential registration ID up on chain. Only then does it verify the presentation against the anchored request, which submits the verification audit anchor. The audit record is stored privately in the oracle's state directory.

Each anchored request costs the oracle a transaction fee, and the request endpoint is open. An open request for the same account younger than 30 minutes is therefore handed out again, the account must exist on chain, and at most 100 requests are open at once. This caps the fees an anonymous caller can spend to keep the oracle account funded for payouts.

The account check runs before the audit anchor is submitted. This prevents an audit anchor for a presentation from another account to guarantee that every anchored verification proves the payout account itself.

Only an account credential is accepted, not an identity credential. An identity credential proves facts about an identity without naming an account, so it cannot tie the proof to the account that receives the payout.

On mainnet, an identity is issued only after the holder completes an identity provider's verification process.[^5] How far a testnet identity provider checks its holders is not documented in the sources read, so a passing age proof on testnet is taken to show that the flow works end to end, not that a real adult stands behind the account.

### Claim and payout

The payout account and the agent are named in the pull request description, not tied to a GitHub login:

```text
Bounty: <Clarus issue ID>
Bounty-Account: <account>
Bounty-Agent: <registry token ID>
```

Only the author and the maintainers can edit a pull request description. This prevents a third party from registering someone else's GitHub login to guarantee that a payout goes to the account the author named. The parser is [`offchain/core/src/link.rs`](./offchain/core/src/link.rs).

When a pull request is merged, the oracle pays it once all of the following hold. The watcher is [`offchain/oracle/src/watcher.rs`](./offchain/oracle/src/watcher.rs).

- The description holds one `Bounty:` line, one `Bounty-Account:` line and one `Bounty-Agent:` line.
- The agent is active in the registry and the account is its payee.
- The account is verified.
- The Clarus issue carries the bounty label, sits in the configured project, and is not done or archived.
- The escrow call succeeds in a dry run.

The payout is written to the state file before Clarus is told. This prevents a Clarus failure from causing a second payout for the same pull request.

The escrow call itself is configured rather than coded. The oracle reads the entrypoint name and a JSON parameter template from its settings, fills in the issue, account and pull request, and encodes the parameter with the schema embedded in the deployed module ([`offchain/core/src/escrow.rs`](./offchain/core/src/escrow.rs)). This keeps the oracle independent of the contract's types, which the owner writes. A template that does not match the schema stops the oracle at start-up.

## Clarus

Clarus is read and written through its MCP endpoint, `https://app.clar.team/api/mcp`, the only Clarus API found on 9 December 2026. Each call is one stateless JSON-RPC `tools/call` request with a bearer API key ([`offchain/core/src/clarus.rs`](./offchain/core/src/clarus.rs)). No Clarus code is held in this repository.

| Tool | Used for |
| --- | --- |
| `get_issue` | Checking the issue a pull request claims: project, labels and status |
| `search_issues` | Listing the open bounty issues for `bounty-agent bounties` |
| `add_issue_comment` | Recording the payout transaction on the issue |
| `set_issue_status` | Moving the issue to `DONE` once paid |

A Clarus issue is a bounty when it carries the `bounty` label (configurable) in the configured project. The amount is held by the escrow contract, not by Clarus.

## Clarus

Filled by the off-chain service package. Clarus is read through its public API only, and no Clarus code is held in this repository.

## Build

Filled by the escrow contract package, once the first module is built. The build image and Rust version are pinned in [`ops/build.conf`](./ops/build.conf).[^1]

## Security

Filled by the escrow contract package.

## Exclusions

Each line is a decision that carries a stated trigger, rather than something nobody considered. Any line here can be disputed by a reviewer. This writes them down to let a reviewer disagree.

| Not built | Why not | Trigger |
| --- | --- | --- |
| **Contract logic and its tests** | The escrow contract and its integration tests can only be written by the owner, in the owner's own commits, so the repository setup holds the manifest and no source. | The owner's own commits to the paths in [`HANDWRITTEN.md`](./HANDWRITTEN.md) |
| **Agent Card check** | The registry pins the SHA-256 of each agent's card, but the oracle pays on the token's status and payee only, since the card describes the agent and does not change who is paid. | A bounty that depends on an agent's declared skills, read from its card |
| **CIS-8 external keys** | The CIS-8 key registry (`<12801,0>` on testnet) binds keys on other chains to an owner, and every payout here is on Concordium. | A bounty paid on another chain |
| **Agent proof without an operator** | A presentation is produced by a Concordium wallet or ID app that holds the identity, so a person answers each verification request once per payout account. The CLI holds no key. | An agent framework that can hold identity credentials and prove V1 requests itself, and the owner's decision to let it |
| **Hosted oracle** | The oracle runs where its operator starts it, with the oracle key on that machine, since custody of a payout key is a decision the owner has not made. | The owner's decision on where the oracle key is held |
| **Fuzzing** | A property test on the escrow is the first bar, and a fuzz crate would need its own toolchain and lockfile before the contract exists. | The escrow passes its property test on testnet and the owner asks for coverage beyond it |
| **Figures in `static/`** | A figure can only be kept accurate against a settled design, and the design changes until the escrow contract is committed. | The owner commits the escrow contract and settles the architecture |
| **Mainnet deployment** | The contract is unaudited, and custody and payout authority are decisions the owner has not made. | An independent review of the contract with no open critical finding, and the owner's decision on custody and payout authority |
| **Protocol-Level Locks** | Protocol-Level Locks are listed as in development, not shipped, on the Concordium roadmap read on 7 December 2026,[^2] so the escrow can only hold funds in a smart contract. | Concordium ships them and confirms the date on its own roadmap |

## References

[^1]: cargo-concordium 5.0.0, "Reproducible and verifiable builds" and the 5.0.0 changelog entry, tag `releases/cargo-concordium/5.0.0`. [github.com/Concordium/concordium-smart-contract-tools/tree/releases/cargo-concordium/5.0.0/cargo-concordium](https://github.com/Concordium/concordium-smart-contract-tools/tree/releases/cargo-concordium/5.0.0/cargo-concordium)
[^2]: Concordium roadmap, read 7 December 2026. [concordium.com/roadmap](https://www.concordium.com/roadmap)
[^3]: concordium-rust-sdk 10.0.1, module `web3id::v1` and example `web3id_v1_verification_flow`; concordium_base 11.0.0, module `web3id::v1::anchor`. [docs.rs/concordium-rust-sdk/10.0.1](https://docs.rs/concordium-rust-sdk/10.0.1)
[^4]: Concordium, "Agent Registry" technical reference and CIS-8004, read 9 December 2026. The testnet addresses `<12802,0>` and `<12801,0>` were read from the testnet node (`https://grpc.testnet.concordium.com:20000`) on the same day. [docs.concordium.com/en/mainnet/technical-reference/agent-registry](https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/index.html), [proposals.concordium.com/CIS/cis-8004.html](https://proposals.concordium.com/CIS/cis-8004.html)
[^5]: Concordium, "Identity processes", governance document. [docs.concordium.com/governance/identity/identity_processes.pdf](https://docs.concordium.com/governance/identity/identity_processes.pdf)
