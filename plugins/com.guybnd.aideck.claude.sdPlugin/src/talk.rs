//! Deck UX v2 "Talk to the selected session": the push-to-talk plugin reports what it's doing
//! (listening, transcribing, the text) to `POST /claude/talk`. While the AI Dock home page is on
//! the deck we take over: the strip shows the transcript, and after [`SEND_DELAY`] we open the
//! selected session and send it, unless you cancel (Cancel key or any knob turn). When the home
//! page isn't showing we decline and push-to-talk types into the focused window as before.
//!
//! The request carries a token from a file only local programs can read, on top of the server's
//! refusal of browser requests, so a web page can't type into Claude.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

pub const PATH: &str = "/claude/talk";
pub const SEND_DELAY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
	Listening,
	Transcribing,
	/// Text ready; sent at `at` unless cancelled.
	Pending {
		text: String,
		at: Instant,
	},
	/// You cancelled; whatever text arrives is dropped.
	Cancelled,
	/// `here` talk: typed into the focused window; shown until `until`.
	Typed {
		text: String,
		until: Instant,
	},
}

/// How long a `here` transcript stays on the strip.
pub const TYPED_SHOWN: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
	pub phase: Phase,
	/// Session it goes to (picked when you started talking).
	pub session: Option<String>,
	/// Shown only: push-to-talk types into the focused window itself.
	pub here: bool,
	/// Mic level while listening, 0..=1000 (meter on the strip).
	pub level: u16,
	/// Bumped on every change, so a delayed send knows it's still current.
	pub serial: u64,
	/// fork: the microphone push-to-talk opened, and whether Windows has it muted.
	pub mic: Mic,
	/// fork: any sound above [`QUIET_LEVEL`] since listening started.
	pub heard: bool,
	/// fork: when this talk started (listening).
	pub since: Instant,
}

/// fork: the microphone push-to-talk records from, for the live view.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Mic {
	/// Windows name, e.g. "Microphone (Maono Fairy)"; empty = not reported.
	pub name: String,
	/// Muted in Windows (None = unknown).
	pub muted: Option<bool>,
}

/// Levels below this (0..=1000) count as silence.
pub const QUIET_LEVEL: u16 = 60;
/// Listening this long with nothing above [`QUIET_LEVEL`] = "no sound" on the strip.
pub const QUIET_AFTER: Duration = Duration::from_millis(1500);

/// The mic's short name: "Microphone (Maono Fairy)" -> "Maono Fairy".
pub fn short_mic(name: &str) -> String {
	let n = name.trim();
	n.strip_suffix(')')
		.and_then(|n| n.split_once(" (").map(|(_, inner)| inner.to_owned()))
		.filter(|inner| !inner.is_empty())
		.unwrap_or_else(|| n.to_owned())
}

/// Still listening and nothing heard for [`QUIET_AFTER`].
pub fn quiet(talk: &Talk, now: Instant) -> bool {
	talk.phase == Phase::Listening
		&& !talk.heard
		&& now.saturating_duration_since(talk.since) >= QUIET_AFTER
}

/// Record the mic for the talk that's listening (name from push-to-talk, mute from Windows).
pub fn set_mic(name: &str, muted: Option<bool>) {
	if let Some(t) = TALK.lock().unwrap().as_mut()
		&& t.phase == Phase::Listening
	{
		t.mic = Mic {
			name: name.trim().to_owned(),
			muted,
		};
	}
}

static TALK: Mutex<Option<Talk>> = Mutex::new(None);

pub fn current() -> Option<Talk> {
	TALK.lock().unwrap().clone()
}

#[derive(Deserialize)]
pub struct Message {
	#[serde(default)]
	pub token: String,
	pub state: String,
	#[serde(default)]
	pub text: String,
	/// Push-to-talk types this itself (Send to: focused window); we only show it.
	#[serde(default)]
	pub here: bool,
}

/// What the caller should do after [`update`].
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
	/// Declined: push-to-talk handles it itself.
	Declined,
	/// Taken; nothing more to do.
	Taken,
	/// Taken; send `serial`'s text after [`SEND_DELAY`].
	SendLater(u64),
	/// Taken; send the waiting text now (push-to-talk's Send button).
	SendNow,
	/// Shown on the deck; push-to-talk still types it (a `here` message). Redraw at the instant.
	Shown(Option<Instant>),
}

