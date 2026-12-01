//! Safe installer for our Claude Code hooks in the user's `settings.json`.
//!
//! We only ever touch hook entries whose URL starts with [`HOOK_URL_PREFIX`]; everything else
//! in the file is kept as is (key order too). Every write backs the old file up first and
//! replaces the file atomically.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::{Map, Value, json};

/// Local port the plugin listens on for hook POSTs. Fixed because it is written into settings.json.
pub const PORT: u16 = 47392;
pub const HOOK_PATH: &str = "/claude/hook";
pub const HOOK_URL_PREFIX: &str = "http://127.0.0.1:47392/claude/";

/// Events we listen to. SessionStart is left out on purpose: it only supports command hooks,
/// and a session shows up on its first prompt anyway.
pub const EVENTS: &[&str] = &[
	"UserPromptSubmit",
	"PreToolUse",
	"PostToolUse",
	"PermissionRequest",
	"Notification",
	"Stop",
	"StopFailure",
	"SubagentStart",
	"SubagentStop",
	"SessionEnd",
];

/// Seconds Claude waits for us. PermissionRequest is held while the deck can answer
/// (permissions::WAIT), so it gets longer; everything else must never slow Claude down.
pub fn timeout_for(event: &str) -> u64 {
	if event == "PermissionRequest" { 40 } else { 2 }
}

pub fn hook_url() -> String {
	format!("http://127.0.0.1:{PORT}{HOOK_PATH}")
}

/// Quick wins: a second PreToolUse hook, only for Claude's multiple-choice questions, held while
/// the deck shows the question (questions.rs). Longer than questions::WAIT.
pub const ASK_TIMEOUT: u64 = 75;

pub fn ask_url() -> String {
	format!("http://127.0.0.1:{PORT}{}", crate::questions::PATH)
}

fn ask_group() -> Value {
	json!({ "matcher": crate::sessions::ASK_TOOL, "hooks": [{ "type": "http", "url": ask_url(), "timeout": ASK_TIMEOUT }] })
}

/// The timeout this version wants for one of our hook entries.
fn wanted_timeout(event: &str, hook: &Value) -> u64 {
	if hook.get("url").and_then(Value::as_str) == Some(ask_url().as_str()) {
		ASK_TIMEOUT
	} else {
		timeout_for(event)
	}
}

/// Our ask hook is in PreToolUse.
fn has_ask(settings: &Value) -> bool {
	let url = ask_url();
	settings
		.pointer("/hooks/PreToolUse")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|g| g.get("hooks").and_then(Value::as_array))
		.flatten()
		.any(|h| h.get("url").and_then(Value::as_str) == Some(url.as_str()))
}

/// `%USERPROFILE%\.claude\settings.json`, or `$CLAUDE_CONFIG_DIR/settings.json` if set.
pub fn settings_path() -> Option<PathBuf> {
	if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
		return Some(PathBuf::from(dir).join("settings.json"));
	}
	let home = std::env::var_os("USERPROFILE")
		.filter(|d| !d.is_empty())
		.or_else(|| std::env::var_os("HOME").filter(|d| !d.is_empty()))?;
	Some(PathBuf::from(home).join(".claude").join("settings.json"))
}

fn is_ours(hook: &Value) -> bool {
	hook.get("url")
		.and_then(Value::as_str)
		.is_some_and(|u| u.starts_with(HOOK_URL_PREFIX))
}

/// Remove our hooks from a parsed settings value. Drops groups and events left empty.
pub fn strip(settings: &mut Value) {
	let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
		return;
	};
	for groups in hooks.values_mut() {
		if let Some(groups) = groups.as_array_mut() {
			for group in groups.iter_mut() {
				if let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) {
					list.retain(|h| !is_ours(h));
				}
			}
			groups.retain(|g| {
				g.get("hooks")
					.and_then(Value::as_array)
					.is_none_or(|l| !l.is_empty())
			});
		}
	}
	hooks.retain(|_, groups| groups.as_array().is_none_or(|g| !g.is_empty()));
	if hooks.is_empty() {
		settings.as_object_mut().unwrap().remove("hooks");
	}
}

