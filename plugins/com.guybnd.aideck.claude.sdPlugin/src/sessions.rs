//! Claude Code session tracking. Pure state machine fed by hook events; no I/O.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::prompt_text::human_text;

/// Claude Code's multiple-choice question tool.
pub const ASK_TOOL: &str = "AskUserQuestion";

/// Sessions with no hook event for this long are dropped (app closed without SessionEnd).
pub const STALE_AFTER: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
	/// Started or acknowledged, nothing happening.
	Idle,
	/// Claude is thinking or running tools.
	Working,
	/// Claude needs you (permission prompt, question).
	Waiting,
	/// Claude finished its turn; not looked at yet.
	Done,
}

/// The parts of a Claude Code hook payload we use. Everything else is ignored.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct HookEvent {
	pub hook_event_name: String,
	pub session_id: String,
	pub cwd: String,
	pub notification_type: Option<String>,
	pub message: Option<String>,
	pub tool_name: Option<String>,
	pub tool_input: Option<serde_json::Value>,
	pub permission_suggestions: Option<serde_json::Value>,
	/// UserPromptSubmit: what you asked (Mission Control shows it on the card).
	pub prompt: Option<String>,
	/// The session's JSONL transcript (quick wins: tokens per turn, see turns.rs).
	pub transcript_path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Session {
	pub id: String,
	pub cwd: String,
	pub state: State,
	/// Title from the Claude desktop app, when it knows this session.
	pub title: Option<String>,
	/// First thing you asked it (short), the name when the app has no title.
	pub topic: Option<String>,
	/// fork: the project thread (`cmsg_…`) this session runs for over Remote Control. Its key
	/// shows the thread's title, not the brief it was started with.
	pub thread: Option<String>,
	/// What it's doing right now ("Bash npm test", "Thinking"), for the home tiles.
	pub activity: Option<String>,
	#[serde(skip)]
	pub last_event: Instant,
	/// When it entered its current state (timers in Mission Control).
	#[serde(skip)]
	pub since: Instant,
	/// First hook event seen.
	#[serde(skip)]
	pub started: Instant,
	/// Tool calls since your last prompt.
	pub turn_tools: u32,
	/// Your last prompt, one line, capped.
	pub prompt: Option<String>,
	/// Quick wins (timer): when the current/last turn started (your prompt) and ended (Stop).
	#[serde(skip)]
	pub turn_started: Option<Instant>,
	#[serde(skip)]
	pub turn_ended: Option<Instant>,
	/// Tokens the last finished turn used (from the transcript; see turns.rs).
	pub last_turn_tokens: Option<u64>,
	/// Start of Claude's last reply (from the transcript), for Mission Control.
	pub reply: Option<String>,
	/// Seconds the current turn has run (working) or the last one took (done), for /claude/status.
	pub turn_secs: Option<u64>,
}

impl Session {
	/// Short label for a key: the app's title, else your first prompt, else the last folder of the working directory.
	pub fn name(&self) -> String {
		self.title
			.clone()
			.or_else(|| self.topic.clone())
			.unwrap_or_else(|| project_name(&self.cwd))
	}
}

const PROMPT_MAX: usize = 200;
const TOPIC_MAX: usize = 40;

/// Collapse whitespace and cap at `max` characters (with an ellipsis).
pub fn one_line(text: &str, max: usize) -> String {
	let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if line.chars().count() > max {
		line.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
	} else {
		line
	}
}

pub fn project_name(cwd: &str) -> String {
	let trimmed = cwd.trim_end_matches(['/', '\\']);
	let name = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
	if name.is_empty() {
		"Claude".to_owned()
	} else {
		name.to_owned()
	}
}

/// Sessions in first-seen order, so a session keeps its key while it lives.
#[derive(Default, Debug)]
pub struct Store {
	sessions: Vec<Session>,
	/// fork: resolved from the deck (hidden until you prompt them again).
	resolved: std::collections::HashSet<String>,
}

impl Store {
	pub fn sessions(&self) -> &[Session] {
		&self.sessions
	}

