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

pub(crate) fn escape(text: &str) -> String {
	text.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
}

/// Split a project name into at most two lines that fit a key.
pub(crate) fn wrap(name: &str) -> Vec<String> {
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

pub(crate) fn data_url(svg: &str) -> String {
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
	key_with(background, lines, sub, sub_colour, false)
}

/// `selected`: white frame (the big knob's current session).
fn key_with(
	background: &str,
	lines: &[String],
	sub: &str,
	sub_colour: &str,
	selected: bool,
) -> String {
	key_full(background, lines, sub, sub_colour, selected, None)
}

/// `corner`: small text top-right (menu page "1/2").
fn key_full(
	background: &str,
	lines: &[String],
	sub: &str,
	sub_colour: &str,
	selected: bool,
	corner: Option<&str>,
) -> String {
	let mut text = String::new();
	if let Some(corner) = corner {
		text.push_str(&format!(
			r##"<text x="132" y="24" font-size="18" fill="{sub_colour}" text-anchor="end" font-family="Segoe UI, sans-serif">{}</text>"##,
			escape(corner)
		));
	}
	if selected {
		text.push_str(r##"<rect x="4" y="4" width="136" height="136" rx="16" fill="none" stroke="#ffffff" stroke-width="8"/>"##);
	}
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

/// Words that say nothing on a 64 px key: articles and prepositions, plus chat filler from
/// titles that are really a first prompt ("Thanks, now fix the tests" -> "Fix").
const FILLER: &[&str] = &[
	"the", "a", "an", "to", "of", "for", "and", "or", "in", "on", "at", "by", "with", "from", "is",
	"it", "my", "me", "up", "la", "le", "de", "thanks", "thank", "thx", "ty", "please", "pls",
	"ok", "okay", "hi", "hey", "hello", "yes", "yeah", "yep", "no", "nope", "so", "now", "just",
	"also", "can", "could", "would", "should", "you", "your", "we", "us", "our", "i", "im", "i'm",
	"lets", "let's", "let", "do", "does", "did", "this", "that", "these", "those", "there", "here",
	"what", "how", "why", "its", "it's", "be", "are", "was", "will", "need", "want", "sure",
	"great", "cool", "nice", "perfect", "awesome", "good", "again", "still", "some", "all", "any",
	"more", "then", "but", "if", "as", "not",
];

/// The first `count` meaningful words of `text`, capitalised, punctuation trimmed and cut to
/// `max` chars each. Empty when the text has none.
pub(crate) fn meaningful_words(text: &str, count: usize, max: usize) -> Vec<String> {
	text.split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '.' | '/' | '\\' | ':'))
		.map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
		.filter(|w| w.chars().count() > 1 && !FILLER.contains(&w.to_lowercase().as_str()))
		.take(count)
		.map(|w| cap(w, max))
		.collect()
}

fn cap(w: &str, max: usize) -> String {
	let mut c = w.chars();
	let first: String = c
		.next()
		.map(|f| f.to_uppercase().collect())
		.unwrap_or_default();
	shorten(&(first + c.as_str()), max)
}

/// Verbs that open a prompt ("set up the deck relay") but don't name the work.
const VERBS: &[&str] = &[
	"set", "setup", "add", "fix", "make", "build", "run", "check", "look", "update", "change",
	"remove", "delete", "create", "write", "try", "use", "show", "give", "move", "put", "start",
	"stop", "open", "read", "find", "help", "explore", "review", "keep", "turn", "get", "go",
	"see", "tell", "ask", "work", "plan", "think", "merge", "push", "pull", "clean", "rename",
];

/// The strongest word of a prompt: among the first four meaningful words, the longest that isn't a
/// generic verb ("yes, set up the deck relay that ..." -> "Relay"). None when nothing qualifies.
pub(crate) fn strong_word(text: &str, max: usize) -> Option<String> {
	let words = meaningful_words(text, 4, usize::MAX);
	let mut best: Option<&String> = None;
	for w in &words {
		let chars = w.chars().count();
		if chars < 4 || VERBS.contains(&w.to_lowercase().as_str()) {
			continue;
		}
		if best.is_none_or(|b| chars > b.chars().count()) {
			best = Some(w);
		}
	}
	best.map(|w| shorten(w, max))
}

/// A readable phrase for a key: leading chat filler dropped ("yes, set up the deck relay that
/// reads..." -> "Set up the deck relay"), at most `max_words` words, first letter capitalised,
/// trailing punctuation trimmed. Empty when nothing is left.
pub(crate) fn phrase(text: &str, max_words: usize) -> String {
	let words: Vec<&str> = text
		.split_whitespace()
		.skip_while(|w| {
			let bare = w
				.trim_matches(|c: char| !c.is_alphanumeric())
				.to_lowercase();
			bare.is_empty() || FILLER.contains(&bare.as_str())
		})
		.take(max_words)
		.collect();
	let joined = words.join(" ");
	let trimmed = joined.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '?');
	cap(trimmed, usize::MAX)
}

