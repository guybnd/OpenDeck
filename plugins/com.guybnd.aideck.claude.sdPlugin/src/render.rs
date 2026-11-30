//! Key images as SVG data URLs (OpenDeck rasterises them and draws them on the device).

use crate::sessions::{Session, State};

pub fn colour(state: State) -> &'static str {
	match state {
		State::Idle => "#3f3f46",
		State::Working => "#2563eb",
		State::Waiting => "#f59e0b",
		State::Done => "#16a34a",
	}
}

pub fn label(state: State) -> &'static str {
	match state {
		State::Idle => "idle",
		State::Working => "working",
		State::Waiting => "needs you",
		State::Done => "done",
	}
}

fn escape(text: &str) -> String {
	text.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
}

/// Split a project name into at most two lines that fit a key.
fn wrap(name: &str) -> Vec<String> {
	const MAX: usize = 9;
	let chars: Vec<char> = name.chars().collect();
	if chars.len() <= MAX {
		return vec![name.to_owned()];
	}
	// Prefer breaking at a separator near the middle.
	let split = (2..chars.len() - 1)
		.filter(|&i| matches!(chars[i - 1], '-' | '_' | '.' | ' '))
		.filter(|&i| i <= MAX && chars.len() - i <= MAX)
		.min_by_key(|&i| i.abs_diff(chars.len() / 2))
		.unwrap_or(MAX);
	let first: String = chars[..split].iter().collect();
	let mut second: String = chars[split..].iter().collect();
	if second.chars().count() > MAX {
		second = second.chars().take(MAX - 1).collect::<String>() + "…";
	}
	vec![first.trim_end_matches([' ']).to_owned(), second]
}

fn data_url(svg: &str) -> String {
	let mut out = String::from("data:image/svg+xml,");
	for b in svg.bytes() {
		match b {
			b'A'..=b'Z'
			| b'a'..=b'z'
			| b'0'..=b'9'
			| b'-'
			| b'_'
			| b'.'
			| b'~'
			| b' '
			| b'='
			| b':'
			| b'/'
			| b','
			| b'('
			| b')'
			| b';' => out.push(b as char),
			_ => out.push_str(&format!("%{b:02X}")),
		}
	}
	out
}

fn key(background: &str, lines: &[String], sub: &str, sub_colour: &str) -> String {
	let mut text = String::new();
	let top = if lines.len() > 1 { 56 } else { 72 };
	for (i, line) in lines.iter().enumerate() {
		text.push_str(&format!(
			r##"<text x="72" y="{}" font-size="26" font-weight="700" fill="#fff" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text>"##,
			top + i as i32 * 30,
			escape(line)
		));
	}
	let svg = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="{background}"/>{text}<text x="72" y="124" font-size="20" fill="{sub_colour}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text></svg>"##,
		escape(sub)
	);
	data_url(&svg)
}

fn shorten(text: &str, max: usize) -> String {
	if text.chars().count() > max {
		text.chars().take(max - 1).collect::<String>() + "…"
	} else {
		text.to_owned()
	}
}

/// `pending_tool`: a permission prompt is waiting on this session for that tool.
pub fn session_key(session: &Session, pending_tool: Option<&str>) -> String {
	let text_colour = if session.state == State::Waiting {
		"#1c1917"
	} else {
		"#e5e7eb"
	};
	let sub = match pending_tool {
		Some(tool) => format!("allow {}?", shorten(tool, 6)),
		None => label(session.state).to_owned(),
	};
	key(
		colour(session.state),
		&wrap(&session.name()),
		&sub,
		text_colour,
	)
}

/// "Who needs me" key: how many sessions are waiting / done.
pub fn needs_key(waiting: usize, done: usize) -> String {
	if waiting > 0 {
		key(
			colour(State::Waiting),
			&[format!("{waiting}")],
			if waiting == 1 {
				"needs you"
			} else {
				"need you"
			},
			"#1c1917",
		)
	} else if done > 0 {
		key(colour(State::Done), &[format!("{done}")], "done", "#e5e7eb")
	} else {
		key(
			"#111113",
			&["All".to_owned(), "clear".to_owned()],
			"nobody waiting",
			"#52525b",
		)
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecisionKind {
	Allow,
	Deny,
	Always,
}

/// Allow / Deny / Always keys. `pending`: (session name, what it wants to do).
pub fn decision_key(kind: DecisionKind, pending: Option<(&str, &str)>) -> String {
	let (title, colour) = match kind {
		DecisionKind::Allow => ("Allow", "#16a34a"),
		DecisionKind::Deny => ("Deny", "#dc2626"),
		DecisionKind::Always => ("Always", "#0d9488"),
	};
	match pending {
		Some((session, what)) => key(
			colour,
			&[title.to_owned(), shorten(session, 9)],
			&shorten(what, 12),
			"#f8fafc",
		),
		None => key("#111113", &[title.to_owned()], "nothing asked", "#52525b"),
	}
}

pub fn empty_key(hooks_installed: bool) -> String {
	if hooks_installed {
		key("#111113", &["Claude".to_owned()], "no session", "#71717a")
	} else {
		key(
			"#111113",
			&["Set up".to_owned(), "hooks".to_owned()],
			"see settings",
			"#f59e0b",
		)
	}
}

/// Mute state for speaker/mic keys.
pub fn audio_key(mic: bool, muted: bool) -> String {
	let name = if mic { "Mic" } else { "Sound" };
	if muted {
		key("#7f1d1d", &[name.to_owned()], "muted", "#fecaca")
	} else {
		key("#18181b", &[name.to_owned()], "on", "#86efac")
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

	#[test]
	fn session_key_has_colour_name_and_state() {
		let s = Session {
			id: "x".into(),
			cwd: "E:\\Git\\a<b>&c".into(),
			state: State::Waiting,
			last_event: Instant::now(),
		};
		let svg = decode(&session_key(&s, None));
		assert!(decode(&session_key(&s, Some("Bash"))).contains("allow Bash?"));
		assert!(svg.starts_with("<svg"));
		assert!(svg.contains(colour(State::Waiting)));
		assert!(svg.contains("a&lt;b&gt;&amp;c"));
		assert!(svg.contains("needs you"));
	}

	#[test]
	fn data_url_has_no_raw_hash_or_quote() {
		let url = empty_key(true);
		let body = url.strip_prefix("data:image/svg+xml,").unwrap();
		assert!(!body.contains('#') && !body.contains('"') && !body.contains('<'));
	}

	#[test]
	fn needs_key_counts() {
		assert!(decode(&needs_key(2, 1)).contains("need you"));
		assert!(decode(&needs_key(0, 1)).contains("done"));
		assert!(decode(&needs_key(0, 0)).contains("nobody waiting"));
	}

	#[test]
	fn decision_keys_show_what_is_asked() {
		let svg = decode(&decision_key(
			DecisionKind::Deny,
			Some(("aideck", "rm -rf build && cargo")),
		));
		assert!(svg.contains("Deny") && svg.contains("aideck") && svg.contains("rm -rf buil…"));
		assert!(decode(&decision_key(DecisionKind::Allow, None)).contains("nothing asked"));
	}

	#[test]
	fn wraps_long_names() {
		assert_eq!(wrap("aideck"), ["aideck"]);
		assert_eq!(wrap("woke-poe-trade"), ["woke-", "poe-trade"]);
		let w = wrap("averyveryverylongprojectname");
		assert_eq!(w.len(), 2);
		assert!(w.iter().all(|l| l.chars().count() <= 9));
	}
}
