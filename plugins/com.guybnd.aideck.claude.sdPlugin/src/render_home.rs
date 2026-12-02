//! Deck UX v2 key images: black keys, colour only in a status bar and the glyph, a strip that
//! reads across several keys for takeovers. Glyphs are drawn as paths (no font symbols).

use crate::home::{Act, Hud, Risk, Takeover, TalkView, monogram, risk_label};
use crate::render::{
	data_url, escape, key_pages, meaningful_words, phrase, short_words, shorten, wrap,
};
use crate::sessions::{Session, State};

const BG: &str = "#0b0d10";
const FG: &str = "#eef0f4";
const MUTED: &str = "#9aa3b3";
const FONT: &str = "Segoe UI, sans-serif";
const MONO: &str = "Consolas, Cascadia Mono, monospace";

pub const WORK: &str = "#4c8dff";
pub const WAIT: &str = "#ffb02e";
pub const DONE: &str = "#2fcf7f";
pub const ERR: &str = "#ff5a5a";
pub const IDLE: &str = "#5d6677";
const ALWAYS: &str = "#2dd4bf";
const VIOLET: &str = "#a78bfa";

pub fn risk_colour(risk: Risk) -> &'static str {
	match risk {
		Risk::Read => ALWAYS,
		Risk::Edit => WAIT,
		Risk::Shell => "#ff7a3d",
		Risk::Destructive => "#ff3b3b",
		Risk::Tool => "#8b9cff",
	}
}

/// A session key: `body` on a black rounded face, with a white `frame`-px frame when selected.
fn face_with(body: &str, selected: bool, frame: i32) -> String {
	let frame = if selected {
		let inset = frame / 2;
		let size = 144 - frame;
		format!(
			r##"<rect x="{inset}" y="{inset}" width="{size}" height="{size}" rx="15" fill="none" stroke="#ffffff" stroke-width="{frame}"/>"##
		)
	} else {
		String::new()
	};
	data_url(&format!(
		r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><defs><clipPath id="k"><rect width="144" height="144" rx="18"/></clipPath></defs><g clip-path="url(#k)"><rect width="144" height="144" fill="{BG}"/>{body}</g>{frame}</svg>"#
	))
}

/// A 144×144 key: black rounded face, `body`, and a status bar in `bar` (None = no bar).
fn face(body: &str, bar: Option<(&str, f32)>, selected: bool) -> String {
	let bar = bar
		.map(|(c, o)| {
			format!(r#"<rect x="0" y="132" width="144" height="12" fill="{c}" opacity="{o}"/>"#)
		})
		.unwrap_or_default();
	let frame = if selected {
		r##"<rect x="3" y="3" width="138" height="138" rx="16" fill="none" stroke="#ffffff" stroke-width="6"/>"##
	} else {
		""
	};
	let svg = format!(
		r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><defs><clipPath id="k"><rect width="144" height="144" rx="18"/></clipPath></defs><g clip-path="url(#k)"><rect width="144" height="144" fill="{BG}"/>{body}{bar}</g>{frame}</svg>"#
	);
	data_url(&svg)
}

fn text(x: i32, y: i32, size: i32, weight: i32, fill: &str, anchor: &str, s: &str) -> String {
	format!(
		r#"<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{fill}" text-anchor="{anchor}" font-family="{FONT}">{}</text>"#,
		escape(s)
	)
}

/// Home tile for a session. `pending`: a permission prompt waits on it (tool name).
/// `dim`: the "breathing" low phase for sessions that need you.
#[cfg(test)]
pub fn session_tile(session: &Session, pending: Option<&str>, selected: bool, dim: bool) -> String {
	session_tile_with(session, pending, selected, dim, None)
}

/// State colour for the session key's icon.
pub fn state_colour(state: State) -> &'static str {
	match state {
		State::Idle => "#7b8494",
		State::Working => WORK,
		State::Waiting => WAIT,
		State::Done => DONE,
	}
}