/// A `here` message: show what push-to-talk is doing while the home page is on the deck.
fn update_here(
	talk: &mut Option<Talk>,
	msg: &Message,
	home: bool,
	serial: u64,
	now: Instant,
) -> Outcome {
	if msg.state == "listening" && !home {
		*talk = None;
		return Outcome::Declined;
	}
	let phase = match msg.state.as_str() {
		"listening" => Phase::Listening,
		"transcribing" => Phase::Transcribing,
		"text" if !msg.text.trim().is_empty() => Phase::Typed {
			text: msg.text.trim().to_owned(),
			until: now + TYPED_SHOWN,
		},
		_ => {
			if talk.as_ref().is_some_and(|t| t.here) {
				*talk = None;
			}
			return Outcome::Shown(None);
		}
	};
	if msg.state != "listening" && !talk.as_ref().is_some_and(|t| t.here) {
		return Outcome::Declined;
	}
	let until = match &phase {
		Phase::Typed { until, .. } => Some(*until),
		_ => None,
	};
	*talk = Some(Talk {
		phase,
		session: None,
		here: true,
		level: 0,
		serial,
		mic: Mic::default(),
		heard: false,
		since: now,
	});
	Outcome::Shown(until)
}

/// Drop a `here` transcript whose time on the strip is up. True if it went.
pub fn expire(now: Instant) -> bool {
	let mut talk = TALK.lock().unwrap();
	if matches!(talk.as_ref().map(|t| &t.phase), Some(Phase::Typed { until, .. }) if now >= *until)
	{
		*talk = None;
		true
	} else {
		false
	}
}

/// Apply a message. `home`: the home page is on the deck; `selected`: its selected session.
pub fn update(msg: &Message, home: bool, selected: Option<String>, now: Instant) -> Outcome {
	let mut talk = TALK.lock().unwrap();
	let serial = talk.as_ref().map_or(0, |t| t.serial) + 1;
	if msg.state == "level" {
		return match talk.as_mut() {
			Some(t) if t.phase == Phase::Listening => {
				let level = msg
					.text
					.trim()
					.parse::<f32>()
					.unwrap_or(0.0)
					.clamp(0.0, 1.0);
				t.level = (level * 1000.0).round() as u16;
				t.heard |= t.level >= QUIET_LEVEL;
				Outcome::Taken
			}
			_ => Outcome::Declined,
		};
	}
	if msg.here {
		return update_here(&mut talk, msg, home, serial, now);
	}
	// A shown `here` transcript gives way to anything else.
	if talk.as_ref().is_some_and(|t| t.here) {
		*talk = None;
	}
	match msg.state.as_str() {
		"listening" => {
			if !home {
				*talk = None;
				return Outcome::Declined;
			}
			*talk = Some(Talk {
				phase: Phase::Listening,
				session: selected,
				here: false,
				level: 0,
				serial,
				mic: Mic::default(),
				heard: false,
				since: now,
			});
			Outcome::Taken
		}
		"transcribing" => match talk.as_mut() {
			Some(t) if t.phase == Phase::Listening => {
				t.phase = Phase::Transcribing;
				t.serial = serial;
				Outcome::Taken
			}
			Some(t) if t.phase == Phase::Cancelled => Outcome::Taken,
			_ => Outcome::Declined,
		},
		"text" => match talk.take() {
			Some(t) if t.phase == Phase::Cancelled => Outcome::Taken,
			Some(_) if msg.text.trim().is_empty() => Outcome::Taken,
			Some(t) => {
				*talk = Some(Talk {
					phase: Phase::Pending {
						text: msg.text.trim().to_owned(),
						at: now + SEND_DELAY,
					},
					session: t.session,
					here: false,
					level: 0,
					serial,
					mic: t.mic,
					heard: t.heard,
					since: t.since,
				});
				Outcome::SendLater(serial)
			}
			None => Outcome::Declined,
		},
		"cancel" => {
			*talk = None;
			Outcome::Taken
		}
		// Send button: skip the wait. Nothing waiting: declined, push-to-talk presses Enter.
		"send" => match talk.as_ref().map(|t| &t.phase) {
			Some(Phase::Pending { .. }) => Outcome::SendNow,
			_ => Outcome::Declined,
		},
		_ => Outcome::Declined,
	}
}

/// Cancel from the deck. Returns true if there was something to cancel.
pub fn cancel() -> bool {
	let mut talk = TALK.lock().unwrap();
	match talk.as_mut() {
		Some(t) if matches!(t.phase, Phase::Listening | Phase::Transcribing) => {
			t.phase = Phase::Cancelled;
			t.serial += 1;
			true
		}
		Some(t) if matches!(t.phase, Phase::Pending { .. }) => {
			*talk = None;
			true
		}
		_ => false,
	}
}

