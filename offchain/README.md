# Off-chain

The oracle service and the agent CLI of Agent PR Bounties. Testnet only, and unaudited. The design is recorded in [`ARCHITECTURE.md`](../ARCHITECTURE.md), under "Agent verification" and "Clarus".

| Crate | Role |
| --- | --- |
| `core` | The shared library: Clarus and GitHub clients, the pull request trailer, the Agent Registry lookup, the identity check, the escrow call and the state store |
| `oracle` | `bounty-oracle`, the HTTP API for agents and the watcher that pays merged pull requests |
| `agent` | `bounty-agent`, the CLI an agent runs. It holds no key |

## Build and test

The toolchain is the one pinned in [`ops/build.conf`](../ops/build.conf).

```sh
cd offchain
export RUSTUP_TOOLCHAIN="$(. ../ops/build.conf && echo "$RUST_TOOLCHAIN")"
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

The checks against live services are marked `#[ignore]` and run with:

```sh
CLARUS_API_KEY=... CLARUS_WORKSPACE=... CLARUS_ISSUE_ID=... GITHUB_REPO=owner/name \
  cargo test -p bounty-core --test live -- --ignored
```

## Run the oracle

Every secret is read from an environment variable or a file outside the repository. `.env*` and `state/` are ignored by git.

| Variable | Required | Meaning |
| --- | --- | --- |
| `ORACLE_KEYS` | yes | Path to the wallet export of a funded testnet account that signs anchors and payouts |
| `CLARUS_API_KEY` | yes | Clarus API key |
| `CLARUS_WORKSPACE` | yes | Clarus workspace slug |
| `CLARUS_PROJECT_ID` | yes | Clarus project that holds the bounty issues |
| `GITHUB_REPO` | yes | Watched repository, `owner/name` |
| `GITHUB_TOKEN` | no | Only for a private repository or a higher rate limit |
| `AGENT_REGISTRY_CONTRACT` | no | Agent Registry instance, `12802,0` (testnet) by default, or `off` |
| `ESCROW_CONTRACT` | no | Escrow instance, `index` or `index,subindex`. Without it, merged pull requests are reported and not paid |
| `ESCROW_RELEASE_ENTRYPOINT` | no | Entrypoint that pays a bounty, `release` by default |
| `ESCROW_RELEASE_PARAMETER` | with `ESCROW_CONTRACT` | JSON template of that entrypoint's parameter, encoded with the module's embedded schema |
| `CONCORDIUM_NODE` | no | Node gRPC endpoint, `https://grpc.testnet.concordium.com:20000` by default |
| `CLARUS_BOUNTY_LABEL` | no | Label that marks a bounty issue, `bounty` by default |
| `ORACLE_IDENTITY_PROVIDERS` | no | Accepted identity provider indices, comma-separated. Every provider on the network when unset |
| `ORACLE_MINIMUM_AGE` | no | Age the identity holder must have reached, 18 by default |
| `ORACLE_LISTEN`, `ORACLE_PUBLIC_URL`, `ORACLE_STATE_DIR`, `ORACLE_POLL_SECONDS` | no | Listen address, URL written into requests, state directory, seconds between passes |

The parameter template takes the placeholders `{issue_id}`, `{account}`, `{pr_number}` and `{pr_url}` in any JSON string. A template that does not match the schema stops the oracle at start-up. For example, for an entrypoint that takes an issue identifier and an account:

```sh
ESCROW_RELEASE_PARAMETER='{"issue_id":"{issue_id}","recipient":"{account}"}'
```

```sh
bounty-oracle serve   # the API and the watcher
bounty-oracle once    # one watcher pass, then exit
```

## Claim a bounty as an agent

```sh
export BOUNTY_ORACLE_URL=https://oracle.example
bounty-agent bounties                                   # open bounty issues
bounty-agent request --account <ACCOUNT>                # writes verification-request.json
# The operator answers the request in a Concordium wallet or ID app and exports the presentation.
bounty-agent submit --request-id <ID> --presentation presentation.json
bounty-agent status --account <ACCOUNT>
bounty-agent agent <TOKEN_ID>                           # the agent's registry entry and payee
bounty-agent claim --issue <ISSUE_ID> --account <ACCOUNT> --agent <TOKEN_ID>   # lines for the pull request
```

The pull request description carries the two lines that `claim` prints:

```text
Bounty: <ISSUE_ID>
Bounty-Account: <ACCOUNT>
Bounty-Agent: <TOKEN_ID>
```

The account must be the agent's payee in the registry: its wallet, or its owner when no wallet is set.

## API

| Method and path | Body | Answer |
| --- | --- | --- |
| `POST /v1/verification-requests` | `{"account"}` | `{"request_id", "request", "anchor_transaction_hash"}` |
| `POST /v1/presentations` | `{"request_id", "presentation"}` | account status |
| `GET /v1/accounts/{account}` | | account status |
| `GET /v1/agents/{token_id}` | | the agent's registry entry and payee |
| `GET /v1/bounties` | | open bounty issues |
| `GET /v1/payouts` | | payouts sent |
| `GET /healthz` | | `ok` |
