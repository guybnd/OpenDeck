//! Deck UX v2, layout "Context": the "AI Dock" home page. Top row = the most urgent sessions,
//! second row = the three things you'd do next for the selected one, round buttons Home / Talk /
//! Next. When Claude needs a decision (a permission prompt, a `deck_ask` question) the page turns
//! into a takeover: the top row reads as one wide strip, the action row holds the answers.
//! Pure logic here; drawing is in `render_home.rs`, wiring in `main.rs`.

use std::time::{Duration, Instant};

use crate::sessions::{Session, State, menu_order};

/// Profile OpenDeck builds for this layout (src-tauri/src/fork/deck_home.rs).
pub const PROFILE: &str = "AI Dock";
/// Recent projects page.
pub const LAUNCHPAD: &str = "AI Dock Launchpad";

/// After you pick a session (knob, Next, a tile), the selection stays put this long. After that
/// it follows whoever is most urgent, so the deck comes to you.
pub const STICKY: Duration = Duration::from_secs(60);

/// Order on the home page: needs you, done, working, idle.
pub fn order(sessions: &[Session]) -> Vec<&Session> {
	menu_order(sessions)
}

/// Which session is selected: your pick while it's fresh and still exists, else the most urgent.
pub fn effective_selection<'a>(
	sessions: &'a [Session],
	picked: Option<(&str, Instant)>,
	now: Instant,
) -> Option<&'a Session> {
	let ordered = order(sessions);
	let fresh = picked.filter(|(_, at)| now.saturating_duration_since(*at) < STICKY);
	fresh
		.and_then(|(id, _)| ordered.iter().copied().find(|s| s.id == id))
		.or_else(|| ordered.first().copied())
}

/// First index shown on `slots` keys so that `selected` (index in [`order`]) is visible.
pub fn window_start(selected: Option<usize>, slots: usize, total: usize) -> usize {
	if slots == 0 || total <= slots {
		return 0;
	}
	match selected {
		Some(i) if i >= slots => (i + 1 - slots).min(total - slots),
		_ => 0,
	}
}

/// Next ▸: the next session that needs you after `current` (wrapping), else the next one at all.
pub fn next_after(sessions: &[Session], current: Option<&str>) -> Option<String> {
	let ordered = order(sessions);
	if ordered.is_empty() {
		return None;
	}
	let needy: Vec<&Session> = ordered
		.iter()
		.copied()
		.filter(|s| matches!(s.state, State::Waiting | State::Done))
		.collect();
	let pool = if needy.is_empty() { &ordered } else { &needy };
	let at = current.and_then(|id| pool.iter().position(|s| s.id == id));
	let next = match at {
		Some(i) => (i + 1) % pool.len(),
		None => 0,
	};
	Some(pool[next].id.clone())
}

/// How risky a permission prompt is, for its colour on the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
	/// Reads files or the web.
	Read,
	/// Changes files.
	Edit,
	/// Runs a command.
	Shell,
	/// A command that deletes, force-pushes, resets or similar.
	Destructive,
	/// Anything else (MCP tools, …).
	Tool,
}

pub fn risk(tool: &str, detail: &str) -> Risk {
	match tool {
		"Read" | "Glob" | "Grep" | "WebFetch" | "WebSearch" | "LS" | "NotebookRead" => Risk::Read,
		"Edit" | "Write" | "MultiEdit" | "NotebookEdit" => Risk::Edit,
		"Bash" | "PowerShell" => {
			let cmd = detail.to_lowercase();
			const DANGER: [&str; 14] = [
				"rm -r",
				"rm -f",
				"rmdir",
				"remove-item",
				"del ",
				"git push --force",
				"git push -f",
				"--force-with-lease",
				"git reset --hard",
				"git clean",
				"drop table",
				"format ",
				"shutdown",
				"stop-computer",
			];
			if DANGER.iter().any(|d| cmd.contains(d)) {
				Risk::Destructive
			} else {
				Risk::Shell
			}
		}
		_ => Risk::Tool,
	}
}

pub fn risk_label(risk: Risk) -> &'static str {
	match risk {
		Risk::Read => "read",
		Risk::Edit => "edit",
		Risk::Shell => "shell",
		Risk::Destructive => "destructive",
		Risk::Tool => "tool",
	}
}

