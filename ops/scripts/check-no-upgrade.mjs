// SPDX-License-Identifier: Apache-2.0
//
// Checks that the escrow module cannot replace its own code by reading the built module
// rather than the source.
// A Concordium V1 contract can only replace its code via the `upgrade` host function, which
// a module reaches by importing it as module "concordium", name "upgrade"
// (concordium-std 11.0.0, src/prims.rs). An upgrade path cannot exist without that import.
//
//   node ops/scripts/check-no-upgrade.mjs [path to escrow.wasm.v1]

import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..", "..");

if (!existsSync(join(repo, "contracts", "escrow", "src", "lib.rs"))) {
  console.log("contracts/escrow/src/lib.rs does not exist yet: nothing to check.");
  process.exit(0);
}

const path = process.argv[2] ?? join(here, "..", "out", "escrow.wasm.v1");
const file = readFileSync(path);

// A .wasm.v1 file is a 4-byte big-endian version, a 4-byte big-endian length, then the Wasm.
if (file.length < 8 || file.readUInt32BE(0) !== 1 || file.readUInt32BE(4) !== file.length - 8) {
  console.error(`${path}: not a V1 Concordium module`);
  process.exit(1);
}
const module = new WebAssembly.Module(file.subarray(8));
const imports = WebAssembly.Module.imports(module);
const exportsList = WebAssembly.Module.exports(module).map((e) => e.name);

console.log(`${path}: ${imports.length} host imports, ${exportsList.length} exports`);
if (!imports.some((i) => i.module === "concordium")) {
  console.error("no concordium host imports found: this does not look like a Concordium contract");
  process.exit(1);
}
if (!exportsList.some((name) => name.startsWith("init_"))) {
  console.error("no init_ export found: this file is not a contract module");
  process.exit(1);
}
const upgrade = imports.filter((i) => i.module === "concordium" && i.name === "upgrade");
if (upgrade.length > 0) {
  console.error("escrow can replace its own code:", upgrade);
  process.exit(1);
}
console.log("escrow has no concordium.upgrade import and cannot replace its own code");
