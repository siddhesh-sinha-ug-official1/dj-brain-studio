//! Safe, idempotent MCP server configuration installer for AI coding/desktop assistants.
//! Supports Antigravity, Claude Desktop/Cowork, Claude Code, OpenAI Codex CLI, and Cursor.
//! Preserves sibling server entries, writes `.bak` backups once, and uses atomic writes.

use crate::paths::atomic_write_bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const SUPPORTED_MCP_CLIENTS: [&str; 5] = [
    "antigravity",
    "claude-desktop",
    "claude-code",
    "codex",
    "cursor",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpInstallReport {
    pub client: String,
    pub config_path: String,
    pub dry_run: bool,
    pub changed: bool,
    pub backup_created: bool,
    pub snippet: String,
}

fn user_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(p) = std::env::var("USERPROFILE")
            && !p.is_empty()
        {
            return Some(PathBuf::from(p));
        }
    }
    if let Ok(p) = std::env::var("HOME")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p));
    }
    None
}

/// Resolve the default MCP config file path for a supported client.
/// Never targets Antigravity's sensitive `config.json`; strictly targets `mcp_config.json`.
pub fn client_config_path(client: &str) -> Result<PathBuf, String> {
    let home = user_home_dir().ok_or_else(|| "Could not determine user home directory".to_string())?;
    match client {
        "antigravity" => Ok(home.join(".gemini").join("config").join("mcp_config.json")),
        "claude-desktop" => {
            #[cfg(target_os = "windows")]
            {
                let appdata = std::env::var("APPDATA")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join("AppData").join("Roaming"));
                Ok(appdata.join("Claude").join("claude_desktop_config.json"))
            }
            #[cfg(target_os = "macos")]
            {
                Ok(home
                    .join("Library")
                    .join("Application Support")
                    .join("Claude")
                    .join("claude_desktop_config.json"))
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                let xdg = std::env::var("XDG_CONFIG_HOME")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join(".config"));
                Ok(xdg.join("Claude").join("claude_desktop_config.json"))
            }
        }
        "claude-code" => Ok(home.join(".claude.json")),
        "cursor" => Ok(home.join(".cursor").join("mcp.json")),
        "codex" => Ok(home.join(".codex").join("config.toml")),
        other => Err(format!(
            "Unsupported MCP client '{other}' (expected one of: antigravity, claude-desktop, claude-code, codex, cursor, all)"
        )),
    }
}

fn mcp_args(db_path: Option<&Path>) -> Vec<String> {
    let mut args = vec!["mcp".to_string()];
    if let Some(db) = db_path
        && !db.as_os_str().is_empty()
    {
        args.push("--db".to_string());
        args.push(db.to_string_lossy().into_owned());
    }
    args
}

fn toml_escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str(r#"\""#),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            c => out.push(c),
        }
    }
    out
}

/// Produce an exact copyable snippet (JSON, TOML, or CLI command) for the specified client.
pub fn client_snippet(client: &str, cli_exe: &Path, db_path: Option<&Path>) -> String {
    let exe_str = cli_exe.to_string_lossy();
    let args = mcp_args(db_path);
    match client {
        "codex" => {
            let args_toml = args
                .iter()
                .map(|a| format!("\"{}\"", toml_escape_string(a)))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "[mcp_servers.dj-brain]\ncommand = \"{}\"\nargs = [{args_toml}]",
                toml_escape_string(&exe_str)
            )
        }
        _ => serde_json::to_string_pretty(&json!({
            "mcpServers": {
                "dj-brain": {
                    "command": exe_str,
                    "args": args,
                }
            }
        }))
        .unwrap_or_else(|_| "{}".to_string()),
    }
}