/// What the whole page is showing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Takeover {
	/// Normal: session tiles + context actions.
	None,
	/// A permission prompt is held for the deck (the oldest one).
	Approval {
		session: String,
		tool: String,
		detail: String,
		risk: Risk,
		queued: usize,
	},
	/// Claude asked through `deck_ask`.
	Question { text: String, options: Vec<String> },
	/// Quick wins: Claude's own multiple-choice question (AskUserQuestion), see questions.rs.
	Choice {
		header: String,
		text: String,
		/// (option index, label) on the action row.
		options: Vec<(usize, String)>,
		more: bool,
		step: usize,
		steps: usize,
	},
	/// Quick wins: welcome back after being away (away.rs).
	Welcome(crate::away::View),
	/// Claude said something through `deck_notify`.
	Message(String),
	/// You're talking (push-to-talk): to the selected session, or (`here`) into the focused
	/// window, which the deck only shows.
	Talk {
		phase: TalkView,
		text: String,
		here: bool,
		/// Mic level 0..=1000 while listening.
		level: u16,
		/// The session is busy: the text will be queued until it stops (followup.rs).
		queues: bool,
		/// fork: the mic's short name ("" = not known), muted in Windows, and nothing heard yet.
		mic: String,
		muted: bool,
		quiet: bool,
	},
}

/// Talk takeover phases, as shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TalkView {
	Listening,
	Transcribing,
	/// Sending in n seconds.
	Sending(u64),
	/// Typed into the focused window (shown briefly).
	Typed,
}

/// One key on the action row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
	/// Open the selected session in the app.
	Open,
	/// Open it and mark it seen.
	Review,
	/// Mark it seen without opening.
	Ack,
	/// Select the next session that needs you.
	Next,
	/// Esc in the selected session.
	Stop,
	/// Type "Yes, go ahead" into it and send.
	GoAhead,
	/// Recent projects page.
	Launchpad,
	/// Bring the Claude app forward.
	OpenApp,
	Allow,
	Always,
	Deny,
	/// Answer option n of Claude's question.
	Answer(usize, String),
	/// Clear Claude's message.
	Dismiss,
	/// Talk: send the transcript now / drop it / put it in the composer without sending.
	SendNow,
	Cancel,
	Edit,
	/// Quick wins: pick option n of Claude's question (AskUserQuestion).
	Choose(usize, String),
	/// Next page of its options.
	More,
	/// Leave the question to the Claude app.
	InApp,
	/// Drop the follow-up queued for the selected session.
	Unqueue,
	/// Welcome back: Start / Next / Finish (the label).
	TourGo(String),
	/// End the walk-through.
	TourEnd,
	/// fork: project view. Open the project's chat (cloud) ...
	Chat,
	/// ... or its folder (local).
	Folder,
	/// Answer the framed item's question / decision on the deck.
	Reply,
	/// Done with the framed item: off the deck (and resolved in the app, for threads).
	Resolve,
	/// The latest thing waiting in another project (drawn as that project's ping key).
	Ping,
	/// Nothing on this key.
	Blank,
}

/// The quick reply behind [`Act::GoAhead`].
pub const GO_AHEAD: &str = "Yes, go ahead.";

/// The action row for this moment.
/// `queued`: the selected session has a follow-up waiting.
pub fn actions(takeover: &Takeover, selected: Option<&Session>, queued: bool) -> [Act; 3] {
	match takeover {
		Takeover::Choice { options, more, .. } => {
			let mut row: Vec<Act> = options
				.iter()
				.map(|(i, label)| Act::Choose(*i, label.clone()))
				.collect();
			row.truncate(if *more { 2 } else { 3 });
			if *more {
				row.push(Act::More);
			} else if row.len() < 3 {
				row.push(Act::InApp);
			}
			row.resize(3, Act::Blank);
			[row[0].clone(), row[1].clone(), row[2].clone()]
		}
		Takeover::Welcome(crate::away::View::Summary { .. }) => {
			[Act::TourGo("Start".into()), Act::TourEnd, Act::Blank]
		}
		Takeover::Welcome(crate::away::View::Visit { last, .. }) => [
			Act::TourGo(if *last { "Finish" } else { "Next" }.into()),
			Act::Open,
			Act::TourEnd,
		],
		Takeover::Approval { .. } => [Act::Allow, Act::Always, Act::Deny],
		Takeover::Question { options, .. } => {
			let opt = |i: usize| {
				options
					.get(i)
					.map(|o| Act::Answer(i, o.clone()))
					.unwrap_or(Act::Blank)
			};
			[opt(0), opt(1), opt(2)]
		}
		Takeover::Message(_) => [Act::Dismiss, Act::Open, Act::Next],
		Takeover::Talk {
			phase: TalkView::Sending(_),
			..
		} => [Act::SendNow, Act::Cancel, Act::Edit],
		// Typing into the focused window: nothing on the deck can stop it.
		Takeover::Talk { here: true, .. } => [Act::Blank, Act::Blank, Act::Blank],
		Takeover::Talk { .. } => [Act::Blank, Act::Cancel, Act::Blank],
		Takeover::None => match selected.map(|s| s.state) {
			None => [Act::Launchpad, Act::OpenApp, Act::Blank],
			Some(State::Waiting) => [Act::Open, Act::GoAhead, Act::Stop],
			Some(State::Working) if queued => [Act::Stop, Act::Open, Act::Unqueue],
			Some(State::Working) => [Act::Stop, Act::Open, Act::Launchpad],
			Some(State::Done) => [Act::Review, Act::Ack, Act::Next],
			Some(State::Idle) => [Act::Open, Act::Launchpad, Act::Next],
		},
	}
}

