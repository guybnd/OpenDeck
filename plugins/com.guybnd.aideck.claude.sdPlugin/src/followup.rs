//! Quick wins: queued follow-up. Talk to a session that's busy and the text waits on its tile
//! instead of being typed into a running turn; it's sent the moment Claude stops (Stop hook).
//! A knob turn (or the action row's "Unqueue") drops it. Pure state; delivery is in main.rs.

use std::sync::Mutex;
use std::time::Duration;

use crate::sessions::State;

/// Before typing a queued follow-up, wait until you've stopped typing for this long (it steals
/// focus to the Claude app), but never longer than [`MAX_HOLD`].
pub const QUIET: Duration = Duration::from_millis(1500);
pub const MAX_HOLD: Duration = Duration::from_secs(60);

static QUEUED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Talk to a session in this state: queue it rather than send now.
pub fn should_queue(state: Option<State>) -> bool {
	state == Some(State::Working)
}

/// A finished turn in this state lets queued text go.
pub fn ready(state: Option<State>) -> bool {
	matches!(state, Some(State::Done | State::Idle))
}

/// Queue text for a session. A second follow-up joins the first on a new line.
pub fn queue(session: &str, text: &str) {
	let text = text.trim();
	if text.is_empty() {
		return;
	}
	let mut q = QUEUED.lock().unwrap();
	match q.iter_mut().find(|(s, _)| s == session) {
		Some((_, t)) => {
			t.push('\n');
			t.push_str(text);
		}
		None => q.push((session.to_owned(), text.to_owned())),
	}
}

pub fn queued_for(session: &str) -> Option<String> {
	QUEUED
		.lock()
		.unwrap()
		.iter()
		.find(|(s, _)| s == session)
		.map(|(_, t)| t.clone())
}

/// Drop a session's queued text. True if there was one.
pub fn cancel(session: &str) -> bool {
	let mut q = QUEUED.lock().unwrap();
	let before = q.len();
	q.retain(|(s, _)| s != session);
	q.len() != before
}

/// Take a session's queued text to send it.
pub fn take(session: &str) -> Option<String> {
	let mut q = QUEUED.lock().unwrap();
	let at = q.iter().position(|(s, _)| s == session)?;
	Some(q.remove(at).1)
}

/// Forget follow-ups for sessions that are gone.
pub fn retain(alive: &dyn Fn(&str) -> bool) {
	QUEUED.lock().unwrap().retain(|(s, _)| alive(s));
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn queue_take_cancel() {
		assert!(should_queue(Some(State::Working)));
		assert!(!should_queue(Some(State::Done)) && !should_queue(None));
		assert!(ready(Some(State::Done)) && ready(Some(State::Idle)));
		assert!(!ready(Some(State::Waiting)) && !ready(Some(State::Working)));

		queue("fq-a", " then run the benchmark ");
		queue("fq-a", "and push");
		queue("fq-b", "  ");
		assert_eq!(
			queued_for("fq-a").as_deref(),
			Some("then run the benchmark\nand push")
		);
		assert_eq!(queued_for("fq-b"), None, "empty text isn't queued");
		assert_eq!(
			take("fq-a").as_deref(),
			Some("then run the benchmark\nand push")
		);
		assert_eq!(take("fq-a"), None);
		queue("fq-c", "x");
		assert!(cancel("fq-c") && !cancel("fq-c"));
		queue("fq-d", "y");
		retain(&|s| s != "fq-d");
		assert_eq!(queued_for("fq-d"), None);
	}
}