/// Add our hooks (idempotent: existing ones are replaced).
pub fn add(settings: &mut Value) -> anyhow::Result<()> {
	strip(settings);
	let Some(root) = settings.as_object_mut() else {
		bail!("settings.json is not a JSON object");
	};
	let hooks = root
		.entry("hooks")
		.or_insert_with(|| Value::Object(Map::new()));
	let Some(hooks) = hooks.as_object_mut() else {
		bail!("\"hooks\" in settings.json is not an object");
	};
	for event in EVENTS {
		let groups = hooks.entry(*event).or_insert_with(|| Value::Array(vec![]));
		let Some(groups) = groups.as_array_mut() else {
			bail!("\"hooks.{event}\" in settings.json is not a list");
		};
		groups.push(
			json!({ "hooks": [{ "type": "http", "url": hook_url(), "timeout": timeout_for(event) }] }),
		);
		if *event == "PreToolUse" {
			groups.push(ask_group());
		}
	}
	Ok(())
}

pub fn is_installed(settings: &Value) -> bool {
	has_ask(settings)
		&& EVENTS.iter().all(|event| {
			settings
				.pointer(&format!("/hooks/{event}"))
				.and_then(Value::as_array)
				.is_some_and(|groups| {
					groups
						.iter()
						.filter_map(|g| g.get("hooks").and_then(Value::as_array))
						.flatten()
						.any(is_ours)
				})
		})
}

/// Some of our hooks are there but not all (installed by an older version).
pub fn partly_installed(settings: &Value) -> bool {
	let has_any = settings
		.get("hooks")
		.and_then(Value::as_object)
		.is_some_and(|h| {
			h.values()
				.filter_map(Value::as_array)
				.flatten()
				.filter_map(|g| g.get("hooks").and_then(Value::as_array))
				.flatten()
				.any(is_ours)
		});
	has_any && (!is_installed(settings) || !timeouts_current(settings))
}

/// Our entries carry the timeouts this version wants.
fn timeouts_current(settings: &Value) -> bool {
	EVENTS.iter().all(|event| {
		settings
			.pointer(&format!("/hooks/{event}"))
			.and_then(Value::as_array)
			.into_iter()
			.flatten()
			.filter_map(|g| g.get("hooks").and_then(Value::as_array))
			.flatten()
			.filter(|h| is_ours(h))
			.all(|h| h.get("timeout").and_then(Value::as_u64) == Some(wanted_timeout(event, h)))
	})
}

pub fn partly_installed_at(path: &Path) -> bool {
	read(path)
		.map(|(v, _)| partly_installed(&v))
		.unwrap_or(false)
}

fn read(path: &Path) -> anyhow::Result<(Value, Option<String>)> {
	match std::fs::read_to_string(path) {
		Ok(text) if text.trim().is_empty() => Ok((json!({}), Some(text))),
		Ok(text) => {
			let value: Value = serde_json::from_str(&text).with_context(|| {
				format!("{} is not valid JSON; not touching it", path.display())
			})?;
			if !value.is_object() {
				bail!("{} is not a JSON object; not touching it", path.display());
			}
			Ok((value, Some(text)))
		}
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((json!({}), None)),
		Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
	}
}

fn write(path: &Path, original: Option<&str>, value: &Value) -> anyhow::Result<Option<PathBuf>> {
	let mut text = serde_json::to_string_pretty(value)?;
	text.push('\n');
	if original == Some(text.as_str()) {
		return Ok(None);
	}
	if let Some(dir) = path.parent() {
		std::fs::create_dir_all(dir)?;
	}
	let name = path
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_else(|| "settings.json".to_owned());
	let mut backup = None;
	if let Some(original) = original {
		let stamp = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map(|d| d.as_secs())
			.unwrap_or(0);
		let b = path.with_file_name(format!("{name}.aideck-{stamp}.bak"));
		std::fs::write(&b, original).with_context(|| format!("backing up to {}", b.display()))?;
		backup = Some(b);
	}
	let tmp = path.with_file_name(format!("{name}.aideck-tmp"));
	std::fs::write(&tmp, &text)?;
	std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
	Ok(backup)
}

/// Result of an install/uninstall, for the property inspector.
pub struct Outcome {
	pub changed: bool,
	pub backup: Option<PathBuf>,
}

pub fn install(path: &Path) -> anyhow::Result<Outcome> {
	let (mut value, original) = read(path)?;
	add(&mut value)?;
	let backup = write(path, original.as_deref(), &value)?;
	Ok(Outcome {
		changed: backup.is_some() || original.is_none(),
		backup,
	})
}

pub fn uninstall(path: &Path) -> anyhow::Result<Outcome> {
	let (mut value, original) = read(path)?;
	if original.is_none() {
		return Ok(Outcome {
			changed: false,
			backup: None,
		});
	}
	strip(&mut value);
	let backup = write(path, original.as_deref(), &value)?;
	Ok(Outcome {
		changed: backup.is_some(),
		backup,
	})
}

