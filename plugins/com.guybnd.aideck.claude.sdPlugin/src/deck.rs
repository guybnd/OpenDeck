//! F10: what Claude put on the deck through the MCP server: a message, or a question with
//! answer keys. A question is held (on its own server thread) until a key is pressed or
//! [`ASK_WAIT`] passes.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// How long a question waits for a key press.
pub const ASK_WAIT: Duration = Duration::from_secs(5 * 60);
/// The old fixed length of a message (tests; the notification settings set it now).
#[cfg(test)]
const MESSAGE_TTL: Duration = Duration::from_secs(10 * 60);
pub const MAX_OPTIONS: usize = 3;

struct Question {
	id: u64,
	text: String,
	options: Vec<String>,
	tx: mpsc::Sender<usize>,
}

static QUESTIONS: Mutex<Vec<Question>> = Mutex::new(Vec::new());
/// Text, when it went up, how long it stays (None = until dismissed).
static MESSAGE: Mutex<Option<(String, Instant, Option<Duration>)>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Set by the plugin when at least one Answer key is on screen.
pub static ANSWER_KEYS_VISIBLE: AtomicBool = AtomicBool::new(false);
/// Called whenever what's shown changes (the plugin redraws keys).
pub static ON_CHANGE: OnceLock<fn()> = OnceLock::new();

fn changed() {
	if let Some(f) = ON_CHANGE.get() {
		f();
	}
}

/// What the deck shows for Claude right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
	Question { text: String, options: Vec<String> },
	Message(String),
}

/// The oldest question, else a fresh message.
pub fn shown(now: Instant) -> Option<Shown> {
	if let Some(q) = QUESTIONS.lock().unwrap().first() {
		return Some(Shown::Question {
			text: q.text.clone(),
			options: q.options.clone(),
		});
	}
	let mut message = MESSAGE.lock().unwrap();
	match &*message {
		Some((text, at, ttl)) if ttl.is_none_or(|t| now.saturating_duration_since(*at) < t) => {
			Some(Shown::Message(text.clone()))
		}
		Some(_) => {
			*message = None;
			None
		}
		None => None,
	}
}

/// Put a message up for `ttl` (None = until dismissed). fork: length from the notification settings.
pub fn notify_for(text: &str, ttl: Option<Duration>) {
	*MESSAGE.lock().unwrap() = Some((text.trim().to_owned(), Instant::now(), ttl));
	changed();
}

/// Clear the message. Returns true if there was one.
pub fn dismiss() -> bool {
	let had = MESSAGE.lock().unwrap().take().is_some();
	if had {
		changed();
	}
	had
}

/// Blocking: show a question until answered. Ok(None) = nobody answered in time.
pub fn ask(text: &str, options: &[String], wait: Duration) -> Result<Option<String>, String> {
	let options: Vec<String> = options
		.iter()
		.map(|o| o.trim().to_owned())
		.filter(|o| !o.is_empty())
		.collect();
	if text.trim().is_empty() || options.is_empty() || options.len() > MAX_OPTIONS {
		return Err(format!(
			"Give a question and 1 to {MAX_OPTIONS} non-empty options."
		));
	}
	if !ANSWER_KEYS_VISIBLE.load(Ordering::Relaxed) {
		return Err("No Answer keys are on the deck; ask in chat instead.".to_owned());
	}
	let (tx, rx) = mpsc::channel();
	let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
	QUESTIONS.lock().unwrap().push(Question {
		id,
		text: text.trim().to_owned(),
		options: options.clone(),
		tx,
	});
	changed();
	let picked = rx.recv_timeout(wait).ok();
	QUESTIONS.lock().unwrap().retain(|q| q.id != id);
	changed();
	Ok(picked.and_then(|i| options.get(i).cloned()))
}

/// Answer the oldest question with option `index`. Returns false if there's nothing to answer.
pub fn answer(index: usize) -> bool {
	let questions = QUESTIONS.lock().unwrap();
	match questions.first() {
		Some(q) if index < q.options.len() => q.tx.send(index).is_ok(),
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// One test drives the shared state end to end, so parallel tests can't interfere.
	#[test]
	fn messages_questions_and_answers() {
		let now = Instant::now();
		ANSWER_KEYS_VISIBLE.store(false, Ordering::Relaxed);
		assert!(
			ask("Ship it?", &["Yes".into()], ASK_WAIT).is_err(),
			"no keys"
		);
		ANSWER_KEYS_VISIBLE.store(true, Ordering::Relaxed);
		assert!(ask(" ", &["Yes".into()], ASK_WAIT).is_err());
		assert!(ask("Q", &[], ASK_WAIT).is_err());
		assert!(ask("Q", &vec!["x".to_owned(); 4], ASK_WAIT).is_err());

		notify_for("Build done", Some(MESSAGE_TTL));
		assert_eq!(shown(now), Some(Shown::Message("Build done".into())));
		assert_eq!(shown(Instant::now() + MESSAGE_TTL), None, "messages expire");
		notify_for("forever", None);
		assert_eq!(
			shown(Instant::now() + MESSAGE_TTL * 100),
			Some(Shown::Message("forever".into()))
		);
		notify_for("short", Some(Duration::from_secs(5)));
		assert_eq!(shown(Instant::now() + Duration::from_secs(6)), None);
		notify_for("again", Some(MESSAGE_TTL));
		assert!(dismiss());
		assert!(!dismiss());

		let waiter =
			std::thread::spawn(|| ask("Merge PR?", &["Yes".into(), " No ".into()], ASK_WAIT));
		while !matches!(shown(Instant::now()), Some(Shown::Question { .. })) {
			std::thread::sleep(Duration::from_millis(5));
		}
		assert_eq!(
			shown(Instant::now()),
			Some(Shown::Question {
				text: "Merge PR?".into(),
				options: vec!["Yes".into(), "No".into()]
			})
		);
		assert!(!answer(2), "no third option");
		assert!(answer(1));
		assert_eq!(waiter.join().unwrap(), Ok(Some("No".into())));
		assert_eq!(shown(Instant::now()), None);

		assert_eq!(
			ask("Q", &["a".into()], Duration::from_millis(10)),
			Ok(None),
			"timeout"
		);
	}
}
