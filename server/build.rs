//! Discover `server/scenario/*/`, call each `get_derivation` in-process (via `registry.rs`),
//! and emit per-scenario catalogs + `scenario_modules.rs` for `axis-scenario`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use axis_engine::domain::api::compose::compose_derivation;
use axis_engine::domain::api::openapi_gen::CatalogStrings;

#[path = "scenario/registry.rs"]
mod registry;

fn main() {
    println!("cargo:rerun-if-env-changed=AXIS_CONFIG_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=scenario");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let scenario_root = manifest_dir.join("scenario");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let discovered = discover_scenarios(&scenario_root);
    sync_registry(&scenario_root, &discovered);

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

    for &(name, get_derivation) in registry::SCENARIOS {
        let scenario_dir = scenario_root.join(name);
        println!("cargo:rerun-if-changed={}", scenario_dir.join("derivation.rs").display());
        println!("cargo:rerun-if-changed={}", scenario_dir.join("build.rs").display());

        let (derivation, library) = get_derivation();
        let game_config = compose_derivation(&library, &derivation).unwrap_or_else(|err| panic!("scenario `{name}`: compose_derivation: {err}"));
        let packs = game_config.strings.as_ref().unwrap_or_else(|| panic!("scenario `{name}`: composed game config missing strings"));
        let en = packs.additional_properties.get("en").unwrap_or_else(|| panic!("scenario `{name}`: composed game config missing strings locale `en`"));

        let body = generate_catalog(name, en).unwrap_or_else(|err| panic!("scenario `{name}` catalog codegen failed: {err}"));
        let catalog_path = out_dir.join(format!("scenario_{name}_catalog.rs"));
        fs::write(&catalog_path, body).unwrap_or_else(|err| panic!("failed to write {}: {err}", catalog_path.display()));
    }

    write_scenario_modules(&out_dir, &scenario_root, &discovered);
}

struct ScenarioName(String);

impl ScenarioName {
    fn as_str(&self) -> &str {
        &self.0
    }
}

fn discover_scenarios(scenario_root: &Path) -> Vec<ScenarioName> {
    if !scenario_root.is_dir() {
        return Vec::new();
    }
    let mut names = Vec::new();
    let entries = fs::read_dir(scenario_root).unwrap_or_else(|err| panic!("failed to read {}: {err}", scenario_root.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|err| panic!("failed to read scenario dir entry: {err}"));
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let derivation = path.join("derivation.rs");
        let build = path.join("build.rs");
        if !derivation.is_file() || !build.is_file() {
            continue;
        }
        validate_scenario_ident(&name);
        names.push(ScenarioName(name));
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    names
}

fn validate_scenario_ident(name: &str) {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        panic!("scenario folder name must not be empty");
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        panic!("scenario folder `{name}` must start with an ASCII letter or `_` (Rust module name)");
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        panic!("scenario folder `{name}` must be a valid Rust module identifier");
    }
}

fn sync_registry(scenario_root: &Path, discovered: &[ScenarioName]) {
    let registry_path = scenario_root.join("registry.rs");
    println!("cargo:rerun-if-changed={}", registry_path.display());

    let registry_names: Vec<&str> = registry::SCENARIOS.iter().map(|(n, _)| *n).collect();
    let discovered_names: Vec<&str> = discovered.iter().map(|s| s.as_str()).collect();
    if registry_names == discovered_names {
        return;
    }

    let desired = render_registry(discovered);
    fs::write(&registry_path, &desired).unwrap_or_else(|err| panic!("failed to write {}: {err}", registry_path.display()));
    panic!(
        "updated {}; run cargo build again so the build script recompiles with the new scenario registry",
        registry_path.display()
    );
}

fn render_registry(discovered: &[ScenarioName]) -> String {
    let mut out = String::new();
    out.push_str("//! Auto-maintained by `server/build.rs` — lists `derivation.rs` modules for in-process catalog codegen.\n");
    out.push_str("//! Do not hand-edit; add a scenario folder and rebuild (may take two cargo invocations).\n\n");
    out.push_str("use axis_engine::domain::api::compose::ComponentLibrary;\n");
    out.push_str("use axis_engine::domain::api::openapi_gen::GameConfigDerivation;\n\n");
    out.push_str("pub type GetDerivationFn = fn() -> (GameConfigDerivation, ComponentLibrary);\n\n");
    for scenario in discovered {
        let name = scenario.as_str();
        out.push_str(&format!("#[path = \"{name}/derivation.rs\"]\n"));
        out.push_str(&format!("pub mod {name};\n"));
    }
    out.push('\n');
    out.push_str("pub const SCENARIOS: &[(&str, GetDerivationFn)] = &[\n");
    for scenario in discovered {
        let name = scenario.as_str();
        out.push_str(&format!("    (\"{name}\", {name}::get_derivation),\n"));
    }
    out.push_str("];\n");
    out
}