/// [`meaningful_words`], falling back to the whole text cut to `max`
/// ("Review last test" -> ["Review", "Last"]).
pub(crate) fn short_words(text: &str, count: usize, max: usize) -> Vec<String> {
	let words = meaningful_words(text, count, max);
	if words.is_empty() {
		vec![cap(text.trim(), max)]
	} else {
		words
	}
}

pub(crate) fn shorten(text: &str, max: usize) -> String {
	if text.chars().count() > max {
		text.chars().take(max - 1).collect::<String>() + "…"
	} else {
		text.to_owned()
	}
}

/// `pending_tool`: a permission prompt is waiting on this session for that tool.
pub fn session_key(session: &Session, pending_tool: Option<&str>, selected: bool) -> String {
	let text_colour = if session.state == State::Waiting {
		"#1c1917"
	} else {
		"#e5e7eb"
	};
	let sub = match pending_tool {
		Some(tool) => format!("allow {}?", shorten(tool, 6)),
		None => label(session.state).to_owned(),
	};
	key_with(
		colour(session.state),
		&wrap(&session.name()),
		&sub,
		text_colour,
		selected,
	)
}

/// "Needs you" menu key: one session (or an empty slot), with the page in the corner.
pub fn menu_key(
	session: Option<&Session>,
	pending_tool: Option<&str>,
	page: Option<&str>,
) -> String {
	match session {
		Some(s) => {
			let text_colour = if s.state == State::Waiting {
				"#1c1917"
			} else {
				"#e5e7eb"
			};
			let sub = match pending_tool {
				Some(tool) => format!("allow {}?", shorten(tool, 6)),
				None => label(s.state).to_owned(),
			};
			key_full(
				colour(s.state),
				&wrap(&s.name()),
				&sub,
				text_colour,
				false,
				page,
			)
		}
		None => key_full("#111113", &[], "", "#71717a", false, page),
	}
}

/// Break text into key lines of at most `width` chars, at word boundaries where possible.
pub fn text_lines(text: &str, width: usize) -> Vec<String> {
	let mut lines: Vec<String> = Vec::new();
	let mut current = String::new();
	for word in text.split_whitespace() {
		let mut word: Vec<char> = word.chars().collect();
		while word.len() > width {
			if !current.is_empty() {
				lines.push(std::mem::take(&mut current));
			}
			lines.push(word.drain(..width).collect());
		}
		let word: String = word.into_iter().collect();
		if word.is_empty() {
			continue;
		}
		let len = current.chars().count();
		if len > 0 && len + 1 + word.chars().count() > width {
			lines.push(std::mem::take(&mut current));
		}
		if !current.is_empty() {
			current.push(' ');
		}
		current.push_str(&word);
	}
	if !current.is_empty() {
		lines.push(current);
	}
	lines
}

