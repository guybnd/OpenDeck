//! fork: Mission Control's live session feed. The bundled Claude plugin keeps the session state
//! (hooks, held permission prompts, usage); this proxies its local endpoints for the main window.
//! The webview can't call them itself: the plugin refuses anything with an `Origin` header, so a
//! web page can never approve a prompt. Actions carry the token the plugin writes at start-up.

use std::sync::LazyLock;
use std::time::Duration;

use serde_json::Value;
use tauri::command;

/// The Claude plugin's local server (`hooks::PORT` in the plugin).
pub const PLUGIN_BASE: &str = "http://127.0.0.1:47392";

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
	reqwest::Client::builder()
		// Never send localhost traffic through a system proxy.
		.no_proxy()
		.timeout(Duration::from_secs(3))
		.build()
		.unwrap_or_default()
});

pub fn feed_url(since: u64, watch: bool) -> String {
	format!("{PLUGIN_BASE}/claude/feed?since={since}&watch={}", if watch { 1 } else { 0 })
}

fn token_path() -> Option<std::path::PathBuf> {
	let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
	Some(std::path::PathBuf::from(base).join("aideck").join("talk-token"))
}

/// Add the plugin's token to an action. Only these actions go through.
pub fn with_token(mut action: Value, token: &str) -> Result<Value, String> {
	let kind = action.get("action").and_then(Value::as_str).unwrap_or("");
	if !matches!(kind, "allow" | "always" | "deny" | "open" | "seen" | "install_hooks" | "notify_set" | "notify_test" | "notify_mode") {
		return Err(format!("unknown action {kind:?}"));
	}
	let Some(object) = action.as_object_mut() else {
		return Err("action must be an object".into());
	};
	object.insert("token".into(), Value::String(token.trim().to_owned()));
	Ok(action)
}

/// Poll the feed. `watch` = the window is on screen, so the plugin holds prompts for it.
/// Err("offline") when the Claude plugin isn't running.
#[command]
pub async fn fork_feed(since: u64, watch: bool) -> Result<Value, String> {
	let response = CLIENT.get(feed_url(since, watch)).send().await.map_err(|_| "offline".to_owned())?;
	if !response.status().is_success() {
		// An older plugin without the feed answers 404.
		return Err(format!("plugin answered {}", response.status().as_u16()));
	}
	response.json::<Value>().await.map_err(|e| e.to_string())
}

/// Live usage from Claude Code's local logs (`GET /claude/usage`, Claude plugin 0.13+).
/// Err when the plugin is offline or too old to have it.
#[command]
pub async fn fork_usage() -> Result<Value, String> {
	let response = CLIENT.get(format!("{PLUGIN_BASE}/claude/usage")).send().await.map_err(|_| "offline".to_owned())?;
	if !response.status().is_success() {
		return Err(format!("plugin answered {}", response.status().as_u16()));
	}
	response.json::<Value>().await.map_err(|e| e.to_string())
}

/// Deck notification settings (`GET /claude/notify`, Claude plugin 0.15.3+): {settings, projects}.
#[command]
pub async fn fork_notify() -> Result<Value, String> {
	let response = CLIENT.get(format!("{PLUGIN_BASE}/claude/notify")).send().await.map_err(|_| "offline".to_owned())?;
	if !response.status().is_success() {
		return Err(format!("plugin answered {}", response.status().as_u16()));
	}
	response.json::<Value>().await.map_err(|e| e.to_string())
}

/// Send an action: allow / always / deny {id}, open / seen {session}, install_hooks.
#[command]
pub async fn fork_feed_act(action: Value) -> Result<Value, String> {
	let token = tokio::fs::read_to_string(token_path().ok_or("no token path")?)
		.await
		.map_err(|_| "Claude plugin token not found".to_owned())?;
	let body = with_token(action, &token)?;
	let response = CLIENT.post(format!("{PLUGIN_BASE}/claude/act")).json(&body).send().await.map_err(|_| "offline".to_owned())?;
	if !response.status().is_success() {
		return Err(format!("plugin refused ({})", response.status().as_u16()));
	}
	response.json::<Value>().await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn urls_and_tokens() {
		assert_eq!(feed_url(5, true), "http://127.0.0.1:47392/claude/feed?since=5&watch=1");
		assert_eq!(feed_url(0, false), "http://127.0.0.1:47392/claude/feed?since=0&watch=0");
		let act = with_token(json!({ "action": "allow", "id": 3 }), "abc\r\n").unwrap();
		assert_eq!(act["token"], "abc");
		assert_eq!(act["id"], 3);
		assert!(with_token(json!({ "action": "rm" }), "abc").is_err());
		assert!(with_token(json!({ "action": "notify_set", "settings": {} }), "abc").is_ok());
		assert!(with_token(json!("allow"), "abc").is_err());
	}
}
