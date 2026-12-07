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

Filled by the off-chain service package.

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
| **Off-chain service, agent CLI and their workspace (`offchain/`)** | The service that reads Clarus and the CLI that agents run are a separate package with their own dependencies, licence and CI job. | The package that builds them, which adds `offchain/`, its licence and its CI job |
| **Fuzzing** | A property test on the escrow is the first bar, and a fuzz crate would need its own toolchain and lockfile before the contract exists. | The escrow passes its property test on testnet and the owner asks for coverage beyond it |
| **Figures in `static/`** | A figure can only be kept accurate against a settled design, and the design changes during the hackathon. | The architecture is settled after the hackathon |
| **Mainnet deployment** | The contract is unaudited, and custody and payout authority are decisions the owner has not made. | An independent review of the contract with no open critical finding, and the owner's decision on custody and payout authority |
| **Protocol-Level Locks** | Protocol-Level Locks are listed as in development, not shipped, on the Concordium roadmap read on 7 December 2026,[^2] so the escrow can only hold funds in a smart contract. | Concordium ships them and confirms the date on its own roadmap |

## References

[^1]: cargo-concordium 5.0.0, "Reproducible and verifiable builds" and the 5.0.0 changelog entry, tag `releases/cargo-concordium/5.0.0`. [github.com/Concordium/concordium-smart-contract-tools/tree/releases/cargo-concordium/5.0.0/cargo-concordium](https://github.com/Concordium/concordium-smart-contract-tools/tree/releases/cargo-concordium/5.0.0/cargo-concordium)
[^2]: Concordium roadmap, read 7 December 2026. [concordium.com/roadmap](https://www.concordium.com/roadmap)