	/// Apply one hook event. Returns true if anything visible changed.
	pub fn apply(&mut self, event: &HookEvent, now: Instant) -> bool {
		if event.session_id.is_empty() {
			return false;
		}
		// fork: a resolved session stays hidden until you prompt it again.
		if self.resolved.contains(&event.session_id) {
			if event.hook_event_name != "UserPromptSubmit" {
				return false;
			}
			self.resolved.remove(&event.session_id);
		}
		if event.hook_event_name == "SessionEnd" {
			let before = self.sessions.len();
			self.sessions.retain(|s| s.id != event.session_id);
			return self.sessions.len() != before;
		}

		let mut is_new = false;
		let index = match self.sessions.iter().position(|s| s.id == event.session_id) {
			Some(i) => i,
			None => {
				is_new = true;
				self.sessions.push(Session {
					id: event.session_id.clone(),
					cwd: event.cwd.clone(),
					state: State::Idle,
					title: None,
					topic: None,
					thread: None,
					activity: None,
					last_event: now,
					since: now,
					started: now,
					turn_tools: 0,
					prompt: None,
					turn_started: None,
					turn_ended: None,
					last_turn_tokens: None,
					reply: None,
					turn_secs: None,
				});
				self.sessions.len() - 1
			}
		};
		let session = &mut self.sessions[index];
		let before = (session.state, session.cwd.clone(), session.activity.clone());
		session.last_event = now;
		if !event.cwd.is_empty() {
			session.cwd = event.cwd.clone();
		}
		if let Some(next) = next_state(session.state, event)
			&& next != session.state
		{
			session.state = next;
			session.since = now;
		}
		match event.hook_event_name.as_str() {
			"UserPromptSubmit" => {
				session.turn_tools = 0;
				if let Some(p) = event.prompt.as_deref().and_then(human_text) {
					session.topic.get_or_insert_with(|| one_line(&p, TOPIC_MAX));
					session.prompt = Some(one_line(&p, PROMPT_MAX));
				}
			}
			"PreToolUse" => session.turn_tools = session.turn_tools.saturating_add(1),
			_ => {}
		}
		if let Some(activity) = next_activity(event) {
			session.activity = activity;
		}
		match event.hook_event_name.as_str() {
			"UserPromptSubmit" => {
				session.turn_started = Some(now);
				session.turn_ended = None;
				session.last_turn_tokens = None;
			}
			// Tool calls with no prompt seen (plugin started mid-turn): time from here.
			"PreToolUse" | "PostToolUse" if session.turn_started.is_none() => {
				session.turn_started = Some(now);
			}
			"Stop" | "StopFailure" if session.turn_ended.is_none() => {
				session.turn_ended = Some(now);
			}
			_ => {}
		}
		session.turn_secs = turn_secs(session, now);
		is_new || before != (session.state, session.cwd.clone(), session.activity.clone())
	}

	/// Claude's last reply, once read from the transcript. True if it changed.
	pub fn set_reply(&mut self, id: &str, reply: Option<String>) -> bool {
		match self.sessions.iter_mut().find(|s| s.id == id) {
			Some(s) if reply.is_some() && s.reply != reply => {
				s.reply = reply;
				true
			}
			_ => false,
		}
	}

	/// Tokens of a finished turn, once read from the transcript. True if it changed.
	pub fn set_turn_tokens(&mut self, id: &str, tokens: Option<u64>) -> bool {
		match self.sessions.iter_mut().find(|s| s.id == id) {
			Some(s) if s.last_turn_tokens != tokens => {
				s.last_turn_tokens = tokens;
				true
			}
			_ => false,
		}
	}

	/// Bring back a session from its transcript (startup). Live hook data wins: known ids are left alone.
	pub fn restore(&mut self, r: crate::restore::Restored, now: Instant) -> bool {
		if self.resolved.contains(&r.id) || self.sessions.iter().any(|s| s.id == r.id) {
			return false;
		}
		let then = now.checked_sub(r.age).unwrap_or(now);
		self.sessions.push(Session {
			id: r.id,
			cwd: r.cwd,
			state: r.state,
			title: None,
			topic: r.topic,
			thread: None,
			activity: None,
			last_event: then,
			since: then,
			started: then,
			turn_tools: 0,
			prompt: r.prompt,
			turn_started: None,
			turn_ended: None,
			last_turn_tokens: None,
			reply: r.reply,
			turn_secs: None,
		});
		true
	}

