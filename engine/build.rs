//! Generate OpenAPI Rust types and Axum server scaffolding into OUT_DIR.
//!
//! Multi-file sources under `../openapi/` are bundled with Redocly CLI first;
//! `openapi-to-rust` only sees the flattened document.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use openapi_to_rust::cli::load_spec;
use openapi_to_rust::config::ConfigFile;
use openapi_to_rust::spec_source::parse_spec;
use openapi_to_rust::type_mapping::TypeMapper;
use openapi_to_rust::{CodeGenerator, SchemaAnalyzer};

#[path = "build/openapi_catalog_traits_patch.rs"]
mod openapi_catalog_traits_patch;
#[path = "build/openapi_empty_catalog_structs_patch.rs"]
mod openapi_empty_catalog_structs_patch;
#[path = "build/openapi_game_config_layer_patch.rs"]
mod openapi_game_config_layer_patch;
#[path = "build/openapi_optional_rules_bool_patch.rs"]
mod openapi_optional_rules_bool_patch;
#[path = "build/openapi_profile_choice_null_patch.rs"]
mod openapi_profile_choice_null_patch;
#[path = "build/openapi_uint16_patch.rs"]
mod openapi_uint16_patch;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let openapi_dir = manifest_dir.parent().expect("engine crate is nested under repo root").join("openapi");
    let config_path = openapi_dir.join("openapi-to-rust.toml");
    let root_spec_path = openapi_dir.join("openapi.yaml");
    let enable_http = env::var_os("CARGO_FEATURE_HTTP").is_some();

    // Directory paths are scanned recursively (see Cargo book: rerun-if-changed).
    // Do not watch `openapi/` itself — that includes `node_modules/`.
    println!("cargo:rerun-if-changed={}", config_path.display());
    println!("cargo:rerun-if-changed={}", root_spec_path.display());
    println!("cargo:rerun-if-changed={}", openapi_dir.join("schemas").display());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/openapi_catalog_traits_patch.rs");
    println!("cargo:rerun-if-changed=build/openapi_empty_catalog_structs_patch.rs");
    println!("cargo:rerun-if-changed=build/openapi_game_config_layer_patch.rs");
    println!("cargo:rerun-if-changed=build/openapi_optional_rules_bool_patch.rs");
    println!("cargo:rerun-if-changed=build/openapi_profile_choice_null_patch.rs");
    println!("cargo:rerun-if-changed=build/openapi_uint16_patch.rs");

    let bundled_path = bundle_openapi(&openapi_dir, &root_spec_path, &out_dir);

    let mut config = ConfigFile::load(&config_path).unwrap_or_else(|err| panic!("failed to load {}: {err}", config_path.display())).into_generator_config();

    let gen_dir = out_dir.join("openapi_gen");
    config.output_dir = gen_dir.clone();
    config.spec_path = bundled_path.clone();
    config.enable_async_client = false;
    config.enable_sse_client = false;
    if !enable_http {
        // Types-only build (default / WASM): do not emit Axum server scaffolding.
        config.server = None;
    }

    let source = load_spec(&bundled_path.to_string_lossy()).unwrap_or_else(|err| panic!("failed to read {}: {err}", bundled_path.display()));
    let spec_value = parse_spec(&source, &bundled_path.to_string_lossy()).unwrap_or_else(|err| panic!("failed to parse OpenAPI spec: {err}"));

    // SchemaAnalyzer defaults to TypeMapper::default() (uuid → uuid::Uuid). Pass the
    // configured mapper so [generator.types] (e.g. uuid = "string") actually applies.
    let type_mapper = TypeMapper::new(config.types.clone());
    let mut analyzer = SchemaAnalyzer::with_type_mapper(spec_value, type_mapper).unwrap_or_else(|err| panic!("OpenAPI analyzer init failed: {err}"));
    let mut analysis = analyzer.analyze().unwrap_or_else(|err| panic!("OpenAPI analysis failed: {err}"));

    let generator = CodeGenerator::new(config).with_source_provenance(root_spec_path.display().to_string());
    let result = generator.generate_all(&mut analysis).unwrap_or_else(|err| panic!("OpenAPI code generation failed: {err}"));
    generator.write_files(&result).unwrap_or_else(|err| panic!("failed to write generated OpenAPI code: {err}"));

    let types_rs = gen_dir.join("types.rs");
    // REMOVE when openapi-to-rust maps format: uint16 → u16 natively.
    let _ = openapi_uint16_patch::patch_uint16_fallbacks(&types_rs);
    openapi_empty_catalog_structs_patch::patch_empty_catalog_structs(&types_rs);
    openapi_catalog_traits_patch::patch_catalog_traits(&types_rs);
    openapi_game_config_layer_patch::patch_game_config_layer_deny_unknown(&types_rs);
    openapi_optional_rules_bool_patch::patch_optional_rules_bool(&types_rs);
    openapi_profile_choice_null_patch::patch_profile_choice_null(&types_rs);

    write_include_shim(&out_dir, &gen_dir, enable_http);
    emit_required_deps_hint(&gen_dir);
}

