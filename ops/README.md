# Reproducible build

Builds `escrow` from this repository's source as a verifiable Concordium module, in a digest-pinned container. This builds from source in a pinned container to let anyone check that a deployed module runs exactly this code. The contract can only be used on testnet, is unaudited, and cannot be used with real funds.

The scripts need Docker and the toolchain pinned in [`build.conf`](./build.conf):

```bash
rustup toolchain install 1.85.1 --profile minimal --target wasm32v1-none
cargo +1.85.1 install cargo-concordium --locked --version 5.0.0
```

```bash
bash ops/scripts/build.sh                # Writes ops/out/escrow.wasm.v1, its source archive and ops/out/hashes.json
node ops/scripts/check-no-upgrade.mjs    # Checks the module to confirm that escrow cannot replace its code
```

Both scripts exit with status 0 and a message while `contracts/escrow/src/lib.rs` does not exist.

The image is pinned by digest in `build.conf`, and cargo-concordium records the image, the build command and the SHA-256 of the source archive in the module. The Rust version cannot be pinned by the image: cargo-concordium 5.0.0 reads it from `rustc --version` on the host and the image installs it at build time. This pins it in `build.conf` and forces it through `RUSTUP_TOOLCHAIN` to keep every build on 1.85.1, the version the image ships.

A module reference is the SHA-256 of the `.wasm.v1` file. `ops/out/hashes.json` holds it for each module, and CI compares it with the Testnet table in the root `README.md`.

A deployed module can be checked against its source archive:

```bash
cargo +1.85.1 concordium verify-build --module ops/out/escrow.wasm.v1 --source ops/out/escrow.wasm.v1.tar
shasum -a 256 ops/out/escrow.wasm.v1     # The module reference shown on CCDExplorer
```

The image is published for linux/amd64 only. On an arm64 host it runs under emulation, which `_common.sh` requests through `DOCKER_DEFAULT_PLATFORM`.
