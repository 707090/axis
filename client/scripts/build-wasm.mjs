#!/usr/bin/env node
/**
 * wasm-pack requires crate-type cdylib. Host builds must stay rlib-only so
 * axis-engine can be used as a build-dependency without cargo#6313 collisions.
 * Inject cdylib for this wasm build, then restore Cargo.toml.
 *
 * Pass `--no-opt` (used by `npm run predev`) to skip Binaryen `wasm-opt`, which
 * dominates cold `npm run dev` wall time. Production `prebuild` keeps optimization.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const scriptsDir = dirname(fileURLToPath(import.meta.url));
const clientDir = join(scriptsDir, "..");
const repoRoot = join(clientDir, "..");
const cargoToml = join(repoRoot, "engine", "Cargo.toml");
const noOpt = process.argv.includes("--no-opt");
const original = readFileSync(cargoToml, "utf8");
const patched = original.replace(
  /crate-type\s*=\s*\[[^\]]*\]/,
  'crate-type = ["cdylib", "rlib"]',
);

if (patched === original) {
  console.error("build-wasm: failed to find crate-type in engine/Cargo.toml");
  process.exit(1);
}

const wasmPackArgs = [
  "build",
  join(repoRoot, "engine"),
  "--target",
  "web",
  "--out-dir",
  join(repoRoot, "client", "src", "game", "engine", "pkg"),
];
if (noOpt) {
  wasmPackArgs.push("--no-opt");
}
wasmPackArgs.push("--", "--features", "wasm");

writeFileSync(cargoToml, patched);
let status = 1;
try {
  const result = spawnSync("wasm-pack", wasmPackArgs, {
    stdio: "inherit",
    cwd: repoRoot,
  });
  status = result.status ?? 1;
} finally {
  writeFileSync(cargoToml, original);
}
process.exit(status);