fn merge_json_mcp_config(existing_text: &str, cli_exe: &Path, db_path: Option<&Path>) -> Result<String, String> {
    let trimmed = existing_text.trim_start_matches('\u{feff}').trim();
    let mut root: Value = if trimmed.is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str(trimmed)
            .map_err(|e| format!("Existing config is not valid JSON (refusing to overwrite): {e}"))?
    };
    let Some(obj) = root.as_object_mut() else {
        return Err("Existing JSON config root is not an object (refusing to overwrite)".to_string());
    };
    let servers = obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(servers_obj) = servers.as_object_mut() else {
        return Err("Existing 'mcpServers' field is not a JSON object (refusing to overwrite)".to_string());
    };
    servers_obj.insert(
        "dj-brain".to_string(),
        json!({
            "command": cli_exe.to_string_lossy(),
            "args": mcp_args(db_path),
        }),
    );
    let mut rendered = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    rendered.push('\n');
    Ok(rendered)
}

fn merge_codex_toml_config(
    existing_text: &str,
    cli_exe: &Path,
    db_path: Option<&Path>,
) -> Result<String, String> {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let trimmed = existing_text.trim_start_matches('\u{feff}');
    let mut doc: DocumentMut = if trimmed.trim().is_empty() {
        DocumentMut::new()
    } else {
        trimmed
            .parse::<DocumentMut>()
            .map_err(|e| format!("Existing config is not valid TOML (refusing to overwrite): {e}"))?
    };

    if !doc.contains_key("mcp_servers") {
        let mut servers = Table::new();
        servers.set_implicit(true);
        doc["mcp_servers"] = Item::Table(servers);
    } else if doc["mcp_servers"].is_inline_table()
        && let Some(inline) = doc["mcp_servers"].as_inline_table().cloned()
    {
        doc["mcp_servers"] = Item::Table(inline.into_table());
    } else if !doc["mcp_servers"].is_table() {
        return Err("Existing 'mcp_servers' key is not a TOML table (refusing to overwrite)".to_string());
    }

    let mut args_arr = Array::new();
    for a in mcp_args(db_path) {
        args_arr.push(a);
    }
    let mut entry = Table::new();
    entry["command"] = value(cli_exe.to_string_lossy().into_owned());
    entry["args"] = value(args_arr);
    doc["mcp_servers"]["dj-brain"] = Item::Table(entry);

    let mut out = doc.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// Merge `dj-brain` MCP config into one or all supported clients safely.
pub fn install_mcp_client(
    client: &str,
    cli_exe: &Path,
    db_path: Option<&Path>,
    dry_run: bool,
    override_config_path: Option<&Path>,
) -> Result<Vec<McpInstallReport>, String> {
    let targets: Vec<&str> = if client == "all" {
        if override_config_path.is_some() {
            return Err("Cannot use override_config_path with client='all'".to_string());
        }
        SUPPORTED_MCP_CLIENTS.to_vec()
    } else {
        if !SUPPORTED_MCP_CLIENTS.contains(&client) {
            return Err(format!(
                "Unsupported MCP client '{client}' (expected one of: antigravity, claude-desktop, claude-code, codex, cursor, all)"
            ));
        }
        vec![client]
    };

    let mut reports = Vec::with_capacity(targets.len());
    for target_client in targets {
        let mut cfg_path = match override_config_path {
            Some(p) => p.to_path_buf(),
            None => client_config_path(target_client)?,
        };
        if fs::symlink_metadata(&cfg_path).is_ok_and(|m| m.file_type().is_symlink()) {
            cfg_path = fs::canonicalize(&cfg_path)
                .map_err(|e| format!("Failed resolving symlink {}: {e}", cfg_path.display()))?;
        }
        let existing = if cfg_path.is_file() {
            fs::read_to_string(&cfg_path)
                .map_err(|e| format!("Failed reading {}: {e}", cfg_path.display()))?
        } else {
            String::new()
        };
        let merged = if target_client == "codex" {
            merge_codex_toml_config(&existing, cli_exe, db_path)?
        } else {
            merge_json_mcp_config(&existing, cli_exe, db_path)?
        };
        let changed = merged != existing;
        let mut backup_created = false;

        if !dry_run && changed {
            if cfg_path.is_file() {
                let bak_name = format!(
                    "{}.bak",
                    cfg_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("config")
                );
                let bak_path = cfg_path.with_file_name(bak_name);
                if !bak_path.exists() {
                    fs::copy(&cfg_path, &bak_path).map_err(|e| {
                        format!("Failed creating backup {}: {e}", bak_path.display())
                    })?;
                    backup_created = true;
                }
            }
            atomic_write_bytes(&cfg_path, merged.as_bytes())
                .map_err(|e| format!("Failed writing {}: {e}", cfg_path.display()))?;
        }

        reports.push(McpInstallReport {
            client: target_client.to_string(),
            config_path: cfg_path.to_string_lossy().into_owned(),
            dry_run,
            changed,
            backup_created,
            snippet: client_snippet(target_client, cli_exe, db_path),
        });
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_merge_preserves_siblings_and_dry_run_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("djbrain-mcp-json-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("mcp_config.json");
        let dry_cfg = dir.join("dry.json");
        fs::write(
            &cfg,
            r#"{"mcpServers":{"other":{"command":"echo","args":["hi"]}},"theme":"dark"}"#,
        )
        .unwrap();

        let exe = Path::new(r"C:\Apps\dj-brain.exe");
        let dry_rep = install_mcp_client("antigravity", exe, None, true, Some(&dry_cfg)).unwrap();
        assert!(dry_rep[0].dry_run && dry_rep[0].changed);
        assert!(!dry_cfg.exists());

        let rep = install_mcp_client("antigravity", exe, None, false, Some(&cfg)).unwrap();
        assert!(rep[0].changed && rep[0].backup_created);
        assert!(dir.join("mcp_config.json.bak").is_file());
        let parsed: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(parsed["theme"], "dark");
        assert_eq!(parsed["mcpServers"]["other"]["command"], "echo");
        assert_eq!(parsed["mcpServers"]["dj-brain"]["args"][0], "mcp");

        // Second run is idempotent
        let rep2 = install_mcp_client("antigravity", exe, None, false, Some(&cfg)).unwrap();
        assert!(!rep2[0].changed);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_toml_merge_is_idempotent_and_preserves_other_tables() {
        let dir = std::env::temp_dir().join(format!("djbrain-mcp-toml-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.toml");
        fs::write(
            &cfg,
            "model = \"gpt-5\"\n\n[mcp_servers.dj-brain] # old comment\ncommand = \"old.exe\"\nargs = [\"mcp\"]\n\n[mcp_servers.other] # keep me\ncommand = \"npx\"\nargs = [\"foo\"]\n",
        )
        .unwrap();

        let exe = Path::new(r"C:\Apps\dj-brain.exe");
        let rep = install_mcp_client("codex", exe, None, false, Some(&cfg)).unwrap();
        assert!(rep[0].changed && rep[0].backup_created);
        let text = fs::read_to_string(&cfg).unwrap();
        assert!(text.contains("model = \"gpt-5\""));
        assert!(text.contains("[mcp_servers.other] # keep me"));
        assert!(text.contains("command = \"npx\""));
        assert!(!text.contains("old.exe"));
        assert_eq!(text.matches("[mcp_servers.dj-brain]").count(), 1);
        assert!(
            text.contains(r#"C:\\Apps\\dj-brain.exe"#) || text.contains(r#"'C:\Apps\dj-brain.exe'"#)
        );

        let parsed: toml_edit::DocumentMut = text.parse().unwrap();
        assert_eq!(parsed["mcp_servers"]["other"]["command"].as_str(), Some("npx"));
        assert_eq!(
            parsed["mcp_servers"]["dj-brain"]["command"].as_str(),
            Some(r"C:\Apps\dj-brain.exe")
        );

        let rep2 = install_mcp_client("codex", exe, None, false, Some(&cfg)).unwrap();
        assert!(!rep2[0].changed);

        // Corrupt TOML must be refused without overwriting.
        let bad = dir.join("bad.toml");
        fs::write(&bad, "[broken\nfoo = ").unwrap();
        assert!(install_mcp_client("codex", exe, None, false, Some(&bad)).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
