//! Live session feed for the app's Mission Control window: sessions with timers, held prompts,
//! plan usage and a short log of what happened (for the "welcome back" digest).
//!
//! OpenDeck's backend polls `GET /claude/feed` (no `Origin`, like every route here) and posts
//! answers to `POST /claude/act` with the talk token, so only local programs that can read
//! `%LOCALAPPDATA%\aideck\talk-token` can approve anything.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::permissions::{Decision, PendingView};
use crate::prompt_text::human_text;
use crate::sessions::{HookEvent, Session, State, one_line, project_name};

pub const FEED_PATH: &str = "/claude/feed";
pub const ACT_PATH: &str = "/claude/act";
/// Bumped when the JSON shape changes, so the app can tell an old plugin.
pub const VERSION: u32 = 1;
const LOG_MAX: usize = 300;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
	/// Wall clock, epoch ms (the app compares it with when you last looked).
	pub t: u64,
	pub session: String,
	pub name: String,
	/// prompt | waiting | done | ended | allowed | always | denied | failed
	pub kind: &'static str,
	pub text: String,
}

static LOG: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

pub fn now_ms() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_millis() as u64)
		.unwrap_or(0)
}

fn push(entry: Entry) {
	let mut log = LOG.lock().unwrap();
	if log.len() >= LOG_MAX {
		log.pop_front();
	}
	log.push_back(entry);
}

fn name_of(session_id: &str) -> String {
	crate::STORE
		.lock()
		.unwrap()
		.sessions()
		.iter()
		.find(|s| s.id == session_id)
		.map(Session::name)
		.unwrap_or_else(|| "Claude".to_owned())
}

/// A hook event was applied: log it if it's worth telling you about later.
pub fn record_event(
	event: &HookEvent,
	before: Option<State>,
	after: Option<State>,
	session: Option<&Session>,
) {
	let Some((kind, text)) = entry_for(event, before, after, session) else {
		return;
	};
	let name = session
		.map(Session::name)
		.unwrap_or_else(|| project_name(&event.cwd));
	push(Entry {
		t: now_ms(),
		session: event.session_id.clone(),
		name,
		kind,
		text,
	});
}

/// A held prompt got an answer (deck key, Mission Control or timeout).
pub fn record_decision(session_id: &str, decision: Decision, summary: &str) {
	let kind = match decision {
		Decision::Allow => "allowed",
		Decision::Always => "always",
		Decision::Deny => "denied",
		Decision::Pass => return,
	};
	push(Entry {
		t: now_ms(),
		session: session_id.to_owned(),
		name: name_of(session_id),
		kind,
		text: summary.to_owned(),
	});
}

/// What a hook event adds to the log, if anything.
pub fn entry_for(
	event: &HookEvent,
	before: Option<State>,
	after: Option<State>,
	session: Option<&Session>,
) -> Option<(&'static str, String)> {
	match event.hook_event_name.as_str() {
		"SessionEnd" => return before.map(|_| ("ended", String::new())),
		"UserPromptSubmit" => {
			// Envelopes from tools (wakes, relays, task notifications) aren't you typing.
			let text = human_text(event.prompt.as_deref()?)?;
			return Some(("prompt", one_line(&text, 120)));
		}
		"StopFailure" => return Some(("failed", event.message.clone().unwrap_or_default())),
		_ => {}
	}
	if after == before {
		return None;
	}
	match after? {
		State::Waiting => {
			let text = session
				.and_then(|s| s.activity.clone())
				.or_else(|| event.message.clone())
				.unwrap_or_default();
			Some(("waiting", one_line(&text, 120)))
		}
		State::Done => Some(("done", String::new())),
		_ => None,
	}
}

/// Entries newer than `since` (epoch ms), oldest first.
pub fn entries_since(since: u64) -> Vec<Entry> {
	LOG.lock()
		.unwrap()
		.iter()
		.filter(|e| e.t > since)
		.cloned()
		.collect()
}

#[derive(Serialize)]
struct SessionView<'a> {
	id: &'a str,
	name: String,
	project: String,
	cwd: &'a str,
	state: State,
	activity: Option<&'a str>,
	prompt: Option<&'a str>,
	/// Start of Claude's last reply.
	reply: Option<&'a str>,
	turn_tools: u32,
	/// Tokens the last finished turn used (quick wins' turns.rs).
	last_turn_tokens: Option<u64>,
	/// ms in the current state
	state_ms: u64,
	/// ms since first seen
	age_ms: u64,
	/// ms since its last hook event
	quiet_ms: u64,
}

fn ms(now: Instant, then: Instant) -> u64 {
	now.saturating_duration_since(then).as_millis() as u64
}

