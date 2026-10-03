//! Shared entity CRUD clap verbs and JSON body helpers.

use std::io::{self, Read};
use std::path::PathBuf;

use clap::{Args, Subcommand};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug, Args)]
pub struct EntityCmd {
    #[command(subcommand)]
    pub action: EntityAction,
}

#[derive(Debug, Subcommand)]
pub enum EntityAction {
    /// Print one entity id per line.
    List,
    /// Print the entity JSON document (or `{ raw, error }` if typed parse fails).
    Get { id: Uuid },
    /// Create a new entity (generates id; body from --file).
    Create {
        /// JSON body path, or `-` for stdin (default).
        #[arg(long, default_value = "-")]
        file: String,
    },
    /// Replace an existing entity by id (body from --file).
    Put {
        id: Uuid,
        /// JSON body path, or `-` for stdin (default).
        #[arg(long, default_value = "-")]
        file: String,
    },
    /// Delete an entity by id.
    Delete { id: Uuid },
}

pub fn read_body(file: &str) -> Result<String, String> {
    if file == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf).map_err(|err| format!("read stdin: {err}"))?;
        Ok(buf)
    } else {
        std::fs::read_to_string(PathBuf::from(file)).map_err(|err| format!("read {file}: {err}"))
    }
}

pub fn read_json_value(file: &str) -> Result<Value, String> {
    let text = read_body(file)?;
    serde_json::from_str(&text).map_err(|err| format!("parse JSON body: {err}"))
}

fn object_mut(value: &mut Value) -> Result<&mut serde_json::Map<String, Value>, String> {
    value.as_object_mut().ok_or_else(|| "JSON body must be an object".to_string())
}

/// Assign a new uuid to `id` (string form in JSON) for create.
pub fn assign_create_id(value: &mut Value) -> Result<Uuid, String> {
    let id = Uuid::new_v4();
    object_mut(value)?.insert("id".to_string(), json!(id.to_string()));
    Ok(id)
}

/// For put: fill missing/empty/null `id`, or error if JSON id differs from `path_id`.
pub fn reconcile_id_value(value: &mut Value, path_id: Uuid) -> Result<(), String> {
    let obj = object_mut(value)?;
    let path = path_id.to_string();
    match obj.get("id") {
        None | Some(Value::Null) => {
            obj.insert("id".to_string(), json!(path));
            Ok(())
        }
        Some(Value::String(s)) if s.is_empty() => {
            obj.insert("id".to_string(), json!(path));
            Ok(())
        }
        Some(Value::String(s)) => {
            if s != &path {
                return Err(format!("JSON id `{s}` does not match path id `{path}`"));
            }
            Ok(())
        }
        Some(other) => Err(format!("JSON id must be a string uuid, got {other}")),
    }
}

pub fn from_value<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|err| format!("parse JSON body: {err}"))
}

pub fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    println!("{}", serde_json::to_string_pretty(value).map_err(|err| format!("serialize JSON: {err}"))?);
    Ok(())
}

/// Print a typed entity document, or `{ "raw": …, "error": "…" }` when typed parse fails.
///
/// `raw` is the blob as a JSON value when possible; otherwise a UTF-8 (lossy) string.
pub fn print_parsed_or_raw<T: DeserializeOwned + Serialize>(bytes: &[u8]) -> Result<(), String> {
    match serde_json::from_slice::<T>(bytes) {
        Ok(value) => print_json(&value),
        Err(err) => {
            let raw = match serde_json::from_slice::<Value>(bytes) {
                Ok(value) => value,
                Err(_) => Value::String(String::from_utf8_lossy(bytes).into_owned()),
            };
            #[derive(Serialize)]
            struct ParseFailDump {
                raw: Value,
                error: String,
            }
            print_json(&ParseFailDump { raw, error: err.to_string() })
        }
    }
}
