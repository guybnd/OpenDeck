//! Deck UX v2 key images: black keys, colour only in a status bar and the glyph, a strip that
//! reads across several keys for takeovers. Glyphs are drawn as paths (no font symbols).

use crate::home::{Act, Hud, Risk, Takeover, TalkView, monogram, risk_label};
use crate::render::{data_url, escape, shorten, text_lines, wrap};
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

pub fn state_colour(state: State) -> &'static str {
	match state {
		State::Idle => IDLE,
		State::Working => WORK,
		State::Waiting => WAIT,
		State::Done => DONE,
	}
}

pub fn risk_colour(risk: Risk) -> &'static str {
	match risk {
		Risk::Read => ALWAYS,
		Risk::Edit => WAIT,
		Risk::Shell => "#ff7a3d",
		Risk::Destructive => "#ff3b3b",
		Risk::Tool => "#8b9cff",
	}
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

/// The glyph for a state, centred on (cx, cy), radius ~r.
fn state_glyph(state: State, cx: i32, cy: i32, colour: &str, opacity: f32) -> String {
	let g = match state {
		State::Waiting => format!(
			r#"<circle cx="{cx}" cy="{cy}" r="13" fill="{colour}"/><rect x="{}" y="{}" width="4" height="12" rx="2" fill="{BG}"/><circle cx="{cx}" cy="{}" r="2.4" fill="{BG}"/>"#,
			cx - 2,
			cy - 9,
			cy + 7
		),
		State::Done => format!(
			r#"<polyline points="{},{} {},{} {},{}" fill="none" stroke="{colour}" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>"#,
			cx - 10,
			cy,
			cx - 3,
			cy + 8,
			cx + 11,
			cy - 8
		),
		State::Working => format!(
			r#"<circle cx="{cx}" cy="{cy}" r="10" fill="none" stroke="{colour}" stroke-opacity="0.3" stroke-width="4"/><path d="M {cx} {} A 10 10 0 0 1 {} {cy}" fill="none" stroke="{colour}" stroke-width="4" stroke-linecap="round"/>"#,
			cy - 10,
			cx + 10
		),
		State::Idle => format!(r#"<circle cx="{cx}" cy="{cy}" r="5" fill="{colour}"/>"#),
	};
	format!(r#"<g opacity="{opacity}">{g}</g>"#)
}

/// Home tile for a session. `pending`: a permission prompt waits on it (tool name).
/// `dim`: the "breathing" low phase for sessions that need you.
#[cfg(test)]
pub fn session_tile(session: &Session, pending: Option<&str>, selected: bool, dim: bool) -> String {
	session_tile_with(session, pending, selected, dim, None, None)
}

/// Quick wins: `corner` = time/tokens (top middle, see turns::corner); `queued` = a follow-up
/// waits for this session (shown instead of the activity line).
pub fn session_tile_with(
	session: &Session,
	pending: Option<&str>,
	selected: bool,
	dim: bool,
	corner: Option<&str>,
	queued: Option<&str>,
) -> String {
	let colour = state_colour(session.state);
	let opacity = if dim && session.state == State::Waiting {
		0.4
	} else {
		1.0
	};
	let name = session.name();
	let mut body = text(
		14,
		34,
		22,
		700,
		"#cfd5df",
		"start",
		&monogram(&crate::sessions::project_name(&session.cwd)),
	);
	body.push_str(&state_glyph(session.state, 120, 26, colour, opacity));
	let lines = wrap(&name);
	let top = if lines.len() > 1 { 72 } else { 84 };
	for (i, line) in lines.iter().enumerate() {
		body.push_str(&text(72, top + i as i32 * 26, 24, 700, FG, "middle", line));
	}
	if let Some(corner) = corner {
		body.push_str(&text(76, 30, 17, 600, MUTED, "middle", &shorten(corner, 8)));
	}
	let sub = match (pending, &session.activity, session.state) {
		(Some(tool), _, _) => format!("allow {tool}?"),
		(None, _, _) if queued.is_some() => format!("⏵ {}", queued.unwrap_or("")),
		(None, _, State::Done) => "done".to_owned(),
		(None, _, State::Waiting) => "needs you".to_owned(),
		(None, Some(a), State::Working) => a.clone(),
		(None, _, State::Working) => "working".to_owned(),
		(None, _, State::Idle) => "idle".to_owned(),
	};
	body.push_str(&text(72, 122, 17, 400, MUTED, "middle", &shorten(&sub, 13)));
	face(&body, Some((colour, opacity)), selected)
}

/// Empty home tile.
pub fn empty_tile(hooks_installed: bool) -> String {
	let body = if hooks_installed {
		text(72, 80, 20, 400, "#4b5260", "middle", "no session")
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
		Act::Blank => String::new(),
	}
}

fn act_style(act: &Act) -> (&'static str, String) {
	match act {
		Act::Allow => (DONE, "Allow".into()),
		Act::Always => (ALWAYS, "Always".into()),
		Act::Deny => (ERR, "Deny".into()),
		Act::Stop => (ERR, "Stop".into()),
		Act::Open => (WORK, "Open".into()),
		Act::Review => (DONE, "Review".into()),
		Act::Ack => (IDLE, "Seen".into()),
		Act::Next => (WAIT, "Next".into()),
		Act::GoAhead => (WAIT, "Go ahead".into()),
		Act::Launchpad => (WORK, "New".into()),
		Act::OpenApp => (IDLE, "Claude".into()),
		Act::Dismiss => (VIOLET, "Dismiss".into()),
		Act::Answer(_, o) => (WAIT, o.clone()),
		Act::SendNow => (DONE, "Send now".into()),
		Act::Cancel => (ERR, "Cancel".into()),
		Act::Edit => (WORK, "Edit".into()),
		Act::Choose(_, o) => (WAIT, o.clone()),
		Act::More => (IDLE, "More".into()),
		Act::InApp => (WORK, "In app".into()),
		Act::Unqueue => (ERR, "Unqueue".into()),
		Act::TourGo(label) => (DONE, label.clone()),
		Act::TourEnd => (IDLE, "Later".into()),
		Act::Blank => (BG, String::new()),
	}
}

/// A key on the action row.
pub fn action_key(act: &Act) -> String {
	if *act == Act::Blank {
		return face("", None, false);
	}
	let (colour, label) = act_style(act);
	let mut body = act_glyph(act, colour);
	let lines = text_lines(&label, 10);
	match lines.as_slice() {
		[one] => body.push_str(&text(72, 114, 24, 700, FG, "middle", one)),
		[a, b, ..] => {
			// Answers can be longer: two smaller lines.
			body.push_str(&text(72, 104, 19, 700, FG, "middle", a));
			let b = if lines.len() > 2 {
				shorten(&format!("{b}…"), 10)
			} else {
				b.clone()
			};
			body.push_str(&text(72, 125, 19, 700, FG, "middle", &b));
		}
		[] => {}
	}
	face(&body, Some((colour, 0.9)), false)
}

/// Takeover strip: one wide picture cut into `keys` key images.
pub fn strip(
	takeover: &Takeover,
	session_name: Option<&str>,
	keys: usize,
	dim: bool,
) -> Vec<String> {
	let keys = keys.max(1);
	let width = 144 * keys as i32;
	let chars = (width as usize - 28) / 14;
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
		Takeover::Question { text, .. } => ("CLAUDE ASKS".to_owned(), WAIT, text.clone(), false),
		Takeover::Choice {
			header,
			text,
			step,
			steps,
			..
		} => {
			let mut label = "CLAUDE ASKS".to_owned();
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
		Takeover::Message(text) => ("FROM CLAUDE".to_owned(), VIOLET, text.clone(), false),
		Takeover::Talk {
			phase,
			text,
			here,
			queues,
			..
		} => {
			let to = if *here {
				"→ where you're typing"
			} else {
				session_name.unwrap_or("Claude")
			};
			let (label, colour) = match phase {
				TalkView::Listening => (format!("● RECORDING · {to}"), ERR),
				TalkView::Transcribing => (format!("TRANSCRIBING · {to}"), WORK),
				TalkView::Sending(n) if *queues => (
					format!("QUEUES IN {n} s · {to} busy · sent when it stops"),
					WAIT,
				),
				TalkView::Sending(n) => (
					format!("SENDING IN {n} s · {to} · ▶ now · knob cancels"),
					WAIT,
				),
				TalkView::Typed => ("TYPED · tap ▶ to send · hold ▶ to redo".to_owned(), DONE),
			};
			let body = if text.is_empty() {
				"Speak now…".to_owned()
			} else {
				format!("“{text}”")
			};
			(label, colour, body, false)
		}
		Takeover::None => (String::new(), IDLE, String::new(), false),
	};
	let opacity = if dim { 0.45 } else { 1.0 };
	let mut lines = text_lines(&body, if mono { chars } else { chars + 4 });
	if lines.len() > 3 {
		lines.truncate(3);
		let last = lines.last_mut().unwrap();
		*last = shorten(&format!("{last}…"), chars);
	}
	let mut content = format!(
		r#"<text x="16" y="34" font-size="20" font-weight="700" fill="{colour}" font-family="{FONT}" opacity="{opacity}">{}</text>"#,
		escape(&shorten(&label, chars + 6))
	);
	let (size, family, step, top) = if mono {
		(24, MONO, 28, 70)
	} else {
		(25, FONT, 29, 70)
	};
	for (i, line) in lines.iter().enumerate() {
		content.push_str(&format!(
			r#"<text x="16" y="{}" font-size="{size}" fill="{FG}" font-family="{family}">{}</text>"#,
			top + i as i32 * step,
			escape(line)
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

/// Knob feedback across the action row: label, big value, optional level bar.
pub fn hud(hud: &Hud, keys: usize) -> Vec<String> {
	let keys = keys.max(1);
	let width = 144 * keys as i32;
	let chars = (width as usize - 28) / 14;
	let mut content = format!(
		r#"<text x="16" y="34" font-size="20" font-weight="700" fill="{MUTED}" font-family="{FONT}">{}</text>"#,
		escape(&shorten(&hud.title.to_uppercase(), chars + 6))
	);
	let value_chars = (width as usize - 28) / 24;
	content.push_str(&format!(
		r#"<text x="16" y="92" font-size="44" font-weight="700" fill="{FG}" font-family="{FONT}">{}</text>"#,
		escape(&shorten(&hud.value, value_chars))
	));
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
		let svg = decode(&session_tile(&session(State::Working), None, true, false));
		assert!(svg.contains("&amp; bug") && !svg.contains("& bug"));
		assert!(svg.contains("Bash npm test"));
		assert!(svg.contains("stroke=\"#ffffff\""), "selected frame");
		assert!(svg.contains(WORK));
		let wait = decode(&session_tile(
			&session(State::Waiting),
			Some("Bash"),
			false,
			true,
		));
		assert!(wait.contains("allow Bash?"));
		assert!(wait.contains("opacity=\"0.4\""), "dim breathing phase");
		assert_ne!(
			session_tile(&session(State::Waiting), None, false, true),
			session_tile(&session(State::Waiting), None, false, false)
		);
		assert_eq!(
			session_tile(&session(State::Done), None, false, true),
			session_tile(&session(State::Done), None, false, false),
			"only needs-you breathes"
		);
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
		let keys = strip(&t, Some("woke"), 3, false);
		assert_eq!(keys.len(), 3);
		let a = decode(&keys[0]);
		let c = decode(&keys[2]);
		assert!(a.contains("viewBox=\"0 0 144 144\""));
		assert!(c.contains("viewBox=\"288 0 144 144\""));
		assert!(a.contains("DESTRUCTIVE · woke · 1 of 2"));
		assert!(a.contains("rm -rf target"));
		let q = strip(
			&Takeover::Question {
				text: "A or B?".into(),
				options: vec![],
			},
			None,
			3,
			false,
		);
		assert!(decode(&q[1]).contains("CLAUDE ASKS"));
		let t = strip(
			&Takeover::Talk {
				phase: TalkView::Sending(2),
				text: "run it".into(),
				here: false,
				level: 0,
				queues: false,
			},
			Some("woke"),
			3,
			false,
		);
		let t = decode(&t[0]);
		assert!(t.contains("SENDING IN 2 s · woke") && t.contains("run it"));
	}

	#[test]
	fn quick_win_tiles_and_strips() {
		let tile = decode(&session_tile_with(
			&session(State::Working),
			None,
			false,
			false,
			Some("4m"),
			Some("then <push>"),
		));
		assert!(tile.contains(">4m<"));
		assert!(
			tile.contains("then &lt;push"),
			"queued text replaces the activity"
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
			)[0],
		);
		assert!(choice.contains("CLAUDE ASKS · PORT · 2 of 3 · woke"));
		assert!(choice.contains("Which port?"));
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
			)[0],
		);
		assert!(welcome.contains("WELCOME BACK · away 42m"));
		assert!(welcome.contains("2 done · 1 needs you"));
		let queues = decode(
			&strip(
				&Takeover::Talk {
					phase: TalkView::Sending(1),
					text: "x".into(),
					here: false,
					level: 0,
					queues: true,
				},
				Some("woke"),
				3,
				false,
			)[0],
		);
		assert!(queues.contains("QUEUES IN 1 s · woke busy"));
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
		assert!(plain.contains("SESSION 2/4") && plain.contains("Fix &lt;bug&gt;"));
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
					},
					None,
					3,
					false,
				)[0],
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