pub fn installed_at(path: &Path) -> bool {
	read(path).map(|(v, _)| is_installed(&v)).unwrap_or(false)
}

// F10: register the deck's MCP server for all of the user's Claude Code sessions.

/// `~/.claude.json` (user-scope MCP servers), or `$CLAUDE_CONFIG_DIR/.claude.json` if set.
pub fn user_config_path() -> Option<PathBuf> {
	if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
		return Some(PathBuf::from(dir).join(".claude.json"));
	}
	settings_path()?
		.parent()?
		.parent()
		.map(|home| home.join(".claude.json"))
}

pub const MCP_NAME: &str = "aideck";

fn is_our_mcp(entry: &Value) -> bool {
	entry.get("url").and_then(Value::as_str) == Some(crate::mcp::URL)
}

pub fn mcp_installed(config: &Value) -> bool {
	config
		.pointer(&format!("/mcpServers/{MCP_NAME}"))
		.is_some_and(is_our_mcp)
}

pub fn add_mcp(config: &mut Value) -> anyhow::Result<()> {
	let Some(root) = config.as_object_mut() else {
		bail!(".claude.json is not a JSON object");
	};
	let servers = root
		.entry("mcpServers")
		.or_insert_with(|| Value::Object(Map::new()));
	let Some(servers) = servers.as_object_mut() else {
		bail!("\"mcpServers\" in .claude.json is not an object");
	};
	if servers.get(MCP_NAME).is_some_and(|e| !is_our_mcp(e)) {
		bail!("an MCP server named \"{MCP_NAME}\" already exists and isn't ours; not touching it");
	}
	servers.insert(
		MCP_NAME.to_owned(),
		json!({ "type": "http", "url": crate::mcp::URL }),
	);
	Ok(())
}

pub fn strip_mcp(config: &mut Value) {
	if let Some(servers) = config.get_mut("mcpServers").and_then(Value::as_object_mut)
		&& servers.get(MCP_NAME).is_some_and(is_our_mcp)
	{
		servers.remove(MCP_NAME);
	}
}

pub fn install_mcp(path: &Path) -> anyhow::Result<Outcome> {
	let (mut value, original) = read(path)?;
	add_mcp(&mut value)?;
	let backup = write(path, original.as_deref(), &value)?;
	Ok(Outcome {
		changed: backup.is_some() || original.is_none(),
		backup,
	})
}

pub fn uninstall_mcp(path: &Path) -> anyhow::Result<Outcome> {
	let (mut value, original) = read(path)?;
	if original.is_none() {
		return Ok(Outcome {
			changed: false,
			backup: None,
		});
	}
	strip_mcp(&mut value);
	let backup = write(path, original.as_deref(), &value)?;
	Ok(Outcome {
		changed: backup.is_some(),
		backup,
	})
}

