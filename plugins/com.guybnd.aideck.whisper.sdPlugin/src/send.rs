//! Send / Redo button (deck UX v2, round button on the right). Tap = send what push-to-talk just
//! produced (Enter in the focused window, or skip the deck's 2 s wait for a session). Hold = say
//! it again: what was typed is erased (or the session's waiting text cancelled) and a new
//! recording starts with the same key's settings; release types/sends it as usual.

use std::time::{Duration, Instant};

/// Held this long = redo instead of send.
pub const HOLD: Duration = Duration::from_millis(400);
/// Typed text older than this isn't erased by a redo (you've probably moved on).
pub const ERASE_WITHIN: Duration = Duration::from_secs(120);

/// What the last push-to-talk did, for Send / Redo.
#[derive(Clone)]
pub struct Last<S> {
	/// The talk key's settings (model, mic, target…), reused by a redo.
	pub settings: S,
	/// UTF-16 units typed into the focused window and not yet sent (0: none / already sent).
	pub typed: usize,
	/// The text went to a Claude session through the deck instead.
	pub to_claude: bool,
	pub at: Instant,
}

impl<S> Last<S> {
	/// Backspaces a redo should press now.
	pub fn erase(&self, now: Instant) -> usize {
		if now.saturating_duration_since(self.at) < ERASE_WITHIN {
			self.typed
		} else {
			0
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn erase_only_recent_unsent_text() {
		let now = Instant::now();
		let last = Last {
			settings: (),
			typed: 12,
			to_claude: false,
			at: now,
		};
		assert_eq!(last.erase(now + Duration::from_secs(5)), 12);
		assert_eq!(last.erase(now + ERASE_WITHIN), 0);
		let sent = Last { typed: 0, ..last };
		assert_eq!(sent.erase(now), 0);
	}
}
