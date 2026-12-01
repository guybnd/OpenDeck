//! Quick wins: answer Claude's own multiple-choice questions (the `AskUserQuestion` tool) on
//! the deck. A PreToolUse http hook matched to that tool (hooks.rs, `POST /claude/ask`) is held
//! while the deck shows the question; the action row holds the options, one press answers. The
//! reply allows the tool with `answers` filled in (keyed by question text, value = the option's
//! label), so Claude carries on without its own dialog. With no answer in [`WAIT`], or when you
//! press the strip ("answer in the app"), we reply `{}` and Claude asks as usual.
//!
//! Several questions in one call are asked one after another. Multi-select questions are left
//! to the app. Four options don't fit three keys: the third key pages ("More").

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::sessions::HookEvent;

pub const PATH: &str = "/claude/ask";
/// How long a question waits for the deck. The hook's own timeout (hooks.rs) is longer.
pub const WAIT: Duration = Duration::from_secs(60);
/// Keys on the action row.
const KEYS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
	pub text: String,
	pub header: String,
	pub options: Vec<String>,
}

enum Outcome {
	Answered(Vec<String>),
	Pass,
}

struct Pending {
	id: u64,
	session_id: String,
	/// fork: who asks, when it isn't a local session (a project thread's title).
	title: Option<String>,
	questions: Vec<Question>,
	/// Answers so far, one per question.
	answers: Vec<String>,
	page: usize,
	tx: mpsc::Sender<Outcome>,
}

static QUEUE: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Set by the plugin while the home page's action row is on screen.
pub static VISIBLE: AtomicBool = AtomicBool::new(false);
/// Called whenever what's shown changes (the plugin redraws keys).
pub static ON_CHANGE: OnceLock<fn()> = OnceLock::new();

fn changed() {
	if let Some(f) = ON_CHANGE.get() {
		f();
	}
}

/// The questions in a tool input, or None if the deck can't answer them (multi-select, odd shape).
pub fn parse(input: &Value) -> Option<Vec<Question>> {
	let list = input.get("questions")?.as_array()?;
	if list.is_empty() {
		return None;
	}
	list.iter()
		.map(|q| {
			if q.get("multiSelect").and_then(Value::as_bool) == Some(true) {
				return None;
			}
			let text = q.get("question")?.as_str()?.trim().to_owned();
			let options: Vec<String> = q
				.get("options")?
				.as_array()?
				.iter()
				.filter_map(|o| o.get("label").and_then(Value::as_str))
				.map(|l| l.trim().to_owned())
				.filter(|l| !l.is_empty())
				.collect();
			if text.is_empty() || options.is_empty() {
				return None;
			}
			Some(Question {
				text,
				header: q
					.get("header")
					.and_then(Value::as_str)
					.unwrap_or("")
					.trim()
					.to_owned(),
				options,
			})
		})
		.collect()
}

/// The hook reply: allow the tool with the answers filled in, or `{}` to let Claude ask.
pub fn response(input: &Value, questions: &[Question], answers: Option<&[String]>) -> String {
	let Some(answers) = answers.filter(|a| a.len() == questions.len()) else {
		return "{}".to_owned();
	};
	let mut updated = input.as_object().cloned().unwrap_or_default();
	let map: Map<String, Value> = questions
		.iter()
		.zip(answers)
		.map(|(q, a)| (q.text.clone(), Value::String(a.clone())))
		.collect();
	updated.insert("answers".to_owned(), Value::Object(map));
	json!({ "hookSpecificOutput": {
		"hookEventName": "PreToolUse",
		"permissionDecision": "allow",
		"permissionDecisionReason": "Answered on the AI Dock deck.",
		"updatedInput": Value::Object(updated),
	} })
	.to_string()
}