/// Lay `text` out for separate keys: lines of whole words at most `width` chars, `per_key` lines
/// per key, `keys` keys per page. A word up to `width + 2` stays whole on its own line (the
/// renderer shrinks that key to fit); a longer one is broken with a hyphen.
/// Returns pages -> keys -> lines; empty text gives one empty page.
pub fn key_pages(text: &str, width: usize, per_key: usize, keys: usize) -> Vec<Vec<Vec<String>>> {
	let width = width.max(2);
	let mut words: Vec<String> = Vec::new();
	for word in text.split_whitespace() {
		let mut chars: Vec<char> = word.chars().collect();
		while chars.len() > width + 2 {
			let head: String = chars.drain(..width + 1).collect();
			words.push(head + "-");
		}
		words.push(chars.into_iter().collect());
	}
	let mut lines: Vec<String> = Vec::new();
	let mut current = String::new();
	for word in words {
		let joined = current.chars().count() + 1 + word.chars().count();
		if !current.is_empty() && (joined > width || current.ends_with('-')) {
			lines.push(std::mem::take(&mut current));
		}
		if !current.is_empty() {
			current.push(' ');
		}
		current.push_str(&word);
	}
	if !current.is_empty() {
		lines.push(current);
	}
	let per_page = per_key.max(1) * keys.max(1);
	if lines.is_empty() {
		return vec![vec![]];
	}
	lines
		.chunks(per_page)
		.map(|page| page.chunks(per_key.max(1)).map(|k| k.to_vec()).collect())
		.collect()
}

/// F4 title line: spread `text` over `keys` keys (two lines each), in order.
pub fn title_line(text: &str, keys: usize, colour_of: &str) -> Vec<String> {
	const PER_KEY: usize = 2;
	let mut lines = text_lines(text, 9);
	let capacity = keys * PER_KEY;
	if lines.len() > capacity && capacity > 0 {
		lines.truncate(capacity);
		let last = lines.last_mut().unwrap();
		*last = shorten(&format!("{last}…"), 9);
	}
	(0..keys)
		.map(|k| {
			let chunk: Vec<String> = lines
				.iter()
				.skip(k * PER_KEY)
				.take(PER_KEY)
				.cloned()
				.collect();
			key(colour_of, &chunk, "", "#000")
		})
		.collect()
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

/// F6 Send Text key: the start of the text, and whether it sends or only types.
pub fn send_key(text: &str, enter: bool) -> String {
	let mut lines = text_lines(text, 9);
	if lines.is_empty() {
		return key(
			"#18181b",
			&["Send".to_owned(), "text".to_owned()],
			"set text",
			"#f59e0b",
		);
	}
	if lines.len() > 2 {
		lines.truncate(2);
		lines[1] = shorten(&format!("{}…", lines[1]), 9);
	}
	key(
		"#1e1b4b",
		&lines,
		if enter { "send" } else { "type" },
		"#a5b4fc",
	)
}

/// F5 launch key: the project, and the start of the prompt if there is one.
pub fn launch_key(project: &str, prompt: &str) -> String {
	let mut lines = wrap(project);
	if !prompt.trim().is_empty() {
		lines.truncate(1);
		let first = text_lines(prompt, 9).into_iter().next().unwrap_or_default();
		lines.push(shorten(&first, 9));
	}
	key("#052e16", &lines, "new session", "#86efac")
}

/// Background for a "percent used" number.
fn pct_background(pct: u8) -> &'static str {
	if pct >= 80 {
		"#7f1d1d"
	} else if pct >= 50 {
		"#78350f"
	} else {
		"#14532d"
	}
}

/// F9 usage key. `view` 0: the running 5-hour block (cost, tokens, time to reset);
/// 1: today; 2: last 7 days. `plan`: the app's plan % when it's fresh, shown and used for
/// the colour.
pub fn usage_key(
	view: usize,
	summary: &crate::logusage::Summary,
	plan: Option<&crate::usage::Usage>,
	now_ms: u64,
) -> String {
	use crate::logusage::{count, left, money};
	match view {
		0 => {
			let five = plan.and_then(|p| p.five_hour);
			let Some(b) = &summary.block else {
				let mut lines = vec!["5h idle".to_owned()];
				if let Some(p) = five {
					lines.push(format!("{p}%"));
				}
				return key("#18181b", &lines, "no session", "#a1a1aa");
			};
			let lines = match five {
				Some(p) => vec![format!("5h {p}%"), money(b.totals.cost_usd)],
				None => vec![money(b.totals.cost_usd), count(b.totals.total_tokens)],
			};
			let background = five.map_or("#1e3a8a", pct_background);
			let sub = format!("↻ {}", left(b.end_ms.saturating_sub(now_ms)));
			key(background, &lines, &sub, "#e4e4e7")
		}
		1 => key(
			"#27272a",
			&["today".to_owned(), money(summary.today.cost_usd)],
			&format!("{} tok", count(summary.today.total_tokens)),
			"#e4e4e7",
		),
		_ => {
			let week = plan.and_then(|p| p.week);
			let sub = match week {
				Some(p) => format!("plan {p}%"),
				None => format!("{} tok", count(summary.week.total_tokens)),
			};
			key(
				week.map_or("#27272a", pct_background),
				&["7 days".to_owned(), money(summary.week.cost_usd)],
				&sub,
				"#e4e4e7",
			)
		}
	}
}

