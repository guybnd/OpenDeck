//! Answer Claude Code permission prompts from the deck (F1).
//!
//! A `PermissionRequest` http hook is held open (on its own server thread) until an Allow /
//! Deny / Always key is pressed, the prompt is answered elsewhere, or [`WAIT`] passes. With no
//! answer we reply `{}`, which leaves the decision to Claude's normal prompt.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;

use serde_json::{Value, json};

use crate::sessions::HookEvent;

/// How long we hold a prompt for the deck. The hook's own timeout (hooks.rs) is longer.
pub const WAIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
	Allow,
	Deny,
	/// Allow and apply Claude's suggested permission rule ("don't ask again").
	Always,
	/// No answer from the deck: let Claude ask as usual.
	Pass,
}

pub struct Pending {
	pub id: u64,
	pub session_id: String,
	pub tool: String,
	pub summary: String,
	pub detail: String,
	pub has_suggestions: bool,
	tx: mpsc::Sender<Decision>,
}

static QUEUE: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Set by the plugin when at least one Allow/Deny/Always key is on screen.
pub static KEYS_VISIBLE: AtomicBool = AtomicBool::new(false);
/// Called whenever the queue changes (the plugin redraws keys).
pub static ON_CHANGE: OnceLock<fn()> = OnceLock::new();

fn changed() {
	if let Some(f) = ON_CHANGE.get() {
		f();
	}
}

/// Short text for a key: the command, file or tool.
pub fn summarize(tool: &str, input: Option<&Value>) -> String {
	summarize_to(tool, input, 40)
}

/// Longer text for the home page's approval strip.
pub fn detail(tool: &str, input: Option<&Value>) -> String {
	summarize_to(tool, input, 120)
}

fn summarize_to(tool: &str, input: Option<&Value>, max: usize) -> String {
	let field = |k: &str| input.and_then(|i| i.get(k)).and_then(Value::as_str);
	let text = match tool {
		"Bash" | "PowerShell" => field("command").map(str::to_owned),
		"Edit" | "Write" | "MultiEdit" | "Read" | "NotebookEdit" => field("file_path")
			.or_else(|| field("notebook_path"))
			.map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p).to_owned()),
		"WebFetch" => field("url").map(|u| {
			u.split("//")
				.nth(1)
				.unwrap_or(u)
				.split('/')
				.next()
				.unwrap_or(u)
				.to_owned()
		}),
		_ => None,
	};
	let text = text.unwrap_or_else(|| tool.to_owned());
	let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if one_line.chars().count() > max {
		one_line.chars().take(max - 1).collect::<String>() + "…"
	} else {
		one_line
	}
}

/// The hook's JSON reply for a decision.
pub fn response(decision: Decision, suggestions: Option<&Value>) -> String {
	let decision = match decision {
		Decision::Pass => return "{}".to_owned(),
		Decision::Allow => json!({ "behavior": "allow" }),
		Decision::Deny => json!({ "behavior": "deny", "message": "Denied from the deck." }),
		Decision::Always => match suggestions
			.and_then(Value::as_array)
			.filter(|s| !s.is_empty())
		{
			Some(s) => json!({ "behavior": "allow", "updatedPermissions": s }),
			None => json!({ "behavior": "allow" }),
		},
	};
	json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
		.to_string()
}

/// Blocking: hold a PermissionRequest until decided. Returns the hook reply body.
pub fn wait(event: &HookEvent) -> String {
	if !KEYS_VISIBLE.load(Ordering::Relaxed) {
		return response(Decision::Pass, None);
	}
	let (tx, rx) = mpsc::channel();
	let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
	let tool = event.tool_name.clone().unwrap_or_else(|| "tool".to_owned());
	QUEUE.lock().unwrap().push(Pending {
		id,
		session_id: event.session_id.clone(),
		summary: summarize(&tool, event.tool_input.as_ref()),
		detail: detail(&tool, event.tool_input.as_ref()),
		has_suggestions: event
			.permission_suggestions
			.as_ref()
			.and_then(Value::as_array)
			.is_some_and(|s| !s.is_empty()),
		tool,
		tx,
	});
	changed();
	let decision = rx.recv_timeout(WAIT).unwrap_or(Decision::Pass);
	QUEUE.lock().unwrap().retain(|p| p.id != id);
	changed();
	log::info!("permission {id}: {decision:?}");
	response(decision, event.permission_suggestions.as_ref())
}

/// The prompt the deck keys act on: the oldest one.
pub fn oldest() -> Option<(u64, String, String, String, bool)> {
	QUEUE.lock().unwrap().first().map(|p| {
		(
			p.id,
			p.session_id.clone(),
			p.tool.clone(),
			p.summary.clone(),
			p.has_suggestions,
		)
	})
}

/// The oldest prompt for the approval strip: (session id, tool, detail), and how many wait.
pub fn oldest_detail() -> Option<(String, String, String, usize)> {
	let queue = QUEUE.lock().unwrap();
	queue.first().map(|p| {
		(
			p.session_id.clone(),
			p.tool.clone(),
			p.detail.clone(),
			queue.len(),
		)
	})
}