/// Blocking: hold an AskUserQuestion until answered on the deck. Returns the hook reply body.
pub fn wait(event: &HookEvent, wait: Duration) -> String {
	let input = event.tool_input.clone().unwrap_or(Value::Null);
	let Some(questions) = parse(&input) else {
		return "{}".to_owned();
	};
	if !VISIBLE.load(Ordering::Relaxed) || event.session_id.is_empty() {
		return "{}".to_owned();
	}
	let (tx, rx) = mpsc::channel();
	let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
	QUEUE.lock().unwrap().push(Pending {
		id,
		session_id: event.session_id.clone(),
		title: None,
		questions: questions.clone(),
		answers: Vec::new(),
		page: 0,
		tx,
	});
	changed();
	let outcome = rx.recv_timeout(wait).unwrap_or(Outcome::Pass);
	QUEUE.lock().unwrap().retain(|p| p.id != id);
	changed();
	match outcome {
		Outcome::Answered(answers) => {
			log::info!("question {id}: answered on the deck");
			response(&input, &questions, Some(&answers))
		}
		Outcome::Pass => {
			log::info!("question {id}: left to the app");
			"{}".to_owned()
		}
	}
}

/// How long a project thread's decision stays on the deck when nobody answers.
pub const EXTERNAL_WAIT: Duration = Duration::from_secs(10 * 60);

/// fork: show a question that isn't from a local session's hook (a project thread's decision
/// card) with the same keys. `key` identifies the asker (one question per key at a time);
/// `on_answer` gets the chosen option's index, or None when passed, timed out or released.
/// Returns false when that key already has one on the deck.
pub fn ask_external(
	key: String,
	title: String,
	question: Question,
	wait: Duration,
	on_answer: Box<dyn FnOnce(Option<usize>) + Send>,
) -> bool {
	if question.options.is_empty() || pending_for(&key) {
		return false;
	}
	let (tx, rx) = mpsc::channel();
	let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
	let options = question.options.clone();
	QUEUE.lock().unwrap().push(Pending {
		id,
		session_id: key,
		title: Some(title),
		questions: vec![question],
		answers: Vec::new(),
		page: 0,
		tx,
	});
	changed();
	std::thread::spawn(move || {
		let outcome = rx.recv_timeout(wait).unwrap_or(Outcome::Pass);
		QUEUE.lock().unwrap().retain(|p| p.id != id);
		changed();
		let index = match outcome {
			Outcome::Answered(labels) => labels
				.first()
				.and_then(|l| options.iter().position(|o| o == l)),
			Outcome::Pass => None,
		};
		on_answer(index);
	});
	true
}

/// What the deck shows for the oldest question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
	pub session: String,
	/// Who asks, when it isn't a local session.
	pub title: Option<String>,
	pub header: String,
	pub text: String,
	/// (option index, label) on the action row's keys, in order.
	pub options: Vec<(usize, String)>,
	/// The last key pages through the options.
	pub more: bool,
	/// Question n of m (1-based).
	pub step: usize,
	pub steps: usize,
}

/// Options shown on `page`, and whether there's paging.
fn page_of(options: usize, page: usize) -> (std::ops::Range<usize>, bool) {
	if options <= KEYS {
		return (0..options, false);
	}
	let per = KEYS - 1;
	let pages = options.div_ceil(per);
	let page = page % pages;
	(page * per..((page + 1) * per).min(options), true)
}

/// fork: the question the deck acts on: the oldest one, or the oldest of `session`.
fn target(queue: &[Pending], session: Option<&str>) -> Option<usize> {
	queue
		.iter()
		.position(|p| session.is_none_or(|s| p.session_id == s))
}

pub fn current_for(session: Option<&str>) -> Option<View> {
	let queue = QUEUE.lock().unwrap();
	let p = &queue[target(&queue, session)?];
	let q = p.questions.get(p.answers.len())?;
	let (range, more) = page_of(q.options.len(), p.page);
	Some(View {
		session: p.session_id.clone(),
		title: p.title.clone(),
		header: q.header.clone(),
		text: q.text.clone(),
		options: range.map(|i| (i, q.options[i].clone())).collect(),
		more,
		step: p.answers.len() + 1,
		steps: p.questions.len(),
	})
}

#[cfg(test)]
pub fn current() -> Option<View> {
	current_for(None)
}

