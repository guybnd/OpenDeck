//! On startup, bring back the sessions that were live before the plugin (re)started, from Claude Code's own
//! JSONL transcripts (local files, no network). Hooks only tell us about sessions as they act, so without
//! this an app restart shows an empty board until each session does something.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::prompt_text::human_text;
use crate::sessions::State;
use crate::turns;

/// Transcripts touched this recently are restored.
pub const MAX_AGE: Duration = Duration::from_secs(3 * 60 * 60);
/// At most this many (newest first).
pub const MAX_SESSIONS: usize = 24;
/// A turn that ended this recently comes back as done (unread); older ones as idle.
const DONE_WITHIN: Duration = Duration::from_secs(30 * 60);
/// Mid-turn and written this recently: still working. Older mid-turn ones were interrupted: idle.
const WORKING_WITHIN: Duration = Duration::from_secs(2 * 60);

#[derive(Debug, PartialEq)]
pub struct Restored {
	pub id: String,
	pub cwd: String,
	pub state: State,
	/// First prompt you typed.
	pub topic: Option<String>,
	/// Last prompt you typed.
	pub prompt: Option<String>,
	pub reply: Option<String>,
	/// Time since the transcript was last written.
	pub age: Duration,
}

/// What a transcript says about its session, given how long ago it was last written.
pub fn from_transcript(id: &str, jsonl: &str, age: Duration) -> Option<Restored> {
	let lines: Vec<Value> = jsonl
		.lines()
		.filter_map(|l| serde_json::from_str::<Value>(l).ok())
		.filter(|l| l.get("isSidechain").and_then(Value::as_bool) != Some(true))
		.collect();
	let cwd = lines
		.iter()
		.rev()
		.find_map(|l| l.get("cwd").and_then(Value::as_str))?
		.to_owned();
	let prompts: Vec<String> = lines
		.iter()
		.filter(|l| turns::is_prompt(l))
		.filter_map(|l| human_text(&prompt_text(l)?))
		.collect();
	// Never prompted (a session opened and left): nothing to show.
	let last_prompt = prompts.last()?.clone();
	let ended = lines
		.iter()
		.rev()
		.find(|l| {
			matches!(
				l.get("type").and_then(Value::as_str),
				Some("user" | "assistant")
			)
		})
		.is_some_and(turn_over);
	let state = match (ended, age) {
		(true, a) if a < DONE_WITHIN => State::Done,
		(false, a) if a < WORKING_WITHIN => State::Working,
		_ => State::Idle,
	};
	Some(Restored {
		id: id.to_owned(),
		cwd,
		state,
		topic: prompts.first().map(|p| crate::sessions::one_line(p, 40)),
		prompt: Some(crate::sessions::one_line(&last_prompt, 200)),
		reply: turns::last_reply(jsonl),
		age,
	})
}