pub fn mcp_installed_at(path: &Path) -> bool {
	read(path).map(|(v, _)| mcp_installed(&v)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
	use super::*;

	const USER: &str = r#"{
  "model": "opus",
  "permissions": { "allow": ["Bash(git status)"] },
  "hooks": {
    "Stop": [
      { "hooks": [{ "type": "command", "command": "say done" }] }
    ],
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "check.sh" }] }
    ]
  }
}"#;

	fn tmpdir(name: &str) -> PathBuf {
		let d =
			std::env::temp_dir().join(format!("aideck-hooks-test-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&d);
		std::fs::create_dir_all(&d).unwrap();
		d
	}

	#[test]
	fn add_keeps_user_hooks_and_is_idempotent() {
		let mut v: Value = serde_json::from_str(USER).unwrap();
		add(&mut v).unwrap();
		add(&mut v).unwrap();
		assert!(is_installed(&v));
		assert_eq!(
			v["hooks"]["Stop"].as_array().unwrap().len(),
			2,
			"user hook + ours, once"
		);
		assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "say done");
		assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "Bash");
		assert_eq!(v["model"], "opus");
		// Key order preserved.
		let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
		assert_eq!(keys, ["model", "permissions", "hooks"]);
	}

	#[test]
	fn strip_restores_original() {
		let original: Value = serde_json::from_str(USER).unwrap();
		let mut v = original.clone();
		add(&mut v).unwrap();
		strip(&mut v);
		assert_eq!(v, original);
		assert!(!is_installed(&v));
	}

	#[test]
	fn strip_removes_hooks_key_when_only_ours() {
		let mut v = json!({ "model": "opus" });
		add(&mut v).unwrap();
		strip(&mut v);
		assert_eq!(v, json!({ "model": "opus" }));
	}

	#[test]
	fn detects_partial_install_from_older_version() {
		let mut v: Value = serde_json::from_str(USER).unwrap();
		assert!(!partly_installed(&v));
		add(&mut v).unwrap();
		assert!(!partly_installed(&v));
		v["hooks"]
			.as_object_mut()
			.unwrap()
			.remove("PermissionRequest");
		assert!(partly_installed(&v) && !is_installed(&v));
		add(&mut v).unwrap();
		assert!(is_installed(&v) && !partly_installed(&v));
		assert_eq!(
			v["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"],
			40
		);
		// Hooks from before the ask hook: upgrade.
		let mut old = v.clone();
		old["hooks"]["PreToolUse"]
			.as_array_mut()
			.unwrap()
			.retain(|g| g.get("matcher").and_then(Value::as_str) != Some("AskUserQuestion"));
		assert!(partly_installed(&old) && !is_installed(&old));
		let ask = v["hooks"]["PreToolUse"]
			.as_array()
			.unwrap()
			.iter()
			.find(|g| g["matcher"] == "AskUserQuestion")
			.expect("ask hook");
		assert_eq!(ask["hooks"][0]["timeout"], ASK_TIMEOUT);
		assert_eq!(ask["hooks"][0]["url"], "http://127.0.0.1:47392/claude/ask");
		// Same events but an old timeout also counts as needing an upgrade.
		v["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"] = json!(2);
		assert!(partly_installed(&v));
	}

	#[test]
	fn rejects_weird_shapes() {
		assert!(add(&mut json!({ "hooks": [] })).is_err());
		assert!(add(&mut json!({ "hooks": { "Stop": {} } })).is_err());
	}

	#[test]
	fn install_backs_up_and_uninstall_round_trips() {
		let dir = tmpdir("roundtrip");
		let path = dir.join("settings.json");
		std::fs::write(&path, USER).unwrap();

		let out = install(&path).unwrap();
		assert!(out.changed);
		let backup = out.backup.expect("backup written");
		assert_eq!(std::fs::read_to_string(&backup).unwrap(), USER);
		assert!(installed_at(&path));

		// Second install is a no-op: no new backup.
		let again = install(&path).unwrap();
		assert!(!again.changed && again.backup.is_none());

		uninstall(&path).unwrap();
		assert!(!installed_at(&path));
		let after: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
		assert_eq!(after, serde_json::from_str::<Value>(USER).unwrap());
		assert!(!dir.join("settings.json.aideck-tmp").exists());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn install_creates_missing_file() {
		let dir = tmpdir("missing");
		let path = dir.join(".claude").join("settings.json");
		let out = install(&path).unwrap();
		assert!(out.changed && out.backup.is_none());
		assert!(installed_at(&path));
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn refuses_invalid_json_and_leaves_it_alone() {
		let dir = tmpdir("invalid");
		let path = dir.join("settings.json");
		std::fs::write(&path, "{ not json").unwrap();
		assert!(install(&path).is_err());
		assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn uninstall_without_file_is_noop() {
		let dir = tmpdir("nofile");
		let out = uninstall(&dir.join("settings.json")).unwrap();
		assert!(!out.changed);
		assert!(!dir.join("settings.json").exists());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn mcp_entry_round_trip_keeps_the_rest() {
		let dir = tmpdir("mcp");
		let path = dir.join(".claude.json");
		let original = r#"{
  "numStartups": 12,
  "mcpServers": {
    "other": { "type": "stdio", "command": "x" }
  },
  "projects": {}
}"#;
		std::fs::write(&path, original).unwrap();
		assert!(!mcp_installed_at(&path));
		let out = install_mcp(&path).unwrap();
		assert!(out.changed && out.backup.is_some());
		assert!(mcp_installed_at(&path));
		let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
		assert_eq!(v["mcpServers"]["other"]["command"], "x");
		assert_eq!(v["numStartups"], 12);
		let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
		assert_eq!(
			keys,
			["numStartups", "mcpServers", "projects"],
			"order kept"
		);
		assert!(!install_mcp(&path).unwrap().changed, "idempotent");
		uninstall_mcp(&path).unwrap();
		assert!(!mcp_installed_at(&path));
		let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
		assert!(v["mcpServers"]["other"].is_object());

		let mut theirs = json!({ "mcpServers": { "aideck": { "command": "mine" } } });
		assert!(add_mcp(&mut theirs).is_err(), "someone else's aideck entry");
		strip_mcp(&mut theirs);
		assert!(theirs["mcpServers"]["aideck"].is_object());
		let _ = std::fs::remove_dir_all(&dir);
	}
}