/// fork: the oldest question that isn't from a local session (a project thread's decision).
pub fn external() -> Option<String> {
	QUEUE
		.lock()
		.unwrap()
		.iter()
		.find(|p| p.title.is_some())
		.map(|p| p.session_id.clone())
}

/// Pick option `index` of the shown question. Answers the call once every question has one.
pub fn choose_for(session: Option<&str>, index: usize) -> bool {
	let mut queue = QUEUE.lock().unwrap();
	let Some(at) = target(&queue, session) else {
		return false;
	};
	let p = &mut queue[at];
	let Some(label) = p
		.questions
		.get(p.answers.len())
		.and_then(|q| q.options.get(index))
		.cloned()
	else {
		return false;
	};
	p.answers.push(label);
	p.page = 0;
	let ok = if p.answers.len() == p.questions.len() {
		p.tx.send(Outcome::Answered(p.answers.clone())).is_ok()
	} else {
		true
	};
	drop(queue);
	changed();
	ok
}

#[cfg(test)]
pub fn choose(index: usize) -> bool {
	choose_for(None, index)
}

/// Show the next page of options.
pub fn more_for(session: Option<&str>) -> bool {
	let mut queue = QUEUE.lock().unwrap();
	let Some(at) = target(&queue, session) else {
		return false;
	};
	queue[at].page += 1;
	drop(queue);
	changed();
	true
}

/// Leave the question to the app. Returns its session.
pub fn pass_for(session: Option<&str>) -> Option<String> {
	let queue = QUEUE.lock().unwrap();
	let p = &queue[target(&queue, session)?];
	let _ = p.tx.send(Outcome::Pass);
	Some(p.session_id.clone())
}

/// The session moved on (answered elsewhere, stopped, …): let go of its questions.
pub fn release_session(session_id: &str) {
	for p in QUEUE
		.lock()
		.unwrap()
		.iter()
		.filter(|p| p.session_id == session_id)
	{
		let _ = p.tx.send(Outcome::Pass);
	}
}