fn write_scenario_modules(out_dir: &Path, scenario_root: &Path, discovered: &[ScenarioName]) {
    let mut out = String::new();
    out.push_str("// Generated by server/build.rs — discovered scenario modules.\n");
    out.push_str("// Do not edit by hand.\n\n");
    out.push_str("pub type GetDerivationFn = fn() -> (axis_engine::domain::api::openapi_gen::GameConfigDerivation, axis_engine::domain::api::compose::ComponentLibrary);\n");
    out.push_str("pub type BuildFn = fn(&mut crate::scenario::ctx::ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>>;\n\n");
    out.push_str("pub struct ScenarioEntry {\n");
    out.push_str("    pub name: &'static str,\n");
    out.push_str("    pub get_derivation: GetDerivationFn,\n");
    out.push_str("    pub build: BuildFn,\n");
    out.push_str("}\n\n");

    for scenario in discovered {
        let name = scenario.as_str();
        let dir = scenario_root.join(name);
        let derivation_path = dir.join("derivation.rs");
        let build_path = dir.join("build.rs");
        let derivation_disp = derivation_path.to_str().unwrap_or_else(|| panic!("non-utf8 path: {}", derivation_path.display()));
        let build_disp = build_path.to_str().unwrap_or_else(|| panic!("non-utf8 path: {}", build_path.display()));

        out.push_str(&format!("pub mod {name} {{\n"));
        out.push_str("    #![allow(dead_code)]\n");
        out.push_str(&format!("    include!(concat!(env!(\"OUT_DIR\"), \"/scenario_{name}_catalog.rs\"));\n"));
        out.push_str(&format!("    #[path = {derivation_disp:?}]\n"));
        out.push_str("    pub mod derivation;\n");
        out.push_str(&format!("    #[path = {build_disp:?}]\n"));
        out.push_str("    mod build_script;\n");
        out.push_str("    pub use derivation::get_derivation;\n");
        out.push_str("    pub use build_script::build;\n");
        out.push_str("}\n\n");
    }

    out.push_str("pub static SCENARIOS: &[ScenarioEntry] = &[\n");
    for scenario in discovered {
        let name = scenario.as_str();
        out.push_str("    ScenarioEntry {\n");
        out.push_str(&format!("        name: \"{name}\",\n"));
        out.push_str(&format!("        get_derivation: {name}::get_derivation,\n"));
        out.push_str(&format!("        build: {name}::build,\n"));
        out.push_str("    },\n");
    }
    out.push_str("];\n");

    let path = out_dir.join("scenario_modules.rs");
    fs::write(&path, out).unwrap_or_else(|err| panic!("failed to write {}: {err}", path.display()));
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).parent().expect("server crate nested under workspace").to_path_buf()
}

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

fn generate_catalog(scenario_name: &str, en: &CatalogStrings) -> Result<String, String> {
    let mut out = String::new();
    out.push_str(&format!("// Generated scenario catalog consts for `{scenario_name}` (locale `en`).\n"));
    out.push_str("// Do not edit by hand — regenerate via `cargo build`.\n\n");

    emit_module(&mut out, "power", &en.catalogs.powers.additional_properties)?;
    emit_module(&mut out, "territory", &en.catalogs.territories.additional_properties)?;
    emit_module(&mut out, "unit", &en.catalogs.units.additional_properties)?;
    emit_module(&mut out, "structure", &en.catalogs.structures.additional_properties)?;
    emit_module(&mut out, "alliance", &en.catalogs.alliances.additional_properties)?;
    Ok(out)
}

fn emit_module(out: &mut String, module: &str, entries: &BTreeMap<String, axis_engine::domain::api::openapi_gen::NamedEntry>) -> Result<(), String> {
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
            let occurrence = entries[..i].iter().zip(bases[..i].iter()).filter(|((_, _), b)| b.as_str() == base.as_str()).count() + 1;
            if occurrence == 1 { base.clone() } else { format!("{base}_{occurrence}") }
        };

        let final_ident = if used.contains(&candidate) {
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
