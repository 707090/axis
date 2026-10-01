#!/usr/bin/env node
/**
 * wasm-pack requires crate-type cdylib. Host builds must stay rlib-only so
 * axis-engine can be used as a build-dependency without cargo#6313 collisions.
 * Inject cdylib for this wasm build, then restore Cargo.toml.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const scriptsDir = dirname(fileURLToPath(import.meta.url));
const clientDir = join(scriptsDir, "..");
const repoRoot = join(clientDir, "..");
const cargoToml = join(repoRoot, "engine", "Cargo.toml");
const original = readFileSync(cargoToml, "utf8");
const patched = original.replace(
  /crate-type\s*=\s*\[[^\]]*\]/,
  'crate-type = ["cdylib", "rlib"]',
);

if (patched === original) {
  console.error("build-wasm: failed to find crate-type in engine/Cargo.toml");
  process.exit(1);
}

writeFileSync(cargoToml, patched);
let status = 1;
try {
  const result = spawnSync(
    "wasm-pack",
    [
      "build",
      join(repoRoot, "engine"),
      "--target",
      "web",
      "--out-dir",
      join(repoRoot, "client", "src", "game", "engine", "pkg"),
      "--",
      "--features",
      "wasm",
    ],
    { stdio: "inherit", cwd: repoRoot },
  );
  status = result.status ?? 1;
} finally {
  writeFileSync(cargoToml, original);
}
process.exit(status);