/// The state icon, big enough to read on a 64 px key, centred on (cx, cy).
fn state_glyph(state: State, cx: i32, cy: i32, colour: &str, opacity: f32) -> String {
	let g = match state {
		State::Waiting => format!(
			r#"<circle cx="{cx}" cy="{cy}" r="24" fill="{colour}"/><rect x="{}" y="{}" width="8" height="20" rx="4" fill="{BG}"/><circle cx="{cx}" cy="{}" r="5" fill="{BG}"/>"#,
			cx - 4,
			cy - 16,
			cy + 11
		),
		State::Done => format!(
			r#"<polyline points="{},{} {},{} {},{}" fill="none" stroke="{colour}" stroke-width="11" stroke-linecap="round" stroke-linejoin="round"/>"#,
			cx - 22,
			cy,
			cx - 7,
			cy + 16,
			cx + 22,
			cy - 16
		),
		State::Working => format!(
			r#"<circle cx="{cx}" cy="{cy}" r="20" fill="none" stroke="{colour}" stroke-opacity="0.3" stroke-width="9"/><path d="M {cx} {} A 20 20 0 0 1 {} {cy}" fill="none" stroke="{colour}" stroke-width="9" stroke-linecap="round"/>"#,
			cy - 20,
			cx + 20
		),
		State::Idle => format!(r#"<circle cx="{cx}" cy="{cy}" r="10" fill="{colour}"/>"#),
	};
	format!(r#"<g opacity="{opacity}">{g}</g>"#)
}

/// Font size so the longest line fits `avail` px (bold sans is ~0.6 em per char).
pub(crate) fn fit(lines: &[String], base: i32, avail: i32) -> i32 {
	let n = lines
		.iter()
		.map(|l| l.chars().count())
		.max()
		.unwrap_or(1)
		.max(1) as f32;
	base.min((avail as f32 / (0.6 * n)) as i32)
}

/// What a session key says: 3-5 words describing the work. The app title if there is one, else
/// the first prompt with its chat filler dropped, else the project folder.
pub fn description(session: &Session) -> String {
	[session.title.as_deref(), session.topic.as_deref()]
		.into_iter()
		.flatten()
		.map(|t| phrase(t, 5))
		.find(|p| !p.is_empty())
		.unwrap_or_else(|| project_words(session))
}

/// The project folder as words ("woke-poe-trade" -> "woke poe trade").
fn project_words(session: &Session) -> String {
	crate::sessions::project_name(&session.cwd).replace(['-', '_'], " ")
}

/// Lines for a phrase key: up to 3 lines of whole words, ~8 chars each (28 px on the 144
/// canvas, ~12 real px on a 64 px key); an ellipsis when the phrase doesn't fit.
pub(crate) fn phrase_lines(text: &str) -> Vec<String> {
	let pages = key_pages(text, 8, 3, 1);
	let mut lines = pages
		.first()
		.and_then(|p| p.first())
		.cloned()
		.unwrap_or_default();
	if pages.len() > 1
		&& let Some(last) = lines.last_mut()
	{
		*last = shorten(&format!("{last}…"), 9);
	}
	lines
}

/// Centred phrase lines, baselines from `first` 30 px apart, shrunk to fit `avail`.
fn phrase_text(lines: &[String], first: i32, avail: i32, fill: &str) -> String {
	let size = fit(lines, 28, avail).max(22);
	lines
		.iter()
		.enumerate()
		.map(|(i, l)| text(72, first + i as i32 * 30, size, 700, fill, "middle", l))
		.collect()
}

/// Home key for a session: 3-5 words saying what it's about, with the state as the outline
/// colour and a small icon in the top-right corner. `pending`: a permission or question waits
/// on it ("answer" = question). `queued`: a follow-up waits for it. `dim`: the "breathing" low
/// phase for needs-you. `selected`: a white frame outside the state outline.
#[cfg(test)]
pub fn session_tile_with(
	session: &Session,
	pending: Option<&str>,
	selected: bool,
	dim: bool,
	queued: Option<&str>,
) -> String {
	session_tile_marked(session, pending, selected, dim, queued, None, None)
}

/// fork: how long since an item's last activity ("4m", "2h", "3d"), small at the top centre
/// between the project mark and the state icon (Guy, 2026-12-03: age on every chat key).
fn age_mark(age: Option<&str>) -> String {
	age.filter(|a| !a.is_empty())
		.map(|a| text(72, 34, 24, 700, MUTED, "middle", a))
		.unwrap_or_default()
}

/// fork: [`session_tile_with`] plus its project's icon in the top-left corner (`icon`).
pub fn session_tile_marked(
	session: &Session,
	pending: Option<&str>,
	selected: bool,
	dim: bool,
	queued: Option<&str>,
	icon: Option<&crate::icons::Icon>,
	age: Option<&str>,
) -> String {
	let words = match pending {
		Some("answer") => "Answer its question".to_owned(),
		Some(tool) => format!("Allow {}?", shorten(tool, 8)),
		None if queued.is_some() => format!("Queued: {}", description(session)),
		None => description(session),
	};
	let opacity = if dim && session.state == State::Waiting {
		0.45
	} else {
		1.0
	};
	let mut body = status_phrase(&words, session.state, opacity, selected);
	if let Some(icon) = icon {
		body.push_str(&corner_mark(icon, selected));
	}
	body.push_str(&age_mark(age));
	face_with(&body, selected, 6)
}

/// A phrase key's body: the words over up to 3 lines, the state as a coloured outline plus a
/// small icon in the top-right corner.
fn status_phrase(words: &str, state: State, opacity: f32, selected: bool) -> String {
	let colour = state_colour(state);
	let inset = if selected { 11 } else { 4 };
	let outline_width = if state == State::Idle { 4 } else { 8 };
	let size = 144 - inset * 2;
	let mut body = format!(
		r#"<rect x="{inset}" y="{inset}" width="{size}" height="{size}" rx="14" fill="none" stroke="{colour}" stroke-width="{outline_width}" opacity="{opacity}"/>"#
	);
	body.push_str(&format!(
		r#"<g transform="translate(118 28) scale(0.45) translate(-72 -100)">{}</g>"#,
		state_glyph(state, 72, 100, colour, opacity)
	));
	// Lines sit low enough to clear the corner icon; fewer lines centre lower.
	let lines = phrase_lines(words);
	let first = 64 + (3 - lines.len().min(3) as i32) * 15;
	body.push_str(&phrase_text(&lines, first, 112, FG));
	body
}

/// fork: drill-down project key. Name on top, a folder (or cloud for a Claude project) under it,
/// amber with a count badge when something inside needs you, blue when something is working.
pub fn group_tile(
	name: &str,
	needs: usize,
	working: bool,
	cloud: bool,
	framed: bool,
	icon: &crate::icons::Icon,
	age: Option<&str>,
) -> String {
	// A short name reads best whole ("AI Dock", "aideck"); else its first real word.
	let word = if name.chars().count() <= 8 {
		name.to_owned()
	} else {
		meaningful_words(name, 1, 8)
			.pop()
			.unwrap_or_else(|| short_words(name, 1, 8).remove(0))
	};
	let size = fit(
		std::slice::from_ref(&word),
		40,
		if framed { 112 } else { 128 },
	);
	let colour = if needs > 0 {
		WAIT
	} else if working {
		WORK
	} else {
		MUTED
	};
	// fork: the cloud mark goes down first, so the name draws over it (Guy, 2026-12-03).
	let mut body = if cloud { cloud_mark() } else { String::new() };
	body.push_str(&text(72, 56, size, 800, FG, "middle", &word));
	// fork: the project's own icon (icons.rs); state shows as a bar under it.
	body.push_str(&crate::icons::svg(icon, 72.0, 100.0, 40.0));
	if colour != MUTED {
		body.push_str(&format!(
			r#"<rect x="50" y="126" width="44" height="6" rx="3" fill="{colour}"/>"#
		));
	}
	// fork: age of the latest activity inside, bottom right (the icon is centred).
	if let Some(age) = age.filter(|a| !a.is_empty()) {
		body.push_str(&text(128, 134, 22, 700, MUTED, "end", age));
	}
	if needs > 0 {
		let n = if needs > 9 {
			"9+".to_owned()
		} else {
			needs.to_string()
		};
		body.push_str(&format!(
			r#"<circle cx="106" cy="88" r="21" fill="{WAIT}" stroke="{BG}" stroke-width="4"/>"#
		));
		body.push_str(&text(
			106,
			99,
			if n.len() > 1 { 24 } else { 32 },
			900,
			BG,
			"middle",
			&n,
		));
	}
	face_with(&body, framed, 8)
}

/// fork: drill-down key for a Claude project thread: 3-5 words + state outline/icon + a small cloud.
pub fn thread_tile(title: &str, state: State, age: Option<&str>) -> String {
	let words = Some(phrase(title, 5))
		.filter(|p| !p.is_empty())
		.unwrap_or_else(|| "Claude thread".to_owned());
	// A small faint cloud top-left marks it as a cloud thread, drawn first so text sits on top.
	let mut body = cloud_mark();
	body.push_str(&status_phrase(&words, state, 1.0, false));
	body.push_str(&age_mark(age));
	face_with(&body, false, 6)
}

/// fork: a thread key with its project's icon in the top-left corner instead of the cloud.
pub fn thread_tile_marked(
	title: &str,
	state: State,
	framed: bool,
	icon: &crate::icons::Icon,
	age: Option<&str>,
) -> String {
	let words = Some(phrase(title, 5))
		.filter(|p| !p.is_empty())
		.unwrap_or_else(|| "Claude thread".to_owned());
	let mut body = status_phrase(&words, state, 1.0, framed);
	body.push_str(&corner_mark(icon, framed));
	body.push_str(&age_mark(age));
	face_with(&body, framed, 6)
}

/// Small cloud, top-left: a Claude (cloud) project or thread. Faint and drawn before
/// everything else, so text that reaches the corner reads over it.
fn cloud_mark() -> String {
	format!(
		r#"<path d="M 22 38 a 8 8 0 0 1 0 -16 a 11 11 0 0 1 21 -3 a 8 8 0 0 1 3 19 z" fill="{MUTED}" opacity="0.35"/>"#
	)
}

/// fork: a project's icon as a small mark in a key's top-left corner (the state icon is top-right).
fn corner_mark(icon: &crate::icons::Icon, framed: bool) -> String {
	let at = if framed { 32.0 } else { 27.0 };
	crate::icons::svg(icon, at, at + 1.0, 22.0)
}

/// fork: the project view's ping key: the latest session waiting in another project. Its
/// project's icon, its words, and a "!" badge.
pub fn ping_key(icon: &crate::icons::Icon, words: &str) -> String {
	let mut body = crate::icons::svg(icon, 72.0, 40.0, 44.0);
	body.push_str(&format!(
		r#"<circle cx="114" cy="30" r="20" fill="{WAIT}" stroke="{BG}" stroke-width="4"/>"#
	));
	body.push_str(&text(114, 41, 32, 900, BG, "middle", "!"));
	let lines: Vec<String> = phrase_lines(words).into_iter().take(2).collect();
	body.push_str(&phrase_text(&lines, 90, 124, FG));
	face(&body, Some((WAIT, 0.9)), false)
}

/// Empty home tile.
pub fn empty_tile(hooks_installed: bool) -> String {
	let body = if hooks_installed {
		text(72, 70, 26, 700, MUTED, "middle", "No")
			+ &text(72, 100, 26, 700, MUTED, "middle", "session")
	} else {
		text(72, 70, 22, 700, WAIT, "middle", "Set up")
			+ &text(72, 96, 22, 700, WAIT, "middle", "hooks")
	};
	face(&body, None, false)
}

fn stroke(d: &str, colour: &str, w: i32) -> String {
	format!(
		r#"<path d="{d}" fill="none" stroke="{colour}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>"#
	)
}

/// Glyph for an action, centred near (72, 56).
fn act_glyph(act: &Act, colour: &str) -> String {
	match act {
		Act::Allow => stroke("M 50 58 L 66 74 L 96 40", colour, 10),
		Act::Always => {
			stroke("M 40 58 L 54 72 L 80 42", colour, 9)
				+ &stroke("M 66 66 L 72 72 L 104 38", colour, 9)
		}
		Act::Deny | Act::Dismiss => stroke("M 54 38 L 90 74 M 90 38 L 54 74", colour, 10),
		Act::Stop => {
			format!(r#"<rect x="52" y="36" width="40" height="40" rx="6" fill="{colour}"/>"#)
		}
		Act::Open | Act::Review => stroke("M 54 76 L 90 40 M 64 40 L 90 40 L 90 66", colour, 9),
		Act::Next => format!(r#"<path d="M 56 36 L 94 56 L 56 76 Z" fill="{colour}"/>"#),
		Act::Ack => {
			format!(
				r#"<circle cx="72" cy="56" r="24" fill="none" stroke="{colour}" stroke-width="6"/>"#
			) + &stroke("M 60 57 L 69 66 L 85 48", colour, 7)
		}
		Act::GoAhead => stroke("M 46 56 L 96 56 M 78 38 L 96 56 L 78 74", colour, 9),
		Act::Launchpad => [(48, 32), (78, 32), (48, 62), (78, 62)]
			.iter()
			.map(|(x, y)| {
				format!(r#"<rect x="{x}" y="{y}" width="20" height="20" rx="5" fill="{colour}"/>"#)
			})
			.collect(),
		Act::OpenApp => format!(
			r#"<rect x="46" y="32" width="52" height="46" rx="9" fill="none" stroke="{colour}" stroke-width="6"/><rect x="46" y="32" width="52" height="12" rx="6" fill="{colour}"/>"#
		),
		Act::Answer(i, _) => text(72, 74, 52, 700, colour, "middle", &format!("{}", i + 1)),
		Act::SendNow => {
			format!(r#"<path d="M 44 76 L 100 56 L 44 36 L 52 56 Z" fill="{colour}"/>"#)
		}
		Act::Cancel => stroke("M 54 38 L 90 74 M 90 38 L 54 74", colour, 10),
		Act::Edit => stroke("M 50 80 L 54 64 L 86 32 L 98 44 L 66 76 Z", colour, 7),
		Act::Choose(i, _) => text(72, 74, 52, 700, colour, "middle", &format!("{}", i + 1)),
		Act::More => [44, 72, 100]
			.iter()
			.map(|x| format!(r#"<circle cx="{x}" cy="56" r="8" fill="{colour}"/>"#))
			.collect(),
		Act::InApp => format!(
			r#"<rect x="46" y="32" width="52" height="46" rx="9" fill="none" stroke="{colour}" stroke-width="6"/><rect x="46" y="32" width="52" height="12" rx="6" fill="{colour}"/>"#
		),
		Act::Unqueue => {
			stroke("M 48 40 L 96 40 M 48 56 L 80 56 M 48 72 L 72 72", colour, 7)
				+ &stroke("M 84 62 L 100 78 M 100 62 L 84 78", ERR, 6)
		}
		Act::TourGo(_) => format!(r#"<path d="M 56 36 L 94 56 L 56 76 Z" fill="{colour}"/>"#),
		Act::TourEnd => stroke("M 54 38 L 90 74 M 90 38 L 54 74", colour, 10),
		// fork: project view keys.
		Act::Chat => stroke(
			"M 42 34 L 102 34 L 102 72 L 66 72 L 50 86 L 52 72 L 42 72 Z",
			colour,
			7,
		),
		Act::Folder => stroke(
			"M 40 40 L 62 40 L 70 48 L 104 48 L 104 80 L 40 80 Z",
			colour,
			7,
		),
		Act::Reply => text(72, 78, 60, 700, colour, "middle", "?"),
		Act::Resolve => {
			format!(
				r#"<circle cx="72" cy="56" r="26" fill="none" stroke="{colour}" stroke-width="7"/>"#
			) + &stroke("M 58 57 L 69 68 L 88 46", colour, 8)
		}
		Act::Ping => text(72, 78, 60, 900, colour, "middle", "!"),
		Act::Blank => String::new(),
	}
}

fn act_style(act: &Act) -> (&'static str, String) {
	match act {
		Act::Allow => (DONE, "Allow once".into()),
		Act::Always => (ALWAYS, "Always allow".into()),
		Act::Deny => (ERR, "Deny".into()),
		Act::Stop => (ERR, "Stop Claude".into()),
		Act::Open => (WORK, "Open session".into()),
		Act::Review => (DONE, "Open and review".into()),
		Act::Ack => (IDLE, "Mark as seen".into()),
		Act::Next => (WAIT, "Next session".into()),
		Act::GoAhead => (WAIT, "Say go ahead".into()),
		Act::Launchpad => (WORK, "New session".into()),
		Act::OpenApp => (IDLE, "Open Claude".into()),
		Act::Dismiss => (VIOLET, "Dismiss message".into()),
		Act::Answer(_, o) => (WAIT, o.clone()),
		Act::SendNow => (DONE, "Send it now".into()),
		Act::Cancel => (ERR, "Cancel".into()),
		Act::Edit => (WORK, "Edit the text".into()),
		Act::Choose(_, o) => (WAIT, o.clone()),
		Act::More => (IDLE, "More choices".into()),
		Act::InApp => (WORK, "Answer in app".into()),
		Act::Unqueue => (ERR, "Drop follow-up".into()),
		Act::TourGo(label) => (DONE, label.clone()),
		Act::TourEnd => (IDLE, "Later".into()),
		Act::Chat => (VIOLET, "Project chat".into()),
		Act::Folder => (IDLE, "Open folder".into()),
		Act::Reply => (WAIT, "Answer question".into()),
		Act::Resolve => (DONE, "Resolve".into()),
		Act::Ping => (WAIT, "Needs you".into()),
		Act::Blank => (BG, String::new()),
	}
}

/// A key on the action row.
/// An action key: what it does in a few words, with its icon small in the top-left corner and
/// its colour as the bottom bar (readable at 64 px; the old one-word labels were too terse).
pub fn action_key(act: &Act) -> String {
	if *act == Act::Blank {
		return face("", None, false);
	}
	let (colour, label) = act_style(act);
	let mut body = format!(
		r#"<g transform="translate(30 30) scale(0.42) translate(-72 -56)">{}</g>"#,
		act_glyph(act, colour)
	);
	let lines = phrase_lines(&label);
	let first = if lines.len() > 2 { 62 } else { 74 };
	body.push_str(&phrase_text(&lines, first, 124, FG));
	face(&body, Some((colour, 0.9)), false)
}

/// Takeover strip: one wide picture cut into `keys` key images.
/// Strip body: per key, 3 lines of whole words (sans 28 px, mono 26 px on the 144 canvas, i.e.
/// ~12 real px on a 64 px key). The label runs along the top line, one chunk per key.
const STRIP_LINES: usize = 3;
const STRIP_CHARS: usize = 7;
const STRIP_MONO_CHARS: usize = 8;
const LABEL_CHARS: usize = 12;

/// A takeover spread over `keys` keys. Text is wrapped per key (no word crosses a key edge)
/// and paged when it doesn't fit; `page` picks which (clamped; `usize::MAX` = last page).
/// Returns the key images and the page count.
pub fn strip(
	takeover: &Takeover,
	session_name: Option<&str>,
	keys: usize,
	dim: bool,
	page: usize,
) -> (Vec<String>, usize) {
	let keys = keys.max(1);
	let width = 144 * keys as i32;
	let (label, colour, body, mono) = match takeover {
		Takeover::Approval {
			tool,
			detail,
			risk,
			queued,
			..
		} => {
			let mut label = format!(
				"{} · {}",
				risk_label(*risk).to_uppercase(),
				session_name.unwrap_or("Claude")
			);
			if *queued > 1 {
				label.push_str(&format!(" · 1 of {queued}"));
			}
			let what = if detail == tool {
				tool.clone()
			} else {
				format!("{tool}: {detail}")
			};
			(label, risk_colour(*risk), what, true)
		}
		Takeover::Question { text, .. } => ("QUESTION".to_owned(), WAIT, text.clone(), false),
		Takeover::Choice {
			header,
			text,
			step,
			steps,
			..
		} => {
			let mut label = "QUESTION".to_owned();
			if !header.is_empty() {
				label.push_str(&format!(" · {}", header.to_uppercase()));
			}
			if *steps > 1 {
				label.push_str(&format!(" · {step} of {steps}"));
			}
			if let Some(name) = session_name {
				label.push_str(&format!(" · {name}"));
			}
			(label, WAIT, text.clone(), false)
		}
		Takeover::Welcome(crate::away::View::Summary {
			away,
			waiting,
			done,
		}) => {
			let mut parts = Vec::new();
			if *done > 0 {
				parts.push(format!("{done} done"));
			}
			if *waiting > 0 {
				parts.push(format!(
					"{waiting} need{} you",
					if *waiting == 1 { "s" } else { "" }
				));
			}
			(
				format!(
					"WELCOME BACK · away {}",
					crate::turns::short_duration(*away)
				),
				DONE,
				format!("{}. Press Start to go through them.", parts.join(" · ")),
				false,
			)
		}
		Takeover::Welcome(crate::away::View::Visit { step, steps, .. }) => (
			format!("WELCOME BACK · {step} of {steps}"),
			DONE,
			session_name.unwrap_or("Claude").to_owned(),
			false,
		),
		Takeover::Message(text) => ("CLAUDE".to_owned(), VIOLET, text.clone(), false),
		Takeover::Talk {
			phase,
			text,
			here,
			queues,
			mic,
			muted,
			quiet,
			..
		} => {
			let to = if *here {
				"→ where you're typing"
			} else {
				session_name.unwrap_or("Claude")
			};
			let (label, colour) = match phase {
				// fork: which mic; muted / silent mics say so (talk 0.21).
				TalkView::Listening if *muted => (format!("MIC MUTED · {to} · {mic}"), WAIT),
				TalkView::Listening if *quiet => (format!("NO SOUND · {to} · {mic}"), WAIT),
				TalkView::Listening if !mic.is_empty() => {
					(format!("● RECORDING · {to} · 🎤 {mic}"), ERR)
				}
				TalkView::Listening => (format!("● RECORDING · {to}"), ERR),
				TalkView::Transcribing => (format!("TRANSCRIBING · {to}"), WORK),
				TalkView::Sending(n) if *queues => (
					format!("QUEUE IN {n} s · {to} busy · sent when it stops"),
					WAIT,
				),
				TalkView::Sending(n) => {
					(format!("SEND IN {n} s · {to} · ▶ now · knob cancels"), WAIT)
				}
				TalkView::Typed => ("TYPED · tap ▶ to send · hold ▶ to redo".to_owned(), DONE),
			};
			let listening = *phase == TalkView::Listening;
			let body = if listening && *muted {
				"Your mic is muted in Windows. Unmute it and talk again.".to_owned()
			} else if listening && *quiet {
				let which = if mic.is_empty() {
					"the mic"
				} else {
					mic.as_str()
				};
				format!("No sound from {which}. Wrong mic, or too far away?")
			} else if text.is_empty() {
				"Speak now…".to_owned()
			} else {
				format!("“{text}”")
			};
			(label, colour, body, false)
		}
		Takeover::None => (String::new(), IDLE, String::new(), false),
	};
	let opacity = if dim { 0.45 } else { 1.0 };
	let (width_chars, size, family) = if mono {
		(STRIP_MONO_CHARS, 26, MONO)
	} else {
		(STRIP_CHARS, 28, FONT)
	};
	let pages = key_pages(&body, width_chars, STRIP_LINES, keys);
	let count = pages.len().max(1);
	let page = page.min(count - 1);
	// One label part per key (parts are " · "-separated), so none is cut at a key edge.
	let label_slots = if count > 1 {
		keys.saturating_sub(1).max(1)
	} else {
		keys
	};
	let label_chunks: Vec<String> = label
		.split(" · ")
		.filter(|p| !p.is_empty())
		.take(label_slots)
		.map(|p| shorten(p, LABEL_CHARS))
		.collect();
	let mut content = String::new();
	for k in 0..keys {
		let x = k as i32 * 144 + 10;
		if let Some(chunk) = label_chunks.get(k) {
			let label_size = fit(std::slice::from_ref(chunk), 20, 124).max(16);
			content.push_str(&format!(
				r#"<text x="{x}" y="28" font-size="{label_size}" font-weight="700" fill="{colour}" font-family="{FONT}" opacity="{opacity}">{}</text>"#,
				escape(chunk)
			));
		}
		let lines = pages.get(page).and_then(|p| p.get(k));
		let key_size = lines.map_or(size, |l| fit(l, size, 124).max(22));
		for (i, line) in lines.into_iter().flatten().enumerate() {
			content.push_str(&format!(
				r#"<text x="{x}" y="{}" font-size="{key_size}" font-weight="600" fill="{FG}" font-family="{family}">{}</text>"#,
				62 + i as i32 * 31,
				escape(line)
			));
		}
	}
	if count > 1 {
		content.push_str(&format!(
			r#"<text x="{}" y="28" font-size="20" font-weight="700" fill="{FG}" text-anchor="end" font-family="{FONT}">{}/{count}</text>"#,
			width - 10,
			page + 1
		));
	}
	if let Takeover::Talk {
		phase: TalkView::Listening,
		level,
		..
	} = takeover
	{
		content.push_str(&meter(width, *level));
	}
	content.push_str(&format!(
		r#"<rect x="0" y="132" width="{width}" height="12" fill="{colour}" opacity="{opacity}"/>"#
	));
	let images = (0..keys)
		.map(|k| {
			let svg = format!(
				r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="{} 0 144 144"><rect x="0" y="0" width="{width}" height="144" fill="{BG}"/>{content}</svg>"#,
				k * 144
			);
			data_url(&svg)
		})
		.collect::<Vec<_>>();
	(images, count)
}

/// Knob feedback across the action row: label, big value, optional level bar.
pub fn hud(hud: &Hud, keys: usize) -> Vec<String> {
	let keys = keys.max(1);
	if !hud.units.is_empty() {
		return (0..keys)
			.map(|k| match hud.units.get(k) {
				Some((label, value)) => {
					let lines = key_pages(value, 7, 2, 1)
						.into_iter()
						.next()
						.and_then(|p| p.into_iter().next())
						.unwrap_or_default();
					let size = fit(&lines, 40, 124).max(24);
					let mut body = String::new();
					if !label.is_empty() {
						body.push_str(&text(
							72,
							32,
							20,
							700,
							MUTED,
							"middle",
							&label.to_uppercase(),
						));
					}
					let gap = size + 4;
					let top = 84 - (lines.len() as i32 - 1) * gap / 2 + size * 36 / 100;
					for (i, line) in lines.iter().enumerate() {
						body.push_str(&text(
							72,
							top + i as i32 * gap,
							size,
							800,
							FG,
							"middle",
							line,
						));
					}
					face(&body, None, false)
				}
				None => face("", None, false),
			})
			.collect();
	}
	let width = 144 * keys as i32;
	// Like the strip: each title part and each value line stays inside one key.
	let value_lines = if hud.level.is_some() { 1 } else { 2 };
	let value = key_pages(&hud.value, 6, value_lines, keys);
	let mut content = String::new();
	for k in 0..keys {
		let x = k as i32 * 144 + 10;
		if let Some(part) = hud.title.split(" · ").nth(k) {
			content.push_str(&format!(
				r#"<text x="{x}" y="28" font-size="20" font-weight="700" fill="{MUTED}" font-family="{FONT}">{}</text>"#,
				escape(&shorten(&part.to_uppercase(), LABEL_CHARS))
			));
		}
		let lines = value.first().and_then(|p| p.get(k));
		for (i, line) in lines.into_iter().flatten().enumerate() {
			content.push_str(&format!(
				r#"<text x="{x}" y="{}" font-size="32" font-weight="700" fill="{FG}" font-family="{FONT}">{}</text>"#,
				if value_lines == 1 { 84 } else { 70 + i as i32 * 36 },
				escape(line)
			));
		}
	}
	if let Some(level) = hud.level {
		let full = width - 32;
		let filled = (full as f32 * level.clamp(0.0, 1.0)).round() as i32;
		content.push_str(&format!(
			r#"<rect x="16" y="110" width="{full}" height="10" rx="5" fill="{IDLE}" opacity="0.5"/><rect x="16" y="110" width="{filled}" height="10" rx="5" fill="{WORK}"/>"#
		));
	}
	(0..keys)
		.map(|k| {
			let svg = format!(
				r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="{} 0 144 144"><rect x="0" y="0" width="{width}" height="144" fill="{BG}"/>{content}</svg>"#,
				k * 144
			);
			data_url(&svg)
		})
		.collect()
}

/// Mic level meter across the strip (below "Speak now…"): lit segments up to `level` (0..=1000).
fn meter(width: i32, level: u16) -> String {
	const SEGMENTS: i32 = 24;
	let step = (width - 32) / SEGMENTS;
	let lit = (level as i32 * SEGMENTS + 500) / 1000;
	(0..SEGMENTS)
		.map(|i| {
			let (fill, opacity) = if i < lit {
				(if i >= SEGMENTS * 5 / 6 { WAIT } else { ERR }, 1.0)
			} else {
				(IDLE, 0.35)
			};
			format!(
				r#"<rect x="{}" y="96" width="{}" height="26" rx="3" fill="{fill}" opacity="{opacity}"/>"#,
				16 + i * step,
				step - 4
			)
		})
		.collect()
}

const PALETTE: [&str; 6] = [
	"#4c8dff", "#2fcf7f", "#ffb02e", "#a78bfa", "#2dd4bf", "#ff7a3d",
];

/// Launchpad tile: a project you worked in recently. Press = new session there.
pub fn launch_tile(folder: &str, corner: Option<&str>) -> String {
	let name = crate::sessions::project_name(folder);
	let hash = name
		.bytes()
		.fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
	let colour = PALETTE[hash as usize % PALETTE.len()];
	let mut body = format!(r#"<circle cx="72" cy="48" r="28" fill="{colour}" opacity="0.18"/>"#);
	body.push_str(&text(72, 59, 30, 700, colour, "middle", &monogram(&name)));
	let lines = wrap(&name);
	body.push_str(&text(72, 104, 21, 700, FG, "middle", &lines[0]));
	if let Some(second) = lines.get(1) {
		body.push_str(&text(72, 126, 21, 700, FG, "middle", second));
	}
	if let Some(c) = corner {
		body.push_str(&text(134, 24, 17, 400, MUTED, "end", c));
	}
	face(&body, Some((colour, 0.9)), false)
}

pub fn launch_empty(first: bool) -> String {
	if first {
		face(
			&(text(72, 66, 20, 700, MUTED, "middle", "No recent")
				+ &text(72, 90, 20, 700, MUTED, "middle", "projects")),
			None,
			false,
		)
	} else {
		face("", None, false)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Instant;

	fn decode(url: &str) -> String {
		let body = url.strip_prefix("data:image/svg+xml,").unwrap();
		let bytes = body.as_bytes();
		let mut out = Vec::new();
		let mut i = 0;
		while i < bytes.len() {
			if bytes[i] == b'%' {
				out.push(
					u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap(), 16)
						.unwrap(),
				);
				i += 3;
			} else {
				out.push(bytes[i]);
				i += 1;
			}
		}
		String::from_utf8(out).unwrap()
	}

	fn session(state: State) -> Session {
		Session {
			id: "x".into(),
			cwd: "E:\\Git\\woke-poe<trade>".into(),
			state,
			title: Some("Price & bug".into()),
			topic: None,
			thread: None,
			activity: Some("Bash npm test".into()),
			last_event: Instant::now(),
			since: Instant::now(),
			started: Instant::now(),
			turn_tools: 0,
			prompt: None,
			turn_started: None,
			turn_ended: None,
			last_turn_tokens: None,
			reply: None,
			turn_secs: None,
		}
	}

	#[test]
	fn tiles_escape_and_show_state() {
		let mut s = session(State::Working);
		s.title = Some("Fix <html> & the tests".into());
		let svg = decode(&session_tile(&s, None, true, false));
		assert!(
			svg.contains(">Fix<") && svg.contains(">&lt;html&gt; &amp;<"),
			"{svg}"
		);
		s.title = Some("R&D<x> fix".into());
		let esc = decode(&session_tile(&s, None, false, false));
		assert!(esc.contains(">R&amp;D&lt;x&gt;<"), "{esc}");
		s.title = Some("Thanks!".into());
		let chat = decode(&session_tile(&s, None, false, false));
		assert!(
			!chat.contains("Thanks"),
			"chat-only title falls back to the project: {chat}"
		);
		assert!(!svg.contains("Bash npm test"), "no activity line");
		assert!(svg.contains("stroke=\"#ffffff\""), "selected frame");
		assert!(svg.contains(WORK), "working icon colour");
		let wait = decode(&session_tile(
			&session(State::Waiting),
			Some("Bash"),
			false,
			true,
		));
		assert!(
			wait.contains(">Allow<") && wait.contains(">Bash?<"),
			"{wait}"
		);
		assert!(wait.contains("opacity=\"0.45\""), "dim breathing phase");
		let ask = decode(&session_tile(
			&session(State::Waiting),
			Some("answer"),
			false,
			false,
		));
		assert!(
			ask.contains(">Answer<") && ask.contains(">question<"),
			"{ask}"
		);
		assert_ne!(
			session_tile(&session(State::Waiting), None, false, true),
			session_tile(&session(State::Waiting), None, false, false)
		);
		assert_eq!(
			session_tile(&session(State::Done), None, false, true),
			session_tile(&session(State::Done), None, false, false),
			"only needs-you breathes"
		);
		let done = decode(&session_tile(&session(State::Done), None, false, false));
		assert!(
			done.contains(&format!(r#"stroke="{DONE}" stroke-width="8""#))
				&& !done.contains(">done<"),
			"state is the outline and corner icon, not text"
		);
	}

	#[test]
	fn tiles_say_a_few_words() {
		let mut s = session(State::Done);
		s.title = None;
		s.topic = Some("yes, set up the deck relay that reads threads".into());
		let svg = decode(&session_tile(&s, None, false, false));
		assert!(
			svg.contains(">Set up<") && svg.contains(">the deck<") && svg.contains(">relay<"),
			"{svg}"
		);
		assert_eq!(description(&s), "Set up the deck relay");
	}

	#[test]
	fn tile_text_is_big_enough_for_64px_keys() {
		for title in [
			"aideck",
			"Review last test",
			"Mission Control",
			"Internationalisation work",
		] {
			let mut s = session(State::Idle);
			s.title = Some(title.into());
			let svg = decode(&session_tile(&s, None, false, false));
			for size in svg.split("font-size=\"").skip(1) {
				let px: i32 = size.split('"').next().unwrap().parse().unwrap();
				// 144 px canvas -> 64 px key: 22 lands as ~10 real px (only for one very long
				// word); normal phrases get 28 (~12 px).
				assert!(px >= 22, "{title}: {px}px");
			}
		}
	}

	#[test]
	fn action_keys_draw_every_act() {
		for act in [
			Act::Open,
			Act::Review,
			Act::Ack,
			Act::Next,
			Act::Stop,
			Act::GoAhead,
			Act::Launchpad,
			Act::OpenApp,
			Act::Allow,
			Act::Always,
			Act::Deny,
			Act::Dismiss,
			Act::Answer(1, "Merge <now> please".into()),
			Act::SendNow,
			Act::Cancel,
			Act::Edit,
			Act::Choose(3, "Postgres".into()),
			Act::More,
			Act::InApp,
			Act::Unqueue,
			Act::TourGo("Start".into()),
			Act::TourEnd,
			Act::Blank,
		] {
			let svg = decode(&action_key(&act));
			assert!(svg.starts_with("<svg"), "{act:?}");
			assert!(!svg.contains("<now>"));
		}
		assert!(decode(&action_key(&Act::Answer(1, "x".into()))).contains(">2<"));
	}

	#[test]
	fn strip_spans_keys_with_offset_views() {
		let t = Takeover::Approval {
			session: "x".into(),
			tool: "Bash".into(),
			detail: "rm -rf target && cargo build --release".into(),
			risk: Risk::Destructive,
			queued: 2,
		};
		let (keys, pages) = strip(&t, Some("woke"), 3, false, 0);
		assert_eq!(pages, 1);
		assert_eq!(keys.len(), 3);
		let a = decode(&keys[0]);
		let c = decode(&keys[2]);
		assert!(a.contains("viewBox=\"0 0 144 144\""));
		assert!(c.contains("viewBox=\"288 0 144 144\""));
		assert!(a.contains(">DESTRUCTIVE<") && a.contains(">woke<") && a.contains(">1 of 2<"));
		assert!(a.contains(">Bash: rm<") && a.contains(">target<"));
		let q = strip(
			&Takeover::Question {
				text: "A or B?".into(),
				options: vec![],
			},
			None,
			3,
			false,
			0,
		)
		.0;
		assert!(decode(&q[1]).contains(">QUESTION<"));
		let t = strip(
			&Takeover::Talk {
				phase: TalkView::Sending(2),
				text: "run it".into(),
				here: false,
				level: 0,
				queues: false,
				mic: String::new(),
				muted: false,
				quiet: false,
			},
			Some("woke"),
			3,
			false,
			0,
		)
		.0;
		let t = decode(&t[0]);
		assert!(t.contains(">SEND IN 2 s<") && t.contains(">woke<") && t.contains(">“run<"));
	}

	#[test]
	fn long_messages_page_with_whole_words_per_key() {
		let text = "Poetools: Partly. Life and mana flasks do belong under Gear, because they are bases with their own mods and the trade site lists them there too.";
		let m = Takeover::Message(text.into());
		let (keys, pages) = strip(&m, None, 3, false, 0);
		assert!(pages >= 2, "{pages}");
		let first = decode(&keys[0]);
		assert!(first.contains(&format!(">1/{pages}<")), "page counter");
		assert!(first.contains(">CLAUDE<"));
		// Each key's own lines are drawn inside that key's 144 px column.
		let laid = key_pages(text, STRIP_CHARS, STRIP_LINES, 3);
		for (k, lines) in laid[0].iter().enumerate() {
			let line = &lines[0];
			let at = first
				.find(&format!(">{line}<"))
				.unwrap_or_else(|| panic!("{line}: {first}"));
			let x: i32 = first[..at]
				.rsplit("x=\"")
				.next()
				.unwrap()
				.split('"')
				.next()
				.unwrap()
				.parse()
				.unwrap();
			assert_eq!(x, k as i32 * 144 + 10, "{line}");
		}
		let (last, _) = strip(&m, None, 3, false, usize::MAX);
		assert!(
			decode(&last[0]).contains(&format!(">{pages}/{pages}<")),
			"clamped to last"
		);
		for size in first.split("font-size=\"").skip(1) {
			let px: i32 = size.split('"').next().unwrap().parse().unwrap();
			assert!(px >= 16, "{px}");
		}
	}

	#[test]
	fn quick_win_tiles_and_strips() {
		let tile = decode(&session_tile_with(
			&session(State::Working),
			None,
			false,
			false,
			Some("then <push>"),
		));
		assert!(
			tile.contains(">Queued:<"),
			"queued follow-up marked: {tile}"
		);
		let choice = decode(
			&strip(
				&Takeover::Choice {
					header: "Port".into(),
					text: "Which port?".into(),
					options: vec![],
					more: true,
					step: 2,
					steps: 3,
				},
				Some("woke"),
				3,
				false,
				0,
			)
			.0[0],
		);
		assert!(
			choice.contains(">QUESTION<")
				&& choice.contains(">PORT<")
				&& choice.contains(">2 of 3<")
		);
		assert!(choice.contains(">Which<") && choice.contains(">port?<"));
		let welcome = decode(
			&strip(
				&Takeover::Welcome(crate::away::View::Summary {
					away: std::time::Duration::from_secs(42 * 60),
					waiting: 1,
					done: 2,
				}),
				None,
				3,
				false,
				0,
			)
			.0[0],
		);
		assert!(welcome.contains(">WELCOME BACK<") && welcome.contains(">away 42m<"));
		assert!(welcome.contains(">2 done<") && welcome.contains(">needs<"));
		let queues = decode(
			&strip(
				&Takeover::Talk {
					phase: TalkView::Sending(1),
					text: "x".into(),
					here: false,
					level: 0,
					queues: true,
					mic: String::new(),
					muted: false,
					quiet: false,
				},
				Some("woke"),
				3,
				false,
				0,
			)
			.0[0],
		);
		assert!(queues.contains(">QUEUE IN 1 s<") && queues.contains(">woke busy<"));
	}

	#[test]
	fn launch_tiles() {
		let svg = decode(&launch_tile("E:\\Git\\aideck", Some("1/2")));
		assert!(svg.contains(">AI<") && svg.contains(">aideck<") && svg.contains("1/2"));
		assert!(decode(&launch_empty(true)).contains("No recent"));
	}

	#[test]
	fn hud_strip() {
		let images = hud(&Hud::level("Volume", 0.5, false), 3);
		assert_eq!(images.len(), 3);
		let first = decode(&images[0]);
		assert!(first.contains("VOLUME") && first.contains("50%"));
		assert!(first.contains(r#"width="200""#), "half of a 400px bar");
		assert!(decode(&images[2]).contains(r#"viewBox="288 0 144 144""#));
		let plain = decode(&hud(&Hud::new("Session 2/4", "Fix <bug>"), 3)[0]);
		assert!(
			plain.contains(">SESSION 2/4<")
				&& plain.contains(">Fix<")
				&& plain.contains(">&lt;bug&gt;<")
		);
		assert!(!plain.contains("rx=\"5\""));
	}

	#[test]
	fn talk_meter() {
		let strip_at = |level| {
			decode(
				&strip(
					&Takeover::Talk {
						phase: TalkView::Listening,
						text: String::new(),
						here: true,
						level,
						queues: false,
						mic: String::new(),
						muted: false,
						quiet: false,
					},
					None,
					3,
					false,
					0,
				)
				.0[0],
			)
		};
		let lit = |svg: &str| svg.matches(r#"opacity="1""#).count();
		assert!(strip_at(0).contains("RECORDING"));
		assert!(strip_at(0).contains("where you"));
		assert_eq!(
			lit(&strip_at(500)) - lit(&strip_at(0)),
			12,
			"half the segments"
		);
	}
}

#[cfg(test)]
mod cloud_behind_tests {
	use super::*;

	fn svg(url: &str) -> String {
		url.strip_prefix("data:image/svg+xml,")
			.unwrap()
			.replace("%3C", "<")
			.replace("%3E", ">")
			.replace("%22", "\"")
	}

	#[test]
	fn cloud_draws_behind_text() {
		let icon = crate::icons::auto("x");
		for key in [
			svg(&thread_tile(
				"Audit licences and plan",
				State::Done,
				Some("4m"),
			)),
			svg(&group_tile(
				"AI Dock",
				1,
				false,
				true,
				false,
				&icon,
				Some("4m"),
			)),
		] {
			let cloud = key.find("opacity=\"0.35\"").expect("cloud mark");
			let first_text = key.find("<text").unwrap();
			assert!(cloud < first_text, "cloud before any text: {key}");
		}
	}
}