pub struct Snapshot<'a> {
	pub sessions: &'a [Session],
	pub pending: Vec<PendingView>,
	pub usage: Option<crate::usage::Usage>,
	pub hooks_installed: bool,
	/// Deck keys can answer prompts (Allow keys or the home page are on screen).
	pub deck_answers: bool,
	pub now: Instant,
	pub now_ms: u64,
	/// Log entries newer than this (epoch ms).
	pub since: u64,
}

/// The feed's JSON.
pub fn build(s: Snapshot) -> Value {
	let sessions: Vec<SessionView> = s
		.sessions
		.iter()
		.map(|x| SessionView {
			id: &x.id,
			name: x.name(),
			project: project_name(&x.cwd),
			cwd: &x.cwd,
			state: x.state,
			activity: x.activity.as_deref(),
			prompt: x.prompt.as_deref(),
			reply: x.reply.as_deref(),
			turn_tools: x.turn_tools,
			last_turn_tokens: x.last_turn_tokens,
			state_ms: ms(s.now, x.since),
			age_ms: ms(s.now, x.started),
			quiet_ms: ms(s.now, x.last_event),
		})
		.collect();
	let usage = s.usage.map(|u| {
		json!({
			"five_hour": u.five_hour,
			"week": u.week,
			"at_ms": u.at_ms,
			"stale": s.now_ms.saturating_sub(u.at_ms) > crate::usage::STALE_MS,
		})
	});
	let pending: Vec<Value> = s
		.pending
		.iter()
		.map(|p| {
			let mut v = serde_json::to_value(p).unwrap_or(Value::Null);
			v["risk"] = json!(crate::home::risk_label(crate::home::risk(
				&p.tool, &p.detail
			)));
			v
		})
		.collect();
	json!({
		"version": VERSION,
		"now_ms": s.now_ms,
		"hooks_installed": s.hooks_installed,
		"deck_answers": s.deck_answers,
		"sessions": sessions,
		"pending": pending,
		"usage": usage,
		"events": entries_since(s.since),
	})
}

/// `GET /claude/feed?since=<ms>&watch=1`: (since, watching).
pub fn parse_query(url: &str) -> (u64, bool) {
	let mut since = 0;
	let mut watch = false;
	if let Some(q) = url.split_once('?').map(|(_, q)| q) {
		for pair in q.split('&') {
			match pair.split_once('=') {
				Some(("since", v)) => since = v.parse().unwrap_or(0),
				Some(("watch", v)) => watch = v == "1",
				_ => {}
			}
		}
	}
	(since, watch)
}

#[derive(Deserialize)]
struct ActBody {
	#[serde(default)]
	token: String,
	action: String,
	#[serde(default)]
	id: Option<u64>,
	#[serde(default)]
	session: Option<String>,
	/// fork: notify_set / notify_test.
	#[serde(default)]
	settings: Option<Value>,
	/// fork: notify_mode.
	#[serde(default)]
	mode: Option<crate::notify::Mode>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
	Decide(u64, Decision),
	/// Open the session in the Claude app (and mark a finished one seen).
	Open(String),
	/// Finished session looked at: back to idle.
	Seen(String),
	InstallHooks,
	/// Save the notification settings.
	NotifySet(crate::notify::Settings),
	/// Play the sound these settings pick (Mission Control's Test).
	NotifyTest(crate::notify::Settings),
	/// The deck's quick toggle: on / needs you / muted.
	NotifyMode(crate::notify::Mode),
}