/// Cancel only a transcript that's waiting to be sent (knob turns).
pub fn cancel_pending() -> bool {
	let mut talk = TALK.lock().unwrap();
	if matches!(talk.as_ref().map(|t| &t.phase), Some(Phase::Pending { .. })) {
		*talk = None;
		true
	} else {
		false
	}
}

/// Take the pending text if `serial` is still current (or `serial` is None: send now).
pub fn take_pending(serial: Option<u64>) -> Option<(String, Option<String>)> {
	let mut talk = TALK.lock().unwrap();
	match talk.as_ref() {
		Some(Talk {
			phase: Phase::Pending { text, .. },
			session,
			serial: s,
			..
		}) if serial.is_none_or(|want| want == *s) => {
			let out = (text.clone(), session.clone());
			*talk = None;
			Some(out)
		}
		_ => None,
	}
}

/// Seconds left before sending, rounded up, for the strip.
pub fn seconds_left(at: Instant, now: Instant) -> u64 {
	let left = at.saturating_duration_since(now);
	left.as_millis().div_ceil(1000) as u64
}

fn token_path() -> Option<PathBuf> {
	let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
	Some(PathBuf::from(base).join("aideck").join("talk-token"))
}

static TOKEN: Mutex<Option<String>> = Mutex::new(None);

/// Make a fresh token and write it where push-to-talk reads it. Called at start-up.
pub fn init_token() {
	use std::hash::{BuildHasher, Hasher};
	let mut token = String::new();
	for i in 0..4u64 {
		let mut h = std::collections::hash_map::RandomState::new().build_hasher();
		h.write_u64(i);
		h.write_u128(
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.map(|d| d.as_nanos())
				.unwrap_or(0),
		);
		h.write_u32(std::process::id());
		token.push_str(&format!("{:016x}", h.finish()));
	}
	if let Some(path) = token_path() {
		if let Some(dir) = path.parent() {
			let _ = std::fs::create_dir_all(dir);
		}
		if let Err(error) = std::fs::write(&path, &token) {
			log::warn!("talk token: {error}");
		}
	}
	*TOKEN.lock().unwrap() = Some(token);
}

