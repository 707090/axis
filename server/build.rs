//! Generate `OUT_DIR/scenario_catalog.rs` from `AXIS_SCENARIO_DERIVATION` when set.
//!
//! Ordinary Cargo build scripting: `cargo build` / `cargo run` runs this first, then compiles
//! the crate (including `axis-scenario`). Unset env → stub catalog so `axis-server` still builds.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use axis_engine::domain::api::compose::compose_derivation;
use axis_engine::domain::api::openapi_gen::{CatalogStrings, GameConfigDerivation, NamedEntry};

#[allow(dead_code)] // `resolve_config_dir` is for the server crate; build only needs `load_library`.
#[path = "src/config_library.rs"]
mod config_library;
use config_library::load_library;

fn main() {
    println!("cargo:rerun-if-env-changed=AXIS_SCENARIO_DERIVATION");
    println!("cargo:rerun-if-env-changed=AXIS_CONFIG_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(axis_scenario_catalog)");
    println!("cargo:rustc-check-cfg=cfg(axis_scenario_stub)");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let catalog_path = out_dir.join("scenario_catalog.rs");

    let Some(derivation_env) = env::var_os("AXIS_SCENARIO_DERIVATION") else {
        write_stub(&catalog_path);
        println!("cargo:rustc-cfg=axis_scenario_stub");
        return;
    };
    let derivation_env = derivation_env.to_string_lossy();
    if derivation_env.is_empty() {
        write_stub(&catalog_path);
        println!("cargo:rustc-cfg=axis_scenario_stub");
        return;
    }

    let derivation_path = resolve_path(derivation_env.as_ref()).unwrap_or_else(|err| {
        panic!("AXIS_SCENARIO_DERIVATION={derivation_env}: {err}");
    });
    println!("cargo:rerun-if-changed={}", derivation_path.display());

    let config_dir = match env::var_os("AXIS_CONFIG_DIR") {
        Some(value) => {
            let value = value.to_string_lossy();
            resolve_path(value.as_ref()).unwrap_or_else(|err| panic!("AXIS_CONFIG_DIR={value}: {err}"))
        }
        None => workspace_root().join("config"),
    };
    if !config_dir.is_dir() {
        panic!("AXIS_CONFIG_DIR (or default workspace config/): not a directory: {}", config_dir.display());
    }
    println!("cargo:rerun-if-changed={}", config_dir.display());

    let derivation_text =
        fs::read_to_string(&derivation_path).unwrap_or_else(|err| panic!("failed to read AXIS_SCENARIO_DERIVATION {}: {err}", derivation_path.display()));
    let derivation: GameConfigDerivation =
        serde_json::from_str(&derivation_text).unwrap_or_else(|err| panic!("failed to parse GameConfigDerivation from {}: {err}", derivation_path.display()));

    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("load_library({}): {err}", config_dir.display()));
    let game_config = compose_derivation(&library, &derivation).unwrap_or_else(|err| panic!("compose_derivation: {err}"));

    let packs = game_config.strings.as_ref().unwrap_or_else(|| panic!("composed game config missing strings"));
    let en = packs.additional_properties.get("en").unwrap_or_else(|| panic!("composed game config missing strings locale `en`"));

    let body = generate_catalog(en, &derivation_text).unwrap_or_else(|err| panic!("scenario catalog codegen failed: {err}"));
    fs::write(&catalog_path, body).unwrap_or_else(|err| panic!("failed to write {}: {err}", catalog_path.display()));
    println!("cargo:rustc-cfg=axis_scenario_catalog");
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).parent().expect("server crate nested under workspace").to_path_buf()
}

/// Resolve a path that may be workspace-relative (`config`, `server/scenario/…`) or package-relative.
fn resolve_path(raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return if path.exists() {
            Ok(path)
        } else {
            Err(format!("path does not exist: {}", path.display()))
        };
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let candidates = [PathBuf::from(raw), workspace_root().join(raw), manifest_dir.join(raw)];
    for candidate in &candidates {
        if candidate.exists() {
            return Ok(candidate.canonicalize().unwrap_or_else(|_| candidate.clone()));
        }
    }
    Err(format!("path not found (tried cwd, workspace root, package root): {raw}"))
}

fn write_stub(path: &Path) {
    let stub = r#"// STUB scenario catalog — `AXIS_SCENARIO_DERIVATION` was unset during this build.
// Set `AXIS_SCENARIO_DERIVATION` to a GameConfigDerivation JSON path and rebuild to generate real consts.

pub const STUB: bool = true;
pub const DERIVATION_JSON: &str = "";

pub mod power {
    pub const COUNT: usize = 0;
}
pub mod territory {
    pub const COUNT: usize = 0;
}
pub mod unit {
    pub const COUNT: usize = 0;
}
pub mod structure {
    pub const COUNT: usize = 0;
}
pub mod alliance {
    pub const COUNT: usize = 0;
}
"#;
    fs::write(path, stub).unwrap_or_else(|err| panic!("failed to write stub {}: {err}", path.display()));
}