/// Parse an action. Err = reason it was refused.
pub fn parse_act(body: &[u8], token_ok: impl Fn(&str) -> bool) -> Result<Command, &'static str> {
	let act: ActBody = serde_json::from_slice(body).map_err(|_| "bad request")?;
	if !token_ok(&act.token) {
		return Err("bad token");
	}
	let session = || {
		act.session
			.clone()
			.filter(|s| !s.is_empty())
			.ok_or("no session")
	};
	let decide = |d| act.id.map(|id| Command::Decide(id, d)).ok_or("no id");
	match act.action.as_str() {
		"allow" => decide(Decision::Allow),
		"always" => decide(Decision::Always),
		"deny" => decide(Decision::Deny),
		"open" => session().map(Command::Open),
		"seen" => session().map(Command::Seen),
		"install_hooks" => Ok(Command::InstallHooks),
		"notify_set" | "notify_test" => {
			let settings: crate::notify::Settings = act
				.settings
				.clone()
				.map(serde_json::from_value)
				.ok_or("no settings")?
				.map_err(|_| "bad settings")?;
			Ok(if act.action == "notify_set" {
				Command::NotifySet(settings)
			} else {
				Command::NotifyTest(settings)
			})
		}
		"notify_mode" => act.mode.map(Command::NotifyMode).ok_or("no mode"),
		_ => Err("unknown action"),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Duration;

	fn ev(name: &str) -> HookEvent {
		HookEvent {
			hook_event_name: name.into(),
			session_id: "a".into(),
			cwd: "E:\\Git\\aideck".into(),
			..Default::default()
		}
	}

	#[test]
	fn log_entries_for_state_changes() {
		use State::*;
		let prompt = HookEvent {
			prompt: Some("run   the tests".into()),
			..ev("UserPromptSubmit")
		};
		assert_eq!(
			entry_for(&prompt, None, Some(Working), None),
			Some(("prompt", "run the tests".into()))
		);
		let wake = HookEvent {
			prompt: Some("<task-notification><task-id>x</task-id></task-notification>".into()),
			..ev("UserPromptSubmit")
		};
		assert_eq!(entry_for(&wake, None, Some(Working), None), None);
		assert_eq!(
			entry_for(&ev("Stop"), Some(Working), Some(Done), None),
			Some(("done", String::new()))
		);
		assert_eq!(entry_for(&ev("Stop"), Some(Done), Some(Done), None), None);
		assert_eq!(
			entry_for(&ev("PreToolUse"), Some(Working), Some(Working), None),
			None
		);
		let waiting = HookEvent {
			message: Some("Claude needs your permission".into()),
			..ev("Notification")
		};
		assert_eq!(
			entry_for(&waiting, Some(Working), Some(Waiting), None),
			Some(("waiting", "Claude needs your permission".into()))
		);
		assert_eq!(
			entry_for(&ev("SessionEnd"), Some(Idle), None, None),
			Some(("ended", String::new()))
		);
		assert_eq!(entry_for(&ev("SessionEnd"), None, None, None), None);
	}

	#[test]
	fn builds_feed_with_timers() {
		let mut store = crate::sessions::Store::default();
		let t0 = Instant::now();
		store.apply(&ev("UserPromptSubmit"), t0);
		let now = t0 + Duration::from_secs(90);
		let feed = build(Snapshot {
			sessions: store.sessions(),
			pending: Vec::new(),
			usage: Some(crate::usage::Usage {
				five_hour: Some(41),
				week: Some(68),
				at_ms: 1_000,
			}),
			hooks_installed: true,
			deck_answers: false,
			now,
			now_ms: 2_000,
			since: u64::MAX,
		});
		assert_eq!(feed["version"], VERSION);
		let s = &feed["sessions"][0];
		assert_eq!(s["state"], "working");
		assert_eq!(s["project"], "aideck");
		assert_eq!(s["state_ms"], 90_000);
		assert_eq!(s["activity"], "Thinking");
		assert_eq!(feed["usage"]["five_hour"], 41);
		assert_eq!(feed["usage"]["stale"], false);
		assert!(feed["events"].as_array().unwrap().is_empty());
	}

	#[test]
	fn query_and_actions() {
		assert_eq!(parse_query("/claude/feed"), (0, false));
		assert_eq!(parse_query("/claude/feed?since=42&watch=1"), (42, true));
		let ok = |t: &str| t == "secret";
		assert_eq!(
			parse_act(br#"{"token":"secret","action":"allow","id":3}"#, ok),
			Ok(Command::Decide(3, Decision::Allow))
		);
		assert_eq!(
			parse_act(br#"{"token":"secret","action":"open","session":"s"}"#, ok),
			Ok(Command::Open("s".into()))
		);
		assert_eq!(
			parse_act(br#"{"token":"nope","action":"allow","id":3}"#, ok),
			Err("bad token")
		);
		assert_eq!(
			parse_act(br#"{"token":"secret","action":"deny"}"#, ok),
			Err("no id")
		);
		assert_eq!(
			parse_act(br#"{"token":"secret","action":"seen","session":""}"#, ok),
			Err("no session")
		);
		assert_eq!(
			parse_act(br#"{"token":"secret","action":"rm"}"#, ok),
			Err("unknown action")
		);
		assert_eq!(parse_act(b"nope", ok), Err("bad request"));
		match parse_act(
			br#"{"token":"secret","action":"notify_set","settings":{"volume":10,"style":"badge"}}"#,
			ok,
		) {
			Ok(Command::NotifySet(s)) => {
				assert_eq!(s.volume, 10);
				assert_eq!(s.style, crate::notify::Style::Badge);
			}
			other => panic!("{other:?}"),
		}
		assert_eq!(
			parse_act(br#"{"token":"secret","action":"notify_test"}"#, ok),
			Err("no settings")
		);
		assert_eq!(
			parse_act(
				br#"{"token":"secret","action":"notify_set","settings":{"style":"loud"}}"#,
				ok
			),
			Err("bad settings")
		);
		assert_eq!(
			parse_act(
				br#"{"token":"secret","action":"notify_mode","mode":"muted"}"#,
				ok
			),
			Ok(Command::NotifyMode(crate::notify::Mode::Muted))
		);
	}
}
