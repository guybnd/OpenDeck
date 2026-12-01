//! Turn tokens and short durations. Tokens of the last finished turn are read from the
//! session's own JSONL transcript (local file, no network) for /claude/status. Session keys no
//! longer show them: at 64 px they were unreadable.

use std::collections::HashSet;
use std::time::Duration;

use serde_json::Value;

/// Only the tail of a long transcript is read: a turn rarely writes more than this.
const MAX_TAIL: u64 = 8 * 1024 * 1024;

/// Tokens the last turn used: from the last prompt you typed to the end of the file.
/// Counts input, cache writes and output; cache reads are left out (they are the whole context
/// re-read on every call, so they dwarf everything and say little about the turn).
pub fn last_turn_tokens(jsonl: &str) -> Option<u64> {
	let lines: Vec<Value> = jsonl
		.lines()
		.filter_map(|l| serde_json::from_str::<Value>(l).ok())
		.collect();
	let start = lines.iter().rposition(is_prompt)?;
	let mut seen = HashSet::new();
	let mut total = 0u64;
	let mut any = false;
	for line in &lines[start + 1..] {
		if line.get("type").and_then(Value::as_str) != Some("assistant") {
			continue;
		}
		let message = line.get("message");
		let Some(usage) = message.and_then(|m| m.get("usage")) else {
			continue;
		};
		// One API message is written as several lines (one per content block) repeating its usage.
		let id = message
			.and_then(|m| m.get("id"))
			.and_then(Value::as_str)
			.map(str::to_owned)
			.unwrap_or_else(|| line.get("uuid").map(Value::to_string).unwrap_or_default());
		if !seen.insert(id) {
			continue;
		}
		let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
		total += n("input_tokens") + n("cache_creation_input_tokens") + n("output_tokens");
		any = true;
	}
	any.then_some(total)
}

/// A prompt you typed (not a tool result, not a meta/command line).
pub fn is_prompt(line: &Value) -> bool {
	if line.get("type").and_then(Value::as_str) != Some("user")
		|| line.get("isMeta").and_then(Value::as_bool) == Some(true)
		|| line.get("isSidechain").and_then(Value::as_bool) == Some(true)
	{
		return false;
	}
	match line.pointer("/message/content") {
		Some(Value::String(_)) => true,
		Some(Value::Array(blocks)) => {
			!blocks.is_empty()
				&& blocks
					.iter()
					.all(|b| b.get("type").and_then(Value::as_str) != Some("tool_result"))
		}
		_ => false,
	}
}

/// The transcript's tail (whole lines only), or None if unreadable.
pub fn read_tail(path: &str) -> Option<String> {
	use std::io::{Read, Seek, SeekFrom};
	let mut file = std::fs::File::open(path).ok()?;
	let len = file.metadata().ok()?.len();
	let skip = len.saturating_sub(MAX_TAIL);
	file.seek(SeekFrom::Start(skip)).ok()?;
	let mut bytes = Vec::new();
	file.read_to_end(&mut bytes).ok()?;
	let text = String::from_utf8_lossy(&bytes).into_owned();
	// Started mid-line: drop the partial first line.
	Some(if skip > 0 {
		text.split_once('\n')
			.map(|(_, rest)| rest.to_owned())
			.unwrap_or_default()
	} else {
		text
	})
}

/// Read the transcript (tail) and count. None if unreadable or no turn found.
#[cfg(test)]
pub fn read_last_turn_tokens(path: &str) -> Option<u64> {
	last_turn_tokens(&read_tail(path)?)
}

/// Mission Control: the start of Claude's last reply in the turn (its final text block), as plain text.
pub fn last_reply(jsonl: &str) -> Option<String> {
	let lines: Vec<Value> = jsonl
		.lines()
		.filter_map(|l| serde_json::from_str::<Value>(l).ok())
		.collect();
	let start = lines.iter().rposition(is_prompt).map_or(0, |i| i + 1);
	lines[start..]
		.iter()
		.rev()
		.filter(|l| {
			l.get("type").and_then(Value::as_str) == Some("assistant")
				&& l.get("isSidechain").and_then(Value::as_bool) != Some(true)
		})
		.filter_map(|l| l.pointer("/message/content")?.as_array().cloned())
		.flat_map(|blocks| blocks.into_iter().rev())
		.filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
		.filter_map(|b| b.get("text").and_then(Value::as_str).map(plain))
		.find(|t| !t.is_empty())
}

