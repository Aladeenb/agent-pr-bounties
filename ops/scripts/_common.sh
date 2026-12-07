# shellcheck shell=bash
# A helper file that the other scripts source.
# It cannot be executed on its own.

set -euo pipefail

OPS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_DIR="$(cd "$OPS_DIR/.." && pwd)"
# shellcheck source=../build.conf
. "$OPS_DIR/build.conf"

# Exits with status 0 and a message while a package has no contract source.
# This lets the scripts and CI pass before the owner's first commit to the escrow source.
require_contract_source() {
  local pkg
  for pkg in "${PACKAGES[@]}"; do
    if [ ! -f "$REPO_DIR/contracts/$pkg/src/lib.rs" ]; then
      echo "contracts/$pkg/src/lib.rs does not exist yet: nothing to build or check."
      exit 0
    fi
  done
}

# Exits with an error when Docker or the pinned cargo-concordium cannot be used.
require_build_tools() {
  command -v docker >/dev/null 2>&1 || { echo "error: docker is required" >&2; exit 1; }
  docker info >/dev/null 2>&1 || { echo "error: the Docker daemon is not reachable" >&2; exit 1; }
  local found
  found="$(cargo concordium --version 2>/dev/null | awk '{print $2}')" || true
  if [ "$found" != "$CARGO_CONCORDIUM_VERSION" ]; then
    echo "error: cargo-concordium $CARGO_CONCORDIUM_VERSION is required, found '${found:-none}'" >&2
    echo "       cargo +$RUST_TOOLCHAIN install cargo-concordium --locked --version $CARGO_CONCORDIUM_VERSION" >&2
    exit 1
  fi
}

# The toolchain and platform forced onto cargo-concordium and the Docker client.
# This sets RUSTUP_TOOLCHAIN to stop any file in the source from swapping the toolchain,
# and the default platform to run the amd64-only image on any host.
export RUSTUP_TOOLCHAIN="$RUST_TOOLCHAIN"
export DOCKER_DEFAULT_PLATFORM="$BUILD_PLATFORM"

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}