pub fn pending_for(session_id: &str) -> bool {
	QUEUE
		.lock()
		.unwrap()
		.iter()
		.any(|p| p.session_id == session_id)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn input() -> Value {
		json!({ "questions": [
			{ "question": "Which DB?", "header": "Database", "multiSelect": false,
			  "options": [{ "label": "Postgres", "description": "x" }, { "label": "SQLite" }] },
			{ "question": "Which port?", "header": "Port",
			  "options": [{ "label": "80" }, { "label": "443" }, { "label": "8080" }, { "label": "3000" }] }
		] })
	}

	#[test]
	fn parses_and_skips_multiselect() {
		let qs = parse(&input()).unwrap();
		assert_eq!(qs.len(), 2);
		assert_eq!(qs[0].options, ["Postgres", "SQLite"]);
		assert_eq!(qs[1].header, "Port");
		let multi = json!({ "questions": [{ "question": "q", "multiSelect": true, "options": [{ "label": "a" }] }] });
		assert_eq!(parse(&multi), None);
		assert_eq!(parse(&json!({ "questions": [] })), None);
		assert_eq!(parse(&json!({})), None);
	}

	#[test]
	fn reply_fills_answers_and_keeps_input() {
		let qs = parse(&input()).unwrap();
		let r: Value = serde_json::from_str(&response(
			&input(),
			&qs,
			Some(&["SQLite".into(), "443".into()]),
		))
		.unwrap();
		let out = &r["hookSpecificOutput"];
		assert_eq!(out["hookEventName"], "PreToolUse");
		assert_eq!(out["permissionDecision"], "allow");
		assert_eq!(out["updatedInput"]["answers"]["Which DB?"], "SQLite");
		assert_eq!(out["updatedInput"]["answers"]["Which port?"], "443");
		assert_eq!(out["updatedInput"]["questions"], input()["questions"]);
		assert_eq!(response(&input(), &qs, Some(&["SQLite".into()])), "{}");
		assert_eq!(response(&input(), &qs, None), "{}");
	}

	#[test]
	fn paging() {
		assert_eq!(page_of(2, 0), (0..2, false));
		assert_eq!(page_of(3, 5), (0..3, false));
		assert_eq!(page_of(4, 0), (0..2, true));
		assert_eq!(page_of(4, 1), (2..4, true));
		assert_eq!(page_of(4, 2), (0..2, true), "wraps");
	}

	fn event(session: &str) -> HookEvent {
		HookEvent {
			hook_event_name: "PreToolUse".into(),
			session_id: session.into(),
			tool_name: Some("AskUserQuestion".into()),
			tool_input: Some(input()),
			..Default::default()
		}
	}

	fn wait_shown() {
		while current().is_none() {
			std::thread::sleep(Duration::from_millis(5));
		}
	}

	// One test drives the shared queue, so parallel tests can't interfere.
	#[test]
	fn hold_answer_step_by_step_and_pass() {
		VISIBLE.store(false, Ordering::Relaxed);
		assert_eq!(wait(&event("s0"), WAIT), "{}", "no deck: don't hold");
		VISIBLE.store(true, Ordering::Relaxed);

		let waiter = std::thread::spawn(|| wait(&event("s1"), WAIT));
		wait_shown();
		assert!(pending_for("s1"));
		let v = current().unwrap();
		assert_eq!((v.step, v.steps, v.more), (1, 2, false));
		assert_eq!(v.options, [(0, "Postgres".into()), (1, "SQLite".into())]);
		assert!(!choose(5), "no such option");
		assert!(choose(0));
		let v = current().unwrap();
		assert_eq!((v.step, v.text.as_str(), v.more), (2, "Which port?", true));
		assert_eq!(v.options, [(0, "80".into()), (1, "443".into())]);
		assert!(more_for(None));
		assert_eq!(current().unwrap().options[1], (3, "3000".into()));
		assert!(choose(3));
		let r: Value = serde_json::from_str(&waiter.join().unwrap()).unwrap();
		assert_eq!(
			r["hookSpecificOutput"]["updatedInput"]["answers"]["Which port?"],
			"3000"
		);
		assert!(current().is_none());

		let waiter = std::thread::spawn(|| wait(&event("s2"), WAIT));
		wait_shown();
		assert_eq!(pass_for(None).as_deref(), Some("s2"));
		assert_eq!(waiter.join().unwrap(), "{}");

		let waiter = std::thread::spawn(|| wait(&event("s3"), WAIT));
		wait_shown();
		release_session("s3");
		assert_eq!(waiter.join().unwrap(), "{}");
		assert!(!choose(0) && pass_for(None).is_none());

		assert_eq!(
			wait(&event("s4"), Duration::from_millis(20)),
			"{}",
			"timeout"
		);

		// A project decision: same keys, answer goes to the callback as an index.
		let (tx, rx) = mpsc::channel();
		let q = Question {
			text: "Ship it?".into(),
			header: String::new(),
			options: vec!["Yes".into(), "No".into()],
		};
		let send = tx.clone();
		assert!(ask_external(
			"cmsg_1".into(),
			"Explore a mod".into(),
			q.clone(),
			WAIT,
			Box::new(move |i| send.send(i).unwrap()),
		));
		assert!(
			!ask_external(
				"cmsg_1".into(),
				"x".into(),
				q.clone(),
				WAIT,
				Box::new(|_| {})
			),
			"one per thread"
		);
		let v = current().unwrap();
		assert_eq!(v.title.as_deref(), Some("Explore a mod"));
		assert!(choose(1));
		assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Some(1));
		while pending_for("cmsg_1") {
			std::thread::sleep(Duration::from_millis(5));
		}
		assert!(ask_external(
			"cmsg_2".into(),
			"t".into(),
			q,
			WAIT,
			Box::new(move |i| tx.send(i).unwrap()),
		));
		assert_eq!(pass_for(None).as_deref(), Some("cmsg_2"));
		assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), None);
	}
}