/// Two-letter project mark for a tile: initials of the words, else the first two letters.
pub fn monogram(name: &str) -> String {
	let words: Vec<&str> = name
		.split(|c: char| !c.is_alphanumeric())
		.filter(|w| !w.is_empty())
		.collect();
	let mark: String = if words.len() >= 2 {
		words
			.iter()
			.take(2)
			.filter_map(|w| w.chars().next())
			.collect()
	} else {
		words
			.first()
			.map(|w| w.chars().take(2).collect())
			.unwrap_or_default()
	};
	if mark.is_empty() {
		"CC".to_owned()
	} else {
		mark.to_uppercase()
	}
}

/// "Needs you" chime: only when a session newly starts waiting, at most once per `gap`.
pub fn should_chime(
	before: Option<State>,
	after: Option<State>,
	last: Option<Instant>,
	now: Instant,
	gap: Duration,
) -> bool {
	after == Some(State::Waiting)
		&& before != Some(State::Waiting)
		&& last.is_none_or(|l| now.saturating_duration_since(l) >= gap)
}

/// Knob feedback shown briefly over the action row when you turn or press a knob.
#[derive(Clone, Debug, PartialEq)]
pub struct Hud {
	/// Small label, e.g. "VOLUME" or "SESSION 3/5".
	pub title: String,
	/// Big text, e.g. "42%" or the session's name.
	pub value: String,
	/// 0..=1 for a level bar (volume, mic).
	pub level: Option<f32>,
	/// One whole unit per key (small label, big text) instead of title/value spread over the
	/// keys, e.g. browsing: ("Session", "4/22") | ("", "Relay") | ("", "● Open").
	pub units: Vec<(String, String)>,
}

/// How long knob feedback stays up.
pub const HUD_TIME: std::time::Duration = std::time::Duration::from_millis(1500);

impl Hud {
	pub fn new(title: impl Into<String>, value: impl Into<String>) -> Self {
		Hud {
			title: title.into(),
			value: value.into(),
			level: None,
			units: Vec::new(),
		}
	}

	/// Volume/mic level ("42%" plus a bar), or "Muted".
	pub fn level(title: &str, level: f32, muted: bool) -> Self {
		let level = level.clamp(0.0, 1.0);
		Hud {
			title: title.to_owned(),
			value: if muted {
				"Muted".to_owned()
			} else {
				format!("{}%", (level * 100.0).round() as u32)
			},
			level: Some(if muted { 0.0 } else { level }),
			units: Vec::new(),
		}
	}
}