	/// Refresh `turn_secs` for the status feed.
	pub fn tick(&mut self, now: Instant) {
		for s in &mut self.sessions {
			s.turn_secs = turn_secs(s, now);
		}
	}

	pub fn state_of(&self, id: &str) -> Option<State> {
		self.sessions.iter().find(|s| s.id == id).map(|s| s.state)
	}

	/// Set a session's desktop title. Returns true if it changed.
	pub fn set_title(&mut self, id: &str, title: Option<String>) -> bool {
		match self.sessions.iter_mut().find(|s| s.id == id) {
			Some(s) if s.title != title => {
				s.title = title;
				true
			}
			_ => false,
		}
	}

	/// fork: the project thread a session runs for. Returns true if it changed.
	pub fn set_thread(&mut self, id: &str, thread: Option<String>) -> bool {
		match self.sessions.iter_mut().find(|s| s.id == id) {
			Some(s) if s.thread != thread => {
				s.thread = thread;
				true
			}
			_ => false,
		}
	}

	/// fork: (session id, thread id) for sessions that run a project thread.
	pub fn threads(&self) -> Vec<(String, String)> {
		self.sessions
			.iter()
			.filter_map(|s| Some((s.id.clone(), s.thread.clone()?)))
			.collect()
	}

	/// You looked at it: a finished session goes back to idle.
	pub fn acknowledge(&mut self, id: &str) -> bool {
		match self.sessions.iter_mut().find(|s| s.id == id) {
			Some(s) if s.state == State::Done => {
				s.state = State::Idle;
				true
			}
			_ => false,
		}
	}

	/// fork: Resolve from the deck: done with it, off the deck until you prompt it again.
	/// Returns true if it was shown.
	pub fn resolve(&mut self, id: &str) -> bool {
		self.resolved.insert(id.to_owned());
		let before = self.sessions.len();
		self.sessions.retain(|s| s.id != id);
		self.sessions.len() != before
	}

	/// fork: resolved ids (saved across restarts).
	pub fn resolved(&self) -> Vec<String> {
		let mut ids: Vec<String> = self.resolved.iter().cloned().collect();
		ids.sort();
		ids
	}

	/// fork: load saved resolved ids (startup, before restoring transcripts).
	pub fn set_resolved(&mut self, ids: impl IntoIterator<Item = String>) {
		self.resolved.extend(ids);
	}

	/// Drop sessions that went quiet. Returns true if any were dropped.
	pub fn expire(&mut self, now: Instant) -> bool {
		let before = self.sessions.len();
		self.sessions
			.retain(|s| now.saturating_duration_since(s.last_event) < STALE_AFTER);
		self.sessions.len() != before
	}
}

/// How long the current turn has run, or the last one took.
pub fn turn_time(session: &Session, now: Instant) -> Option<Duration> {
	let start = session.turn_started?;
	let end = session.turn_ended.unwrap_or(now);
	Some(end.saturating_duration_since(start))
}

fn turn_secs(session: &Session, now: Instant) -> Option<u64> {
	turn_time(session, now).map(|d| d.as_secs())
}

/// Sessions that want you: waiting ones first, then finished ones, each oldest first.
pub fn needing_attention(sessions: &[Session]) -> Vec<&Session> {
	let waiting = sessions.iter().filter(|s| s.state == State::Waiting);
	let done = sessions.iter().filter(|s| s.state == State::Done);
	waiting.chain(done).collect()
}

/// Menu order: everyone who needs you first, then the rest (working, then idle).
pub fn menu_order(sessions: &[Session]) -> Vec<&Session> {
	let rest = [State::Working, State::Idle]
		.into_iter()
		.flat_map(|st| sessions.iter().filter(move |s| s.state == st));
	needing_attention(sessions)
		.into_iter()
		.chain(rest)
		.collect()
}

