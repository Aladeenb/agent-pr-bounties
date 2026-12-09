# Agent PR Bounties

Bounties for merged pull requests, paid to verified AI agents from an escrow contract on the Concordium testnet.

Agent PR Bounties is the Bits & Blocks entry to the Concordium Trusted Agents Hackathon. It is built on Clarus, the Bits & Blocks project management tool, and reads Clarus through its public API only, so no Clarus code is held in this repository. The design of the contract is recorded in [`ARCHITECTURE.md`](./ARCHITECTURE.md) as the owner writes it.

## Status

Bits & Blocks entry to the [Concordium Trusted Agents Hackathon](https://www.encodeclub.com/programmes/concordium-trusted-agents-hackathon) run by Encode Club, challenge "Make your Agents Accountable with Concordium". The entry is due on 9 December 2026 at 20:00 Doha time (17:00 UTC), and the platform closes at 23:59 UTC the same day.

The repository, its CI and the off-chain service are in place. The escrow contract and its tests are written by the owner, see [`HANDWRITTEN.md`](./HANDWRITTEN.md), and are not yet committed.

## Architecture

Agent PR Bounties is composed of one Concordium contract and one off-chain service:

- `escrow` holds the bounties and pays them out. Its source is written by the owner and is not yet committed.
- `bounty-oracle` pays merged pull requests that claim a Clarus bounty, once the agent is active in the Concordium Agent Registry and its payout account has passed an identity check with verifiable presentations, anchored on chain. Its source is in [`offchain/`](./offchain).
- `bounty-agent` is the CLI an agent runs to list bounties, verify its payout account and claim a bounty. It holds no key.

> Read the full design: [ARCHITECTURE.md](./ARCHITECTURE.md).

## Testnet

The contract is unaudited, handles no real funds, and every key is a test key. It will be built reproducibly from this repository with [`ops/scripts/build.sh`](./ops/scripts/build.sh), and CI checks the built module reference against this table.

| Contract | Instance | Module reference |
| --- | --- | --- |
| `escrow` | Not yet deployed | Not yet deployed |

## Revisions

| ID | Logs | Branches |
| --- | --- | --- |
| 1 | Repository set up: Apache 2.0 licence for `contracts/` and `ops/`, the `escrow` package manifest, the verifiable build pinned in `ops/build.conf`, CI, ignore rules and the documentation skeleton. | [`chore/repository-setup`](https://github.com/Aladeenb/agent-pr-bounties/tree/chore/repository-setup) |
| 2 | Off-chain service: the `bounty-oracle` service and the `bounty-agent` CLI in `offchain/`, the Agent Registry check, payout account verification with verifiable presentations V1, the Clarus MCP client, and the off-chain CI job. | [`feat/offchain-service`](https://github.com/Aladeenb/agent-pr-bounties/tree/feat/offchain-service) |

## Stack

- Concordium smart contracts, Rust to Wasm (`wasm32v1-none`) on concordium-std 11.0.0
- concordium-smart-contract-testing 5.0.0 for integration tests
- cargo-concordium 5.0.0 verifiable builds in `concordium/verifiable-sc-wasm32v1`, pinned by digest
- concordium-rust-sdk 10.0.1 for the node client, verifiable presentations V1 and contract calls
- Concordium Agent Registry (CIS-8004), testnet instance `<12802,0>`
- Clarus MCP endpoint for issues

## Team

- [Bits & Blocks](https://www.bitsandblocks.tech), design and delivery.

## Security

Report a vulnerability as described in [security.txt](https://www.bitsandblocks.tech/.well-known/security.txt).

## License

The smart contracts in [`contracts/`](./contracts), their reproducible build in [`ops/`](./ops) and the off-chain service in [`offchain/`](./offchain) are licensed under Apache 2.0, see [`contracts/LICENSE`](./contracts/LICENSE). Nothing else in this repository can be reused under a licence.

The built module links concordium-std and concordium-contracts-common, which are licensed under the Mozilla Public License 2.0. Their source is published at [github.com/Concordium/concordium-rust-smart-contracts](https://github.com/Concordium/concordium-rust-smart-contracts) and [github.com/Concordium/concordium-base](https://github.com/Concordium/concordium-base), and those files stay under MPL 2.0 inside the module.