/// Markdown to one plain line: drop heading/list/emphasis/code marks, keep the words.
fn plain(md: &str) -> String {
	let mut out = Vec::new();
	for line in md.lines() {
		let line = line.trim();
		if line.starts_with("```")
			|| line.starts_with('|')
			|| line.chars().all(|c| matches!(c, '-' | '*' | '_' | ' '))
		{
			continue;
		}
		let line = line
			.trim_start_matches(['#', '>', ' '])
			.trim_start_matches("- ")
			.trim_start_matches("* ");
		out.push(line.replace("**", "").replace("__", "").replace('`', ""));
	}
	crate::sessions::one_line(&out.join(" "), REPLY_MAX)
}

const REPLY_MAX: usize = 280;

/// "<1m", "4m", "1h05".
pub fn short_duration(d: Duration) -> String {
	let mins = d.as_secs() / 60;
	match mins {
		0 => "<1m".to_owned(),
		1..60 => format!("{mins}m"),
		_ => format!("{}h{:02}", mins / 60, mins % 60),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const T: &str = r#"{"type":"user","message":{"role":"user","content":"old prompt"}}
{"type":"assistant","message":{"id":"m0","usage":{"input_tokens":999,"output_tokens":999}}}
{"type":"user","message":{"role":"user","content":[{"type":"text","text":"run the tests"}]}}
{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":10,"cache_creation_input_tokens":200,"cache_read_input_tokens":50000,"output_tokens":30}}}
{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":10,"cache_creation_input_tokens":200,"cache_read_input_tokens":50000,"output_tokens":30}}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"ok"}]}}
{"type":"user","isMeta":true,"message":{"role":"user","content":"<command>"}}
not json
{"type":"assistant","message":{"id":"m2","usage":{"input_tokens":5,"output_tokens":1000}}}
"#;

	#[test]
	fn counts_the_last_turn_once_per_message() {
		assert_eq!(last_turn_tokens(T), Some(10 + 200 + 30 + 5 + 1000));
		assert_eq!(last_turn_tokens(""), None);
		assert_eq!(
			last_turn_tokens(r#"{"type":"user","message":{"content":"hi"}}"#),
			None,
			"no answer yet"
		);
	}

	#[test]
	fn reads_files_and_tails() {
		let path = std::env::temp_dir().join(format!("aideck-turns-{}.jsonl", std::process::id()));
		std::fs::write(&path, T).unwrap();
		assert_eq!(read_last_turn_tokens(path.to_str().unwrap()), Some(1245));
		let _ = std::fs::remove_file(&path);
		assert_eq!(read_last_turn_tokens("/no/such/file"), None);
	}

	#[test]
	fn last_reply_is_the_final_text_of_the_turn() {
		let jsonl = [
			r###"{"type":"user","message":{"content":"fix it"}}"###,
			r###"{"type":"assistant","message":{"id":"a","content":[{"type":"text","text":"Looking."},{"type":"tool_use","name":"Bash"}]}}"###,
			r###"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"###,
			r###"{"type":"assistant","message":{"id":"b","content":[{"type":"text","text":"## Done\n\n**Fixed** the `deck` dropout.\n- added keep-alive"}]}}"###,
		]
		.join("\n");
		assert_eq!(
			last_reply(&jsonl).as_deref(),
			Some("Done Fixed the deck dropout. added keep-alive")
		);
		assert_eq!(
			last_reply(r#"{"type":"user","message":{"content":"hi"}}"#),
			None
		);
	}

	#[test]
	fn short_forms() {
		assert_eq!(short_duration(Duration::from_secs(59)), "<1m");
		assert_eq!(short_duration(Duration::from_secs(4 * 60 + 5)), "4m");
		assert_eq!(short_duration(Duration::from_secs(65 * 60)), "1h05");
	}
}