/// Knob feedback may cover the action row only when that row isn't answering something.
pub fn hud_allowed(takeover: &Takeover) -> bool {
	matches!(takeover, Takeover::None | Takeover::Message(_))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::sessions::{HookEvent, Store};

	fn store(events: &[(&str, &str)]) -> Store {
		let mut s = Store::default();
		let now = Instant::now();
		for (name, id) in events {
			s.apply(
				&HookEvent {
					hook_event_name: (*name).into(),
					session_id: (*id).into(),
					cwd: format!("E:\\Git\\{id}"),
					notification_type: (*name == "Notification")
						.then(|| "permission_prompt".into()),
					..Default::default()
				},
				now,
			);
		}
		s
	}

	fn ids(v: &[&Session]) -> Vec<String> {
		v.iter().map(|s| s.id.clone()).collect()
	}

	#[test]
	fn order_is_urgency() {
		let s = store(&[
			("SessionStart", "idle"),
			("UserPromptSubmit", "busy"),
			("Stop", "done"),
			("Notification", "wait"),
		]);
		assert_eq!(ids(&order(s.sessions())), ["wait", "done", "busy", "idle"]);
	}

	#[test]
	fn selection_follows_urgency_unless_picked_recently() {
		let s = store(&[("UserPromptSubmit", "busy"), ("Notification", "wait")]);
		let now = Instant::now();
		assert_eq!(
			effective_selection(s.sessions(), None, now).unwrap().id,
			"wait"
		);
		assert_eq!(
			effective_selection(s.sessions(), Some(("busy", now)), now)
				.unwrap()
				.id,
			"busy"
		);
		assert_eq!(
			effective_selection(s.sessions(), Some(("busy", now)), now + STICKY)
				.unwrap()
				.id,
			"wait",
			"a stale pick lets go"
		);
		assert_eq!(
			effective_selection(s.sessions(), Some(("gone", now)), now)
				.unwrap()
				.id,
			"wait"
		);
		assert!(effective_selection(&[], None, now).is_none());
	}

	#[test]
	fn window_keeps_selection_visible() {
		assert_eq!(window_start(Some(0), 3, 5), 0);
		assert_eq!(window_start(Some(2), 3, 5), 0);
		assert_eq!(window_start(Some(3), 3, 5), 1);
		assert_eq!(window_start(Some(4), 3, 5), 2);
		assert_eq!(window_start(Some(4), 3, 3), 0);
		assert_eq!(window_start(None, 3, 9), 0);
		assert_eq!(window_start(Some(5), 0, 9), 0);
	}

	#[test]
	fn next_cycles_needy_first() {
		let s = store(&[
			("UserPromptSubmit", "busy"),
			("Stop", "done"),
			("Notification", "wait"),
		]);
		assert_eq!(next_after(s.sessions(), None).as_deref(), Some("wait"));
		assert_eq!(
			next_after(s.sessions(), Some("wait")).as_deref(),
			Some("done")
		);
		assert_eq!(
			next_after(s.sessions(), Some("done")).as_deref(),
			Some("wait")
		);
		assert_eq!(
			next_after(s.sessions(), Some("busy")).as_deref(),
			Some("wait")
		);
		let calm = store(&[("UserPromptSubmit", "a"), ("UserPromptSubmit", "b")]);
		assert_eq!(next_after(calm.sessions(), Some("a")).as_deref(), Some("b"));
		assert_eq!(next_after(calm.sessions(), Some("b")).as_deref(), Some("a"));
		assert_eq!(next_after(&[], None), None);
	}

	#[test]
	fn risk_levels() {
		assert_eq!(risk("Read", "x.rs"), Risk::Read);
		assert_eq!(risk("Edit", "x.rs"), Risk::Edit);
		assert_eq!(risk("Bash", "npm test"), Risk::Shell);
		assert_eq!(risk("Bash", "rm -rf target"), Risk::Destructive);
		assert_eq!(
			risk("PowerShell", "Remove-Item -Recurse x"),
			Risk::Destructive
		);
		assert_eq!(risk("Bash", "git push --force origin x"), Risk::Destructive);
		assert_eq!(risk("Bash", "git push -u origin x"), Risk::Shell);
		assert_eq!(risk("mcp__x__y", ""), Risk::Tool);
	}

	#[test]
	fn action_rows() {
		let s = store(&[
			("SessionStart", "idle"),
			("UserPromptSubmit", "busy"),
			("Stop", "done"),
			("Notification", "wait"),
		]);
		let by = |id: &str| s.sessions().iter().find(|x| x.id == id);
		let none = Takeover::None;
		assert_eq!(
			actions(&none, None, false),
			[Act::Launchpad, Act::OpenApp, Act::Blank]
		);
		assert_eq!(
			actions(&none, by("wait"), false),
			[Act::Open, Act::GoAhead, Act::Stop]
		);
		assert_eq!(
			actions(&none, by("busy"), false),
			[Act::Stop, Act::Open, Act::Launchpad]
		);
		assert_eq!(
			actions(&none, by("done"), false),
			[Act::Review, Act::Ack, Act::Next]
		);
		assert_eq!(
			actions(&none, by("idle"), false),
			[Act::Open, Act::Launchpad, Act::Next]
		);
		let approval = Takeover::Approval {
			session: "w".into(),
			tool: "Bash".into(),
			detail: "npm test".into(),
			risk: Risk::Shell,
			queued: 1,
		};
		assert_eq!(
			actions(&approval, by("busy"), false),
			[Act::Allow, Act::Always, Act::Deny]
		);
		let q = Takeover::Question {
			text: "A or B?".into(),
			options: vec!["A".into(), "B".into()],
		};
		let talk = |phase| Takeover::Talk {
			phase,
			text: "x".into(),
			here: false,
			level: 0,
			queues: false,
			mic: String::new(),
			muted: false,
			quiet: false,
		};
		assert_eq!(
			actions(
				&Takeover::Talk {
					phase: TalkView::Listening,
					text: String::new(),
					here: true,
					level: 0,
					queues: false,
					mic: String::new(),
					muted: false,
					quiet: false,
				},
				None,
				false
			),
			[Act::Blank, Act::Blank, Act::Blank]
		);
		assert_eq!(
			actions(&talk(TalkView::Sending(2)), None, false),
			[Act::SendNow, Act::Cancel, Act::Edit]
		);
		assert_eq!(
			actions(&talk(TalkView::Listening), None, false),
			[Act::Blank, Act::Cancel, Act::Blank]
		);
		assert_eq!(
			actions(&q, None, false),
			[
				Act::Answer(0, "A".into()),
				Act::Answer(1, "B".into()),
				Act::Blank
			]
		);
	}

	#[test]
	fn quick_win_rows() {
		let s = store(&[("UserPromptSubmit", "busy")]);
		let busy = s.sessions().first();
		assert_eq!(
			actions(&Takeover::None, busy, true),
			[Act::Stop, Act::Open, Act::Unqueue]
		);
		let choice = |n: usize, more: bool| Takeover::Choice {
			header: "H".into(),
			text: "Q?".into(),
			options: (0..n).map(|i| (i, format!("o{i}"))).collect(),
			more,
			step: 1,
			steps: 1,
		};
		assert_eq!(
			actions(&choice(2, false), None, false),
			[
				Act::Choose(0, "o0".into()),
				Act::Choose(1, "o1".into()),
				Act::InApp
			]
		);
		assert_eq!(
			actions(&choice(3, false), None, false),
			[
				Act::Choose(0, "o0".into()),
				Act::Choose(1, "o1".into()),
				Act::Choose(2, "o2".into())
			]
		);
		assert_eq!(
			actions(&choice(2, true), None, false),
			[
				Act::Choose(0, "o0".into()),
				Act::Choose(1, "o1".into()),
				Act::More
			]
		);
		let summary = Takeover::Welcome(crate::away::View::Summary {
			away: Duration::from_secs(600),
			waiting: 1,
			done: 0,
		});
		assert_eq!(
			actions(&summary, None, false),
			[Act::TourGo("Start".into()), Act::TourEnd, Act::Blank]
		);
		let visit = |last| {
			Takeover::Welcome(crate::away::View::Visit {
				step: 1,
				steps: 2,
				session: "x".into(),
				last,
			})
		};
		assert_eq!(
			actions(&visit(false), None, false)[0],
			Act::TourGo("Next".into())
		);
		assert_eq!(
			actions(&visit(true), None, false)[0],
			Act::TourGo("Finish".into())
		);
		assert!(!hud_allowed(&summary));
	}

	#[test]
	fn monograms() {
		assert_eq!(monogram("aideck"), "AI");
		assert_eq!(monogram("woke-poe-trade"), "WP");
		assert_eq!(monogram("Fix Safari export"), "FS");
		assert_eq!(monogram(""), "CC");
		assert_eq!(monogram("x"), "X");
	}

	#[test]
	fn chime_only_on_new_waiting_and_rate_limited() {
		let now = Instant::now();
		let gap = Duration::from_secs(3);
		let w = Some(State::Waiting);
		assert!(should_chime(Some(State::Working), w, None, now, gap));
		assert!(
			should_chime(None, w, None, now, gap),
			"new session asking at once"
		);
		assert!(!should_chime(w, w, None, now, gap), "already waiting");
		assert!(!should_chime(
			Some(State::Working),
			Some(State::Done),
			None,
			now,
			gap
		));
		assert!(!should_chime(Some(State::Working), w, Some(now), now, gap));
		assert!(should_chime(
			Some(State::Working),
			w,
			Some(now),
			now + gap,
			gap
		));
	}

	#[test]
	fn hud() {
		let h = Hud::level("VOLUME", 0.416, false);
		assert_eq!(h.value, "42%");
		assert_eq!(h.level, Some(0.416));
		let m = Hud::level("MIC", 0.8, true);
		assert_eq!((m.value.as_str(), m.level), ("Muted", Some(0.0)));
		assert_eq!(Hud::level("V", 3.0, false).value, "100%");
		assert!(hud_allowed(&Takeover::None));
		assert!(hud_allowed(&Takeover::Message("hi".into())));
		assert!(!hud_allowed(&Takeover::Question {
			text: "q".into(),
			options: vec![]
		}));
	}
}