pub fn pending_for(session_id: &str) -> Option<String> {
	QUEUE
		.lock()
		.unwrap()
		.iter()
		.find(|p| p.session_id == session_id)
		.map(|p| p.tool.clone())
}

/// Answer the oldest prompt. Returns false if there was none.
pub fn decide_oldest(decision: Decision) -> bool {
	let queue = QUEUE.lock().unwrap();
	match queue.first() {
		Some(p) => p.tx.send(decision).is_ok(),
		None => false,
	}
}

/// The session moved on (answered in the app, stopped, …): release its held prompts.
pub fn release_session(session_id: &str) {
	for p in QUEUE
		.lock()
		.unwrap()
		.iter()
		.filter(|p| p.session_id == session_id)
	{
		let _ = p.tx.send(Decision::Pass);
	}
}

/// Events that mean a held prompt was answered some other way.
pub fn releases(hook_event_name: &str) -> bool {
	matches!(
		hook_event_name,
		"PostToolUse"
			| "PostToolUseFailure"
			| "Stop"
			| "StopFailure"
			| "UserPromptSubmit"
			| "SessionEnd"
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn request(session: &str) -> HookEvent {
		HookEvent {
			hook_event_name: "PermissionRequest".into(),
			session_id: session.into(),
			tool_name: Some("Bash".into()),
			tool_input: Some(json!({ "command": "rm -rf build\n&& cargo build" })),
			permission_suggestions: Some(
				json!([{ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "allow", "destination": "localSettings" }]),
			),
			..Default::default()
		}
	}

	#[test]
	fn responses_match_hook_schema() {
		let allow: Value = serde_json::from_str(&response(Decision::Allow, None)).unwrap();
		assert_eq!(
			allow["hookSpecificOutput"]["hookEventName"],
			"PermissionRequest"
		);
		assert_eq!(allow["hookSpecificOutput"]["decision"]["behavior"], "allow");
		let deny: Value = serde_json::from_str(&response(Decision::Deny, None)).unwrap();
		assert_eq!(deny["hookSpecificOutput"]["decision"]["behavior"], "deny");
		let suggestions = json!([{ "type": "setMode", "mode": "acceptEdits" }]);
		let always: Value =
			serde_json::from_str(&response(Decision::Always, Some(&suggestions))).unwrap();
		assert_eq!(
			always["hookSpecificOutput"]["decision"]["updatedPermissions"],
			suggestions
		);
		let always_none: Value =
			serde_json::from_str(&response(Decision::Always, Some(&json!([])))).unwrap();
		assert!(
			always_none["hookSpecificOutput"]["decision"]
				.get("updatedPermissions")
				.is_none()
		);
		assert_eq!(response(Decision::Pass, None), "{}");
	}

	#[test]
	fn summaries_are_short() {
		assert_eq!(
			summarize("Bash", Some(&json!({ "command": "git  status\n" }))),
			"git status"
		);
		assert_eq!(
			summarize(
				"Edit",
				Some(&json!({ "file_path": "E:\\Git\\x\\src\\main.rs" }))
			),
			"main.rs"
		);
		assert_eq!(
			summarize(
				"WebFetch",
				Some(&json!({ "url": "https://docs.rs/foo/bar" }))
			),
			"docs.rs"
		);
		assert_eq!(summarize("mcp__x__y", None), "mcp__x__y");
		assert!(
			summarize("Bash", Some(&json!({ "command": "x".repeat(100) })))
				.chars()
				.count()
				<= 40
		);
	}

	// One test drives the shared queue end to end, so parallel tests can't interfere.
	#[test]
	fn hold_decide_release_and_pass_through() {
		KEYS_VISIBLE.store(false, Ordering::Relaxed);
		assert_eq!(
			wait(&request("s0")),
			"{}",
			"no keys on the deck: don't hold"
		);

		KEYS_VISIBLE.store(true, Ordering::Relaxed);
		let waiter = std::thread::spawn(|| wait(&request("s1")));
		while oldest().is_none() {
			std::thread::sleep(Duration::from_millis(5));
		}
		let (_, session, tool, summary, has_suggestions) = oldest().unwrap();
		assert_eq!((session.as_str(), tool.as_str()), ("s1", "Bash"));
		assert_eq!(summary, "rm -rf build && cargo build");
		assert!(has_suggestions);
		assert_eq!(pending_for("s1").as_deref(), Some("Bash"));
		assert!(decide_oldest(Decision::Always));
		let reply: Value = serde_json::from_str(&waiter.join().unwrap()).unwrap();
		assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "allow");
		assert!(reply["hookSpecificOutput"]["decision"]["updatedPermissions"].is_array());
		assert!(oldest().is_none());

		let waiter = std::thread::spawn(|| wait(&request("s2")));
		while oldest().is_none() {
			std::thread::sleep(Duration::from_millis(5));
		}
		release_session("s2");
		assert_eq!(waiter.join().unwrap(), "{}");
		assert!(!decide_oldest(Decision::Allow));
	}
}