/// Some(new activity) when the event changes it; None to leave it.
fn next_activity(event: &HookEvent) -> Option<Option<String>> {
	match event.hook_event_name.as_str() {
		"UserPromptSubmit" => Some(Some("Thinking".to_owned())),
		"PreToolUse" if event.tool_name.as_deref() == Some(ASK_TOOL) => {
			Some(Some("Question".to_owned()))
		}
		"PreToolUse" | "PermissionRequest" => {
			let tool = event.tool_name.as_deref().unwrap_or("tool");
			let what = crate::permissions::summarize(tool, event.tool_input.as_ref());
			Some(Some(if what == tool {
				tool.to_owned()
			} else {
				format!("{tool} {what}")
			}))
		}
		"Stop" | "StopFailure" | "SessionStart" => Some(None),
		_ => None,
	}
}

fn next_state(current: State, event: &HookEvent) -> Option<State> {
	match event.hook_event_name.as_str() {
		"SessionStart" => Some(State::Idle),
		// Claude asks you a multiple-choice question: that's waiting on you.
		"PreToolUse" if event.tool_name.as_deref() == Some(ASK_TOOL) => Some(State::Waiting),
		"UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure"
		| "SubagentStart" => Some(State::Working),
		"Stop" | "StopFailure" => Some(State::Done),
		"PermissionRequest" => Some(State::Waiting),
		"Notification" => match event.notification_type.as_deref() {
			// Fires a while after Stop; "done" already says Claude is waiting for you.
			Some("idle_prompt") => {
				(current != State::Done && current != State::Idle).then_some(State::Waiting)
			}
			Some("auth_success") => None,
			Some(_) => Some(State::Waiting),
			// Older payloads have only a message.
			None => {
				let msg = event.message.as_deref().unwrap_or("").to_lowercase();
				let asks = msg.contains("permission") || msg.contains("needs your");
				(asks || current == State::Working).then_some(State::Waiting)
			}
		},
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ev(name: &str, id: &str) -> HookEvent {
		HookEvent {
			hook_event_name: name.into(),
			session_id: id.into(),
			cwd: "E:\\Git\\aideck".into(),
			..Default::default()
		}
	}

	fn notif(id: &str, kind: &str) -> HookEvent {
		HookEvent {
			notification_type: Some(kind.into()),
			..ev("Notification", id)
		}
	}

	fn state(store: &Store, id: &str) -> State {
		store.sessions().iter().find(|s| s.id == id).unwrap().state
	}

	#[test]
	fn lifecycle_working_waiting_done() {
		let mut s = Store::default();
		let now = Instant::now();
		assert!(s.apply(&ev("UserPromptSubmit", "a"), now));
		assert_eq!(state(&s, "a"), State::Working);
		assert!(s.apply(&notif("a", "permission_prompt"), now));
		assert_eq!(state(&s, "a"), State::Waiting);
		assert!(s.apply(&ev("PostToolUse", "a"), now));
		assert_eq!(state(&s, "a"), State::Working);
		s.apply(&ev("PreToolUse", "a"), now);
		assert!(!s.apply(&ev("PreToolUse", "a"), now), "no visible change");
		assert!(s.apply(&ev("Stop", "a"), now));
		assert_eq!(state(&s, "a"), State::Done);
		assert!(s.apply(&ev("SessionEnd", "a"), now));
		assert!(s.sessions().is_empty());
	}

	#[test]
	fn resolved_stays_hidden_until_prompted() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("Stop", "a"), now);
		assert!(s.resolve("a"));
		assert!(s.sessions().is_empty());
		assert!(!s.apply(&ev("Stop", "a"), now), "late events stay hidden");
		assert!(s.sessions().is_empty());
		assert_eq!(s.resolved(), ["a"]);
		assert!(
			s.apply(&ev("UserPromptSubmit", "a"), now),
			"prompting brings it back"
		);
		assert_eq!(state(&s, "a"), State::Working);
		assert!(s.resolved().is_empty());
	}

	#[test]
	fn permission_request_waits() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("PreToolUse", "a"), now);
		assert!(s.apply(&ev("PermissionRequest", "a"), now));
		assert_eq!(state(&s, "a"), State::Waiting);
	}

	#[test]
	fn idle_prompt_does_not_override_done() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("Stop", "a"), now);
		assert!(!s.apply(&notif("a", "idle_prompt"), now));
		assert_eq!(state(&s, "a"), State::Done);
	}

	#[test]
	fn new_session_counts_as_change_even_if_idle() {
		let mut s = Store::default();
		assert!(s.apply(&ev("SessionStart", "a"), Instant::now()));
		assert_eq!(state(&s, "a"), State::Idle);
	}

	#[test]
	fn keeps_first_seen_order() {
		let mut s = Store::default();
		let now = Instant::now();
		for id in ["a", "b", "c"] {
			s.apply(&ev("UserPromptSubmit", id), now);
		}
		s.apply(&ev("Stop", "a"), now);
		let ids: Vec<_> = s.sessions().iter().map(|x| x.id.as_str()).collect();
		assert_eq!(ids, ["a", "b", "c"]);
	}

	#[test]
	fn attention_order_is_waiting_then_done() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("Stop", "done1"), now);
		s.apply(&ev("UserPromptSubmit", "busy"), now);
		s.apply(&notif("wait1", "permission_prompt"), now);
		let ids: Vec<_> = needing_attention(s.sessions())
			.iter()
			.map(|x| x.id.as_str())
			.collect();
		assert_eq!(ids, ["wait1", "done1"]);
	}

	#[test]
	fn menu_order_puts_needs_first() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("SessionStart", "idle"), now);
		s.apply(&ev("UserPromptSubmit", "busy"), now);
		s.apply(&ev("Stop", "done"), now);
		s.apply(&notif("wait", "permission_prompt"), now);
		let ids: Vec<_> = menu_order(s.sessions())
			.iter()
			.map(|x| x.id.as_str())
			.collect();
		assert_eq!(ids, ["wait", "done", "busy", "idle"]);
	}

	#[test]
	fn acknowledge_only_clears_done() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("UserPromptSubmit", "a"), now);
		assert!(!s.acknowledge("a"));
		s.apply(&ev("Stop", "a"), now);
		assert!(s.acknowledge("a"));
		assert_eq!(state(&s, "a"), State::Idle);
	}

	#[test]
	fn expire_drops_stale() {
		let mut s = Store::default();
		let then = Instant::now();
		s.apply(&ev("Stop", "a"), then);
		assert!(!s.expire(then + Duration::from_secs(60)));
		assert!(s.expire(then + STALE_AFTER + Duration::from_secs(1)));
		assert!(s.sessions().is_empty());
	}

	#[test]
	fn tracks_activity() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("UserPromptSubmit", "a"), now);
		assert_eq!(s.sessions()[0].activity.as_deref(), Some("Thinking"));
		let tool = HookEvent {
			tool_name: Some("Bash".into()),
			tool_input: Some(serde_json::json!({ "command": "npm test" })),
			..ev("PreToolUse", "a")
		};
		assert!(s.apply(&tool, now), "activity change is visible");
		assert_eq!(s.sessions()[0].activity.as_deref(), Some("Bash npm test"));
		s.apply(&ev("Stop", "a"), now);
		assert_eq!(s.sessions()[0].activity, None);
		assert_eq!(s.state_of("a"), Some(State::Done));
		assert_eq!(s.state_of("b"), None);
	}

	#[test]
	fn timers_tools_and_prompt() {
		let mut s = Store::default();
		let t0 = Instant::now();
		let t1 = t0 + Duration::from_secs(5);
		let prompt = HookEvent {
			prompt: Some("fix   the\ndeck".into()),
			..ev("UserPromptSubmit", "a")
		};
		s.apply(&prompt, t0);
		s.apply(&ev("PreToolUse", "a"), t1);
		s.apply(&ev("PreToolUse", "a"), t1);
		let a = &s.sessions()[0];
		assert_eq!(a.prompt.as_deref(), Some("fix the deck"));
		assert_eq!(a.turn_tools, 2);
		assert_eq!(a.since, t0, "still working: timer keeps running");
		assert_eq!(a.started, t0);
		s.apply(&ev("Stop", "a"), t1);
		assert_eq!(s.sessions()[0].since, t1);
		s.apply(&ev("UserPromptSubmit", "a"), t1);
		assert_eq!(s.sessions()[0].turn_tools, 0);
		assert_eq!(s.sessions()[0].prompt.as_deref(), Some("fix the deck"));
		assert_eq!(
			s.sessions()[0].name(),
			"fix the deck",
			"first prompt names it"
		);
		let note = HookEvent {
			prompt: Some("<task-notification><task-id>x</task-id></task-notification>".into()),
			..ev("UserPromptSubmit", "a")
		};
		s.apply(&note, t1);
		assert_eq!(
			s.sessions()[0].prompt.as_deref(),
			Some("fix the deck"),
			"envelopes are not prompts"
		);
		assert!(s.set_thread("a", Some("cmsg_x".into())));
		assert!(!s.set_thread("a", Some("cmsg_x".into())));
		assert_eq!(s.threads(), [("a".to_owned(), "cmsg_x".to_owned())]);
		s.set_title("a", Some("Deck dropout".into()));
		assert_eq!(
			s.sessions()[0].name(),
			"Deck dropout",
			"the app's title wins"
		);
		assert_eq!(one_line(&"x".repeat(300), 10).chars().count(), 10);
	}

	#[test]
	fn times_turns() {
		let mut s = Store::default();
		let t0 = Instant::now();
		s.apply(&ev("UserPromptSubmit", "a"), t0);
		let later = t0 + Duration::from_secs(90);
		assert_eq!(
			turn_time(&s.sessions()[0], later),
			Some(Duration::from_secs(90))
		);
		s.apply(&ev("PreToolUse", "a"), t0 + Duration::from_secs(10));
		s.apply(&ev("Stop", "a"), t0 + Duration::from_secs(120));
		assert!(s.set_turn_tokens("a", Some(1200)));
		assert!(!s.set_turn_tokens("a", Some(1200)));
		let done_later = t0 + Duration::from_secs(999);
		assert_eq!(
			turn_time(&s.sessions()[0], done_later),
			Some(Duration::from_secs(120)),
			"done: frozen at Stop"
		);
		s.tick(done_later);
		assert_eq!(s.sessions()[0].turn_secs, Some(120));
		// A new prompt restarts the clock and clears the old tokens.
		s.apply(&ev("UserPromptSubmit", "a"), done_later);
		assert_eq!(s.sessions()[0].last_turn_tokens, None);
		assert_eq!(
			turn_time(&s.sessions()[0], done_later),
			Some(Duration::ZERO)
		);
		// Seen mid-turn: timed from the first tool call.
		s.apply(&ev("PostToolUse", "b"), t0);
		assert!(s.sessions()[1].turn_started.is_some());
	}

	#[test]
	fn a_question_needs_you() {
		let mut s = Store::default();
		let now = Instant::now();
		s.apply(&ev("UserPromptSubmit", "a"), now);
		let ask = HookEvent {
			tool_name: Some("AskUserQuestion".into()),
			..ev("PreToolUse", "a")
		};
		assert!(s.apply(&ask, now));
		assert_eq!(state(&s, "a"), State::Waiting);
		assert_eq!(s.sessions()[0].activity.as_deref(), Some("Question"));
		s.apply(&ev("PostToolUse", "a"), now);
		assert_eq!(state(&s, "a"), State::Working);
	}

	#[test]
	fn ignores_events_without_session() {
		let mut s = Store::default();
		assert!(!s.apply(&ev("Stop", ""), Instant::now()));
	}

	#[test]
	fn project_names() {
		assert_eq!(project_name("E:\\Git\\aideck"), "aideck");
		assert_eq!(project_name("/home/guy/proj/"), "proj");
		assert_eq!(project_name(""), "Claude");
	}

	#[test]
	fn parses_real_payload_and_ignores_extra_fields() {
		let json = r#"{"session_id":"abc","transcript_path":"x","cwd":"C:\\w\\demo","hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash","permission_mode":"default"}"#;
		let e: HookEvent = serde_json::from_str(json).unwrap();
		let mut s = Store::default();
		s.apply(&e, Instant::now());
		assert_eq!(state(&s, "abc"), State::Waiting);
		assert_eq!(s.sessions()[0].name(), "demo");
	}
}