/// The last message ends the turn: Claude wrote text and asked for no tool.
fn turn_over(line: &Value) -> bool {
	if line.get("type").and_then(Value::as_str) != Some("assistant") {
		return false;
	}
	let Some(blocks) = line.pointer("/message/content").and_then(Value::as_array) else {
		return false;
	};
	!blocks
		.iter()
		.any(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
}

fn prompt_text(line: &Value) -> Option<String> {
	match line.pointer("/message/content")? {
		Value::String(s) => Some(s.clone()),
		Value::Array(blocks) => {
			let text: Vec<&str> = blocks
				.iter()
				.filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
				.filter_map(|b| b.get("text").and_then(Value::as_str))
				.collect();
			(!text.is_empty()).then(|| text.join("\n"))
		}
		_ => None,
	}
}

/// Recent main-session transcripts under `roots` (`<root>/<project>/<session-id>.jsonl`), newest first.
fn recent_transcripts(roots: &[PathBuf], now: SystemTime) -> Vec<(PathBuf, Duration)> {
	let mut out = Vec::new();
	for root in roots {
		let Ok(projects) = std::fs::read_dir(root) else {
			continue;
		};
		for project in projects.flatten().filter(|e| e.path().is_dir()) {
			let Ok(files) = std::fs::read_dir(project.path()) else {
				continue;
			};
			for f in files.flatten() {
				let path = f.path();
				if path.extension().is_none_or(|x| x != "jsonl") {
					continue;
				}
				let Some(age) = f
					.metadata()
					.and_then(|m| m.modified())
					.ok()
					.and_then(|t| now.duration_since(t).ok())
				else {
					continue;
				};
				if age < MAX_AGE {
					out.push((path, age));
				}
			}
		}
	}
	out.sort_by_key(|(_, age)| *age);
	out.truncate(MAX_SESSIONS);
	out
}

fn session_id(path: &Path) -> Option<String> {
	path.file_stem().map(|s| s.to_string_lossy().into_owned())
}

/// Sessions to bring back, read from the transcripts on disk.
pub fn scan() -> Vec<Restored> {
	recent_transcripts(&crate::logusage::roots(), SystemTime::now())
		.into_iter()
		.filter_map(|(path, age)| {
			let id = session_id(&path)?;
			let tail = turns::read_tail(path.to_str()?)?;
			from_transcript(&id, &tail, age)
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	const PROMPT: &str =
		r#"{"type":"user","cwd":"E:\\Git\\aideck","message":{"content":"fix the deck dropout"}}"#;
	const TOOL: &str = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","name":"Bash"}]}}"#;
	const RESULT: &str =
		r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#;
	const REPLY: &str = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Fixed it: keep-alive added."}]}}"#;

	fn transcript(lines: &[&str]) -> String {
		lines.join("\n")
	}

	#[test]
	fn finished_turns_come_back_done_then_idle() {
		let t = transcript(&[PROMPT, TOOL, RESULT, REPLY]);
		let r = from_transcript("s1", &t, Duration::from_secs(60)).unwrap();
		assert_eq!(r.state, State::Done);
		assert_eq!(r.cwd, "E:\\Git\\aideck");
		assert_eq!(r.topic.as_deref(), Some("fix the deck dropout"));
		assert_eq!(r.reply.as_deref(), Some("Fixed it: keep-alive added."));
		let old = from_transcript("s1", &t, Duration::from_secs(3600)).unwrap();
		assert_eq!(old.state, State::Idle);
	}

	#[test]
	fn mid_turn_is_working_only_while_fresh() {
		let t = transcript(&[PROMPT, TOOL]);
		assert_eq!(
			from_transcript("s", &t, Duration::from_secs(10))
				.unwrap()
				.state,
			State::Working
		);
		assert_eq!(
			from_transcript("s", &t, Duration::from_secs(600))
				.unwrap()
				.state,
			State::Idle
		);
	}

	#[test]
	fn envelopes_and_empty_sessions() {
		let wake = r#"{"type":"user","cwd":"/x","message":{"content":"<task-notification><task-id>a</task-id></task-notification>"}}"#;
		assert_eq!(
			from_transcript("s", wake, Duration::ZERO),
			None,
			"no human prompt"
		);
		let t = transcript(&[PROMPT, wake, REPLY]);
		let r = from_transcript("s", &t, Duration::ZERO).unwrap();
		assert_eq!(
			r.prompt.as_deref(),
			Some("fix the deck dropout"),
			"notifications aren't your prompt"
		);
	}

	#[test]
	fn finds_recent_transcripts_newest_first() {
		let root = std::env::temp_dir().join(format!("aideck-restore-{}", std::process::id()));
		let project = root.join("E--Git-aideck");
		std::fs::create_dir_all(project.join("sub")).unwrap();
		std::fs::write(project.join("a.jsonl"), PROMPT).unwrap();
		std::fs::write(project.join("notes.txt"), "x").unwrap();
		std::fs::write(project.join("sub").join("deep.jsonl"), PROMPT).unwrap();
		let found = recent_transcripts(
			std::slice::from_ref(&root),
			SystemTime::now() + Duration::from_secs(5),
		);
		assert_eq!(found.len(), 1);
		assert_eq!(session_id(&found[0].0).as_deref(), Some("a"));
		let later =
			recent_transcripts(std::slice::from_ref(&root), SystemTime::now() + MAX_AGE * 2);
		assert!(later.is_empty());
		std::fs::remove_dir_all(&root).ok();
	}
}