/// F10 answer key: option `index` of Claude's question. `None` = no question;
/// `Some(None)` = the question has fewer options.
pub fn answer_key(index: usize, option: Option<Option<&str>>) -> String {
	let n = format!("{}", index + 1);
	match option {
		Some(Some(text)) => {
			let mut lines = text_lines(text, 9);
			if lines.len() > 2 {
				lines.truncate(2);
				lines[1] = shorten(&format!("{}…", lines[1]), 9);
			}
			key("#b45309", &lines, &format!("answer {n}"), "#fef3c7")
		}
		Some(None) => key("#18181b", &[], "", "#000"),
		None => key("#18181b", &[n], "no question", "#71717a"),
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
			title: None,
			topic: None,
			activity: None,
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
		};
		let svg = decode(&session_key(&s, None, false));
		assert!(decode(&session_key(&s, None, true)).contains("stroke-width"));
		assert!(decode(&session_key(&s, Some("Bash"), false)).contains("allow Bash?"));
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
	fn text_lines_wrap_words() {
		assert_eq!(
			text_lines("Fix the login page tests", 9),
			["Fix the", "login", "page", "tests"]
		);
		assert_eq!(
			text_lines("averyveryverylongword x", 9),
			["averyvery", "verylongw", "ord x"]
		);
		assert!(text_lines("", 9).is_empty());
	}

	#[test]
	fn title_line_spreads_over_keys() {
		let keys = title_line("Fix the login page tests and more words here", 2, "#111");
		assert_eq!(keys.len(), 2);
		let second = decode(&keys[1]);
		assert!(second.contains("page") && second.contains("…"));
		assert!(decode(&keys[0]).contains("Fix the"));
		assert_eq!(title_line("hi", 3, "#111").len(), 3);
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
	fn key_pages_keep_words_whole() {
		let pages = key_pages(
			"Poetools: Partly. Life and mana flasks do belong under Gear",
			7,
			3,
			3,
		);
		let all: Vec<&String> = pages.iter().flatten().flatten().collect();
		assert_eq!(all[0], "Poetools:");
		assert!(all.iter().all(|l| l.chars().count() <= 9), "{all:?}");
		let long = key_pages("Internationalisation", 7, 3, 3);
		assert_eq!(long[0][0], ["Internat-", "ionalisa-", "tion"]);
		assert!(all.contains(&&"Partly.".to_owned()));
		assert!(all.contains(&&"Gear".to_owned()));
		assert_eq!(pages[0].len(), 3, "three keys on page one");
		assert!(pages.len() >= 2, "overflow pages");
		assert_eq!(key_pages("", 7, 3, 3), vec![Vec::<Vec<String>>::new()]);
	}

	#[test]
	fn short_words_pick_meaningful_words() {
		assert_eq!(
			short_words("Review last test Nev", 2, 7),
			["Review", "Last"]
		);
		assert_eq!(short_words("Review la test", 2, 7), ["Review", "Test"]);
		assert_eq!(
			short_words("fix the safari-export bug", 2, 7),
			["Fix", "Safari"]
		);
		assert_eq!(short_words("Internationalisation", 1, 7), ["Intern…"]);
		assert_eq!(short_words("aideck", 2, 7), ["Aideck"]);
		assert_eq!(short_words("a", 2, 7), ["A"]);
		assert_eq!(
			short_words("Thanks! Now fix the flaky tests", 1, 7),
			["Fix"]
		);
		assert_eq!(short_words("Partly. ok", 1, 7), ["Partly"]);
		assert!(meaningful_words("thanks so much", 1, 7) == ["Much"]);
		assert!(meaningful_words("ok thanks!", 1, 7).is_empty());
		assert_eq!(
			strong_word("yes, set up the deck relay that reads threads", 7).as_deref(),
			Some("Relay")
		);
		assert_eq!(strong_word("fix it", 7), None);
		assert_eq!(
			phrase("yes, set up the deck relay that reads threads", 5),
			"Set up the deck relay"
		);
		assert_eq!(phrase("ok thanks!", 5), "");
		assert_eq!(
			phrase("review last test, then merge.", 5),
			"Review last test, then merge"
		);
		assert_eq!(strong_word("ok thanks", 7), None);
		assert_eq!(short_words("", 2, 7), [""]);
	}

	#[test]
	fn wraps_long_names() {
		assert_eq!(wrap("aideck"), ["aideck"]);
		assert_eq!(wrap("woke-poe-trade"), ["woke-", "poe-trade"]);
		let w = wrap("averyveryverylongprojectname");
		assert_eq!(w.len(), 2);
		assert!(w.iter().all(|l| l.chars().count() <= 9));
	}

	#[test]
	fn send_keys_show_text_and_mode() {
		let svg = decode(&send_key("run the tests and fix what fails", true));
		assert!(svg.contains("run the") && svg.contains("send"));
		assert!(svg.contains("…"), "long text is cut");
		assert!(decode(&send_key("lgtm", false)).contains("type"));
		assert!(decode(&send_key("  ", true)).contains("set text"));
	}

	#[test]
	fn launch_keys_show_project_and_prompt() {
		let svg = decode(&launch_key("aideck", "review open PRs"));
		assert!(svg.contains("aideck") && svg.contains("review") && svg.contains("new session"));
		assert!(decode(&launch_key("woke-poe-trade", "")).contains("poe-trade"));
	}

	#[test]
	fn usage_keys_show_block_today_and_week() {
		use crate::logusage::{Block, Summary, Totals};
		let totals = Totals {
			total_tokens: 1_234_567,
			cost_usd: 4.21,
			requests: 3,
			..Totals::default()
		};
		let mut s = Summary {
			block: Some(Block {
				start_ms: 0,
				end_ms: 112 * 60_000,
				totals: totals.clone(),
				..Block::default()
			}),
			today: totals.clone(),
			week: totals,
			..Summary::default()
		};
		let svg = decode(&usage_key(0, &s, None, 0));
		assert!(svg.contains("$4.21") && svg.contains("1.2M") && svg.contains("1h52m"));
		let plan = crate::usage::Usage {
			five_hour: Some(85),
			week: Some(32),
			at_ms: 0,
		};
		let svg = decode(&usage_key(0, &s, Some(&plan), 0));
		assert!(svg.contains("5h 85%") && svg.contains("#7f1d1d"));
		assert!(decode(&usage_key(1, &s, None, 0)).contains("today"));
		let svg = decode(&usage_key(2, &s, Some(&plan), 0));
		assert!(svg.contains("7 days") && svg.contains("plan 32%"));
		s.block = None;
		assert!(decode(&usage_key(0, &s, None, 0)).contains("5h idle"));
	}

	#[test]
	fn answer_keys_show_options() {
		let svg = decode(&answer_key(0, Some(Some("Yes, merge it now"))));
		assert!(svg.contains("Yes,") && svg.contains("answer 1"));
		assert!(decode(&answer_key(2, None)).contains("no question"));
		assert!(!decode(&answer_key(2, Some(None))).contains("answer"));
	}

	#[test]
	fn menu_keys_show_page() {
		let mut store = crate::sessions::Store::default();
		store.apply(
			&crate::sessions::HookEvent {
				hook_event_name: "Stop".into(),
				session_id: "a".into(),
				cwd: "/x/aideck".into(),
				..Default::default()
			},
			Instant::now(),
		);
		let svg = decode(&menu_key(store.sessions().first(), None, Some("1/2")));
		assert!(svg.contains("aideck") && svg.contains("done") && svg.contains("1/2"));
		assert!(!decode(&menu_key(None, None, None)).contains("1/2"));
	}
}