fn emit_required_deps_hint(gen_dir: &Path) {
    let deps = gen_dir.join("REQUIRED_DEPS.toml");
    if deps.is_file() {
        // Cargo has no cargo::info= yet; clear the warning: prefix and reprint as info.
        println!(
            "cargo:warning=\x1b[2K\r   \x1b[1m\x1b[32minfo:\x1b[0m OpenAPI REQUIRED_DEPS.toml written to {}",
            deps.display()
        );
    }
}

/// Bundle multi-file OpenAPI sources into a single YAML file under OUT_DIR.
fn bundle_openapi(openapi_dir: &Path, root_spec: &Path, out_dir: &Path) -> PathBuf {
    let bundled = out_dir.join("openapi.bundled.yaml");
    let redocly = openapi_dir.join("node_modules/.bin/redocly");
    if !redocly.is_file() {
        panic!(
            "Redocly CLI not found at {}. Run `npm install` in {} first.",
            redocly.display(),
            openapi_dir.display()
        );
    }

    let status = Command::new(&redocly)
        .current_dir(openapi_dir)
        .args([
            "bundle",
            root_spec.file_name().and_then(|s| s.to_str()).expect("openapi root filename"),
            "--output",
            &bundled.to_string_lossy(),
        ])
        .status()
        .unwrap_or_else(|err| panic!("failed to start Redocly CLI ({}): {err}", redocly.display()));

    if !status.success() {
        panic!("Redocly bundle failed with status {status} (cwd {})", openapi_dir.display());
    }
    if !bundled.is_file() {
        panic!("Redocly bundle did not write {}", bundled.display());
    }
    bundled
}

/// `include!` of a multi-file `mod.rs` does not resolve sibling modules from
/// `OUT_DIR`, so emit a shim that mounts each top-level module via absolute
/// `#[path]` attributes.
fn write_include_shim(out_dir: &Path, gen_dir: &Path, enable_http: bool) {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(gen_dir).unwrap_or_else(|err| panic!("failed to read generated dir {}: {err}", gen_dir.display())) {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "mod.rs" || name == "REQUIRED_DEPS.toml" {
            continue;
        }
        if name == "server" && !enable_http {
            continue;
        }
        if path.is_dir() {
            let mod_rs = path.join("mod.rs");
            if mod_rs.is_file() {
                entries.push((name, mod_rs));
            }
        } else if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                entries.push((stem.to_string(), path));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut shim = String::from("// Auto-generated OpenAPI module shim (do not edit).\n\n");
    for (name, path) in &entries {
        let abs = path.canonicalize().unwrap_or_else(|err| panic!("canonicalize {}: {err}", path.display()));
        shim.push_str(&format!("#[path = \"{}\"]\npub mod {name};\n", abs.display()));
    }
    for (name, _) in &entries {
        if name != "sse" {
            shim.push_str(&format!("pub use {name}::*;\n"));
        }
    }

    let shim_path = out_dir.join("openapi_gen_shim.rs");
    fs::write(&shim_path, shim).unwrap_or_else(|err| panic!("failed to write {}: {err}", shim_path.display()));
}