pub fn token_ok(given: &str) -> bool {
	TOKEN
		.lock()
		.unwrap()
		.as_deref()
		.is_some_and(|t| !given.is_empty() && t == given)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn msg(state: &str, text: &str) -> Message {
		Message {
			token: String::new(),
			state: state.into(),
			text: text.into(),
			here: false,
		}
	}

	/// Tests that use the shared TALK state run one at a time (they raced under `cargo test`).
	static SHARED: std::sync::Mutex<()> = std::sync::Mutex::new(());

	fn shared() -> std::sync::MutexGuard<'static, ()> {
		SHARED.lock().unwrap_or_else(|e| e.into_inner())
	}

	#[test]
	fn mic_name_and_silence_for_the_live_view() {
		let _shared = shared();
		assert_eq!(short_mic("Microphone (Maono Fairy)"), "Maono Fairy");
		assert_eq!(
			short_mic("Microphone (4- USB Audio Device)"),
			"4- USB Audio Device"
		);
		assert_eq!(short_mic("Yeti"), "Yeti");
		assert_eq!(short_mic(""), "");
		let now = Instant::now();
		update(
			&msg("listening", "Microphone (Maono Fairy)"),
			true,
			None,
			now,
		);
		set_mic("Microphone (Maono Fairy)", Some(true));
		let t = current().unwrap();
		assert_eq!(t.mic.muted, Some(true));
		assert!(
			!quiet(&t, now + Duration::from_millis(500)),
			"too soon to say"
		);
		assert!(quiet(&t, now + QUIET_AFTER), "nothing heard");
		update(&msg("level", "0.3"), true, None, now);
		assert!(
			!quiet(&current().unwrap(), now + QUIET_AFTER),
			"heard something"
		);
		update(&msg("cancel", ""), true, None, now);
	}

	#[test]
	fn here_is_shown_not_taken() {
		let now = Instant::now();
		let mut t = None;
		let m = |state: &str, text: &str| Message {
			here: true,
			..msg(state, text)
		};
		assert_eq!(
			update_here(&mut t, &m("listening", ""), false, 1, now),
			Outcome::Declined
		);
		assert_eq!(
			update_here(&mut t, &m("listening", ""), true, 1, now),
			Outcome::Shown(None)
		);
		assert!(t.as_ref().unwrap().here);
		update_here(&mut t, &m("transcribing", ""), true, 2, now);
		assert_eq!(t.as_ref().unwrap().phase, Phase::Transcribing);
		assert_eq!(
			update_here(&mut t, &m("text", " hi "), true, 3, now),
			Outcome::Shown(Some(now + TYPED_SHOWN))
		);
		assert_eq!(
			t.as_ref().unwrap().phase,
			Phase::Typed {
				text: "hi".into(),
				until: now + TYPED_SHOWN
			}
		);
		update_here(&mut t, &m("cancel", ""), true, 4, now);
		assert_eq!(t, None);
		// Not started on the home page: later states aren't shown either.
		assert_eq!(
			update_here(&mut t, &m("text", "x"), true, 5, now),
			Outcome::Declined
		);
	}

	// One test walks the shared state through every path, so tests can't interfere.
	#[test]
	fn talk_flow() {
		let _shared = shared();
		let now = Instant::now();
		// Not on the home page: decline, push-to-talk types itself.
		assert_eq!(
			update(&msg("listening", ""), false, None, now),
			Outcome::Declined
		);
		assert_eq!(
			update(&msg("text", "hi"), false, None, now),
			Outcome::Declined
		);

		// Normal: listen, transcribe, text → send later; take it.
		assert_eq!(
			update(&msg("listening", ""), true, Some("s1".into()), now),
			Outcome::Taken
		);
		assert_eq!(
			update(&msg("transcribing", ""), true, None, now),
			Outcome::Taken
		);
		let Outcome::SendLater(serial) = update(&msg("text", " run tests "), true, None, now)
		else {
			panic!("expected SendLater");
		};
		match current().unwrap().phase {
			Phase::Pending { text, at } => {
				assert_eq!(text, "run tests");
				assert_eq!(seconds_left(at, now), 2);
				assert_eq!(seconds_left(at, now + Duration::from_millis(1500)), 1);
				assert_eq!(seconds_left(at, now + SEND_DELAY), 0);
			}
			p => panic!("{p:?}"),
		}
		assert_eq!(take_pending(Some(serial + 1)), None, "stale serial");
		assert_eq!(
			take_pending(Some(serial)),
			Some(("run tests".into(), Some("s1".into())))
		);
		assert_eq!(current(), None);

		// Cancel while listening: the text is swallowed, nothing sent.
		update(&msg("listening", ""), true, Some("s1".into()), now);
		assert!(cancel());
		assert_eq!(
			update(&msg("transcribing", ""), true, None, now),
			Outcome::Taken
		);
		assert_eq!(
			update(&msg("text", "oops"), true, None, now),
			Outcome::Taken
		);
		assert_eq!(current(), None);

		// Cancel while pending.
		update(&msg("listening", ""), true, None, now);
		update(&msg("text", "x"), true, None, now);
		assert!(cancel_pending());
		assert_eq!(take_pending(None), None);
		assert!(!cancel(), "nothing left");
		update(&msg("listening", ""), true, None, now);
		assert!(!cancel_pending(), "knobs don't cancel while you talk");
		assert!(cancel());
		update(&msg("cancel", ""), true, None, now);

		// Level: only while listening.
		update(&msg("listening", ""), true, None, now);
		assert_eq!(
			update(&msg("level", "0.42"), true, None, now),
			Outcome::Taken
		);
		assert_eq!(current().unwrap().level, 420);
		update(&msg("cancel", ""), true, None, now);
		assert_eq!(
			update(&msg("level", "0.5"), true, None, now),
			Outcome::Declined
		);

		// Send: only while a transcript waits.
		assert_eq!(update(&msg("send", ""), true, None, now), Outcome::Declined);
		update(&msg("listening", ""), true, Some("s2".into()), now);
		update(&msg("text", "go"), true, None, now);
		assert_eq!(update(&msg("send", ""), true, None, now), Outcome::SendNow);
		assert_eq!(take_pending(None), Some(("go".into(), Some("s2".into()))));

		// Empty transcript: taken, nothing pending.
		update(&msg("listening", ""), true, None, now);
		assert_eq!(update(&msg("text", "  "), true, None, now), Outcome::Taken);
		assert_eq!(current(), None);
	}

	#[test]
	fn tokens() {
		assert!(!token_ok("anything"), "no token yet");
		*TOKEN.lock().unwrap() = Some("abc".into());
		assert!(token_ok("abc"));
		assert!(!token_ok(""));
		assert!(!token_ok("abd"));
	}
}
