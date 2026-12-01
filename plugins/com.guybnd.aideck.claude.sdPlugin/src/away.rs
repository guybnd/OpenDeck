//! Quick wins: welcome back. After [`AWAY_AFTER`] with no keyboard/mouse input and no deck
//! presses, coming back shows "2 done · 1 needs you" on the home page and walks you through
//! those sessions one press at a time (Start, then Next opens each one in the app).
//! Pure state; wiring in main.rs.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::sessions::{Session, State};

pub const AWAY_AFTER: Duration = Duration::from_secs(10 * 60);
/// Idle shorter than this after being away = you're back.
pub const BACK_WITHIN: Duration = Duration::from_secs(30);
/// An untouched welcome goes away after this.
pub const TOUR_TTL: Duration = Duration::from_secs(15 * 60);

/// Tracks presence from idle time.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Presence {
	away_since: Option<Instant>,
}

impl Presence {
	pub const fn new() -> Self {
		Presence { away_since: None }
	}

	/// Feed the current idle time. Returns how long you were away when you just came back.
	pub fn observe(&mut self, idle: Duration, now: Instant) -> Option<Duration> {
		match self.away_since {
			None if idle >= AWAY_AFTER => {
				self.away_since = Some(now.checked_sub(idle).unwrap_or(now));
				None
			}
			Some(since) if idle < BACK_WITHIN => {
				self.away_since = None;
				let back_at = now.checked_sub(idle).unwrap_or(now);
				Some(back_at.saturating_duration_since(since))
			}
			_ => None,
		}
	}

	#[cfg(test)]
	pub fn is_away(&self) -> bool {
		self.away_since.is_some()
	}
}

/// The walk-through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tour {
	pub away: Duration,
	/// Sessions to visit, most urgent first (ids).
	pub items: Vec<String>,
	/// None = the "welcome back" summary; Some(i) = visiting item i.
	pub at: Option<usize>,
	pub touched: Instant,
}

static TOUR: Mutex<Option<Tour>> = Mutex::new(None);

/// What the strip shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
	Summary {
		away: Duration,
		waiting: usize,
		done: usize,
	},
	Visit {
		/// 1-based.
		step: usize,
		steps: usize,
		session: String,
		last: bool,
	},
}

/// Start a tour of the sessions that need you, if any. True if one started.
pub fn start(attention: &[&Session], away: Duration, now: Instant) -> bool {
	if attention.is_empty() {
		return false;
	}
	*TOUR.lock().unwrap() = Some(Tour {
		away,
		items: attention.iter().map(|s| s.id.clone()).collect(),
		at: None,
		touched: now,
	});
	true
}

pub fn end() -> bool {
	TOUR.lock().unwrap().take().is_some()
}

/// The tour as it stands, dropping sessions that are gone. None when there's nothing to show.
pub fn view(sessions: &[Session], now: Instant) -> Option<View> {
	let mut guard = TOUR.lock().unwrap();
	let tour = guard.as_mut()?;
	if now.saturating_duration_since(tour.touched) >= TOUR_TTL {
		*guard = None;
		return None;
	}
	let alive = |id: &String| sessions.iter().any(|s| &s.id == id);
	match tour.at {
		None => {
			tour.items.retain(alive);
			let state = |id: &String| sessions.iter().find(|s| &s.id == id).map(|s| s.state);
			let waiting = tour
				.items
				.iter()
				.filter(|i| state(i) == Some(State::Waiting))
				.count();
			let done = tour
				.items
				.iter()
				.filter(|i| state(i) == Some(State::Done))
				.count();
			if waiting + done == 0 {
				*guard = None;
				return None;
			}
			Some(View::Summary {
				away: tour.away,
				waiting,
				done,
			})
		}
		Some(i) => {
			let steps = tour.items.len();
			let session = tour.items.get(i)?.clone();
			Some(View::Visit {
				step: i + 1,
				steps,
				session,
				last: i + 1 >= steps,
			})
		}
	}
}

/// Start / Next: move to the next session and return it to open. None = the tour is over.
pub fn advance(sessions: &[Session], now: Instant) -> Option<String> {
	let mut guard = TOUR.lock().unwrap();
	let tour = guard.as_mut()?;
	tour.touched = now;
	let mut next = tour.at.map_or(0, |i| i + 1);
	// Skip sessions that ended meanwhile.
	while let Some(id) = tour.items.get(next) {
		if sessions.iter().any(|s| &s.id == id) {
			tour.at = Some(next);
			return Some(id.clone());
		}
		next += 1;
	}
	*guard = None;
	None
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::sessions::{HookEvent, Store};

	const MIN: Duration = Duration::from_secs(60);

	#[test]
	fn presence() {
		let t = Instant::now() + 60 * MIN;
		let mut p = Presence::default();
		assert_eq!(p.observe(MIN, t), None);
		assert!(!p.is_away());
		assert_eq!(p.observe(AWAY_AFTER, t), None);
		assert!(p.is_away());
		assert_eq!(p.observe(20 * MIN, t + 10 * MIN), None, "still away");
		// Back: you touched something 5 s ago, after 30 min away in total.
		let back = p.observe(Duration::from_secs(5), t + 20 * MIN);
		assert_eq!(back, Some(30 * MIN - Duration::from_secs(5)));
		assert!(!p.is_away());
		assert_eq!(p.observe(Duration::ZERO, t + 21 * MIN), None);
	}

	fn store() -> Store {
		let mut s = Store::default();
		let now = Instant::now();
		for (name, id) in [
			("Stop", "done"),
			("UserPromptSubmit", "busy"),
			("PermissionRequest", "wait"),
		] {
			s.apply(
				&HookEvent {
					hook_event_name: name.into(),
					session_id: id.into(),
					..Default::default()
				},
				now,
			);
		}
		s
	}

	// One test walks the shared tour, so tests can't interfere.
	#[test]
	fn tour() {
		let now = Instant::now();
		let s = store();
		assert!(!start(&[], MIN, now));
		assert_eq!(view(s.sessions(), now), None);
		let attention = crate::sessions::needing_attention(s.sessions());
		assert!(start(&attention, 42 * MIN, now));
		assert_eq!(
			view(s.sessions(), now),
			Some(View::Summary {
				away: 42 * MIN,
				waiting: 1,
				done: 1
			})
		);
		assert_eq!(advance(s.sessions(), now).as_deref(), Some("wait"));
		assert_eq!(
			view(s.sessions(), now),
			Some(View::Visit {
				step: 1,
				steps: 2,
				session: "wait".into(),
				last: false
			})
		);
		// "done" ended meanwhile: Next finishes the tour.
		let gone: Vec<Session> = s
			.sessions()
			.iter()
			.filter(|x| x.id != "done")
			.cloned()
			.collect();
		assert_eq!(advance(&gone, now), None);
		assert_eq!(view(s.sessions(), now), None);

		// Untouched tours expire; end() clears.
		start(&attention, MIN, now);
		assert_eq!(view(s.sessions(), now + TOUR_TTL), None);
		start(&attention, MIN, now);
		assert!(end() && !end());
	}
}
