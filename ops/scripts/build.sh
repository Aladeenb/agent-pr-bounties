#!/usr/bin/env bash
#
# Builds every package in PACKAGES as a verifiable module in the digest-pinned image, with
# the image and build command recorded in the module, then verifies each module against
# its source archive.
# Writes ops/out/<package>.wasm.v1, ops/out/<package>.wasm.v1.tar and ops/out/hashes.json.
#
# A module reference is the SHA-256 of the .wasm.v1 file: the serialised module, a 4-byte
# version followed by the 4-byte length and the Wasm bytes.

. "$(dirname "${BASH_SOURCE[0]}")/_common.sh"

require_contract_source
require_build_tools

echo "bldimg:      $BLDIMG"
echo "             ($BLDIMG_TAG)"
echo "toolchain:   $RUST_TOOLCHAIN ($WASM_TARGET)"
echo "bldopt:      ${BLDOPT[*]:-(none)}"
echo

mkdir -p "$OPS_DIR/out"
for pkg in "${PACKAGES[@]}"; do
  module="$OPS_DIR/out/$pkg.wasm.v1"
  rm -f "$module" "$module.tar"
  (
    cd "$REPO_DIR/contracts/$pkg"
    cargo concordium build \
      --verifiable \
      --verifiable-image "$BLDIMG" \
      --out "$module" \
      ${BLDOPT[@]+-- "${BLDOPT[@]}"}
    cargo concordium verify-build --module "$module" --source "$module.tar"
  )
done

{
  echo "{"
  echo "  \"bldimg\": \"$BLDIMG\","
  echo "  \"rust_toolchain\": \"$RUST_TOOLCHAIN\","
  echo "  \"modules\": {"
  last="${PACKAGES[${#PACKAGES[@]}-1]}"
  for pkg in "${PACKAGES[@]}"; do
    sep=","; [ "$pkg" = "$last" ] && sep=""
    echo "    \"$pkg\": {"
    echo "      \"module_reference\": \"$(sha256_of "$OPS_DIR/out/$pkg.wasm.v1")\","
    echo "      \"source_sha256\": \"$(sha256_of "$OPS_DIR/out/$pkg.wasm.v1.tar")\""
    echo "    }$sep"
  done
  echo "  }"
  echo "}"
} > "$OPS_DIR/out/hashes.json"

echo
cat "$OPS_DIR/out/hashes.json"