fn generate_catalog(en: &CatalogStrings, derivation_json: &str) -> Result<String, String> {
    let mut out = String::new();
    out.push_str("// Generated scenario catalog consts from AXIS_SCENARIO_DERIVATION (locale `en`).\n");
    out.push_str("// Do not edit by hand — regenerate via `cargo build` with the env set.\n\n");
    out.push_str("pub const STUB: bool = false;\n\n");
    out.push_str("// Exact GameConfigDerivation JSON used for this catalog build.\n");
    out.push_str(&format!("pub const DERIVATION_JSON: &str = {};\n\n", rust_string_literal(derivation_json)));

    emit_module(&mut out, "power", &en.catalogs.powers.additional_properties)?;
    emit_module(&mut out, "territory", &en.catalogs.territories.additional_properties)?;
    emit_module(&mut out, "unit", &en.catalogs.units.additional_properties)?;
    emit_module(&mut out, "structure", &en.catalogs.structures.additional_properties)?;
    emit_module(&mut out, "alliance", &en.catalogs.alliances.additional_properties)?;
    Ok(out)
}

fn emit_module(out: &mut String, module: &str, entries: &BTreeMap<String, NamedEntry>) -> Result<(), String> {
    let mut parsed: Vec<(u16, &str)> = Vec::with_capacity(entries.len());
    for (id_str, entry) in entries {
        let id: u16 = id_str.parse().map_err(|_| format!("{module}: catalog string id `{id_str}` is not a u16"))?;
        parsed.push((id, entry.name.as_str()));
    }
    parsed.sort_by_key(|(id, _)| *id);

    let idents = assign_identifiers(module, &parsed)?;

    out.push_str(&format!("pub mod {module} {{\n"));
    out.push_str(&format!("    pub const COUNT: usize = {};\n", parsed.len()));
    for ((id, name), ident) in parsed.iter().zip(idents.iter()) {
        out.push_str(&format!("    /// `{name}`\n"));
        out.push_str(&format!("    pub const {ident}: u16 = {id};\n"));
    }
    out.push_str("}\n\n");
    Ok(())
}

/// Map display names → unique Rust idents: uppercase, non-alnum → `_`, collapse `_`.
/// Collisions get `_2`, `_3`, …; fail if a name cannot form a unique unambiguous ident.
fn assign_identifiers(module: &str, entries: &[(u16, &str)]) -> Result<Vec<String>, String> {
    let bases: Vec<String> = entries
        .iter()
        .map(|(id, name)| {
            let base = sanitize_ident(name);
            if base.is_empty() {
                return Err(format!("{module} id {id}: display name `{name}` sanitizes to an empty identifier"));
            }
            if base.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Err(format!(
                    "{module} id {id}: display name `{name}` sanitizes to `{base}` which is not a valid Rust identifier"
                ));
            }
            Ok(base)
        })
        .collect::<Result<_, _>>()?;

    // Natural bases that appear more than once need explicit disambiguation.
    let mut base_counts: HashMap<&str, usize> = HashMap::new();
    for base in &bases {
        *base_counts.entry(base.as_str()).or_insert(0) += 1;
    }

    let mut used: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(entries.len());

    for (i, ((id, name), base)) in entries.iter().zip(bases.iter()).enumerate() {
        let candidate = if base_counts.get(base.as_str()).copied().unwrap_or(0) == 1 {
            base.clone()
        } else {
            // First occurrence keeps the bare name; later ones get _2, _3, …
            let occurrence = entries[..i].iter().zip(bases[..i].iter()).filter(|((_, _), b)| b.as_str() == base.as_str()).count() + 1;
            if occurrence == 1 { base.clone() } else { format!("{base}_{occurrence}") }
        };

        let final_ident = if used.contains(&candidate) {
            // Candidate taken by another natural name (e.g. "Foo 2" → FOO_2 while "Foo" collision also wants FOO_2).
            let mut n = 2u32;
            loop {
                let alt = format!("{base}_{n}");
                if !used.contains(&alt) {
                    break alt;
                }
                n = n.checked_add(1).ok_or_else(|| {
                    format!("{module} id {id}: cannot disambiguate display name `{name}` (base `{base}`) — still ambiguous after suffix search")
                })?;
                if n > 10_000 {
                    return Err(format!(
                        "{module} id {id}: cannot disambiguate display name `{name}` (base `{base}`) — still ambiguous after suffix search"
                    ));
                }
            }
        } else {
            candidate
        };

        if !used.insert(final_ident.clone()) {
            return Err(format!(
                "{module} id {id}: identifier `{final_ident}` for display name `{name}` is still ambiguous after collision handling"
            ));
        }
        out.push(final_ident);
    }

    Ok(out)
}

fn sanitize_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_underscore = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.starts_with('_') {
        out.remove(0);
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn rust_string_literal(s: &str) -> String {
    // Debug formatting yields a valid Rust string literal with escapes.
    format!("{s:?}")
}
