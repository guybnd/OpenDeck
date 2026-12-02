//! Claude desktop app glue: map a hook `session_id` (Claude Code CLI uuid) to the desktop app's
//! `local_<id>` session and build the `claude://` link that opens it.
//!
//! Undocumented, found in the app's router (desktop 6.28899): `claude://code/continue?session=local_<id>`.
//! The app keeps one JSON per Code session under
//! `%LOCALAPPDATA%\Claude-Data\<package>\claude-code-sessions\<account>\<org>\local_*.json`
//! (MSIX) or `%APPDATA%\Claude\claude-code-sessions\...`, each with a `cliSessionId` field.
//! If anything here doesn't match, callers fall back to just focusing the app.

use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 5;

fn roots() -> Vec<PathBuf> {
	let mut roots = Vec::new();
	if let Some(local) = std::env::var_os("LOCALAPPDATA") {
		let data = PathBuf::from(local).join("Claude-Data");
		if let Ok(entries) = std::fs::read_dir(&data) {
			for e in entries.flatten() {
				roots.push(e.path().join("claude-code-sessions"));
			}
		}
		roots.push(data.join("claude-code-sessions"));
	}
	if let Some(roaming) = std::env::var_os("APPDATA") {
		roots.push(
			PathBuf::from(roaming)
				.join("Claude")
				.join("claude-code-sessions"),
		);
	}
	roots.into_iter().filter(|r| r.is_dir()).collect()
}

/// A Code session as the desktop app knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopSession {
	/// `local_<id>`, for [`continue_url`].
	pub local_id: String,
	/// The title the app shows in its sidebar.
	pub title: Option<String>,
	/// fork: `claude://code/project/<chan>?thread=<cmsg>` when this session is a project thread
	/// run on this PC by Remote Control. Opening the bare session there shows raw relay
	/// messages, so the deck opens the thread instead.
	pub thread_url: Option<String>,
}

impl DesktopSession {
	/// fork: the project thread's `cmsg_` id, when this session runs one.
	pub fn thread_id(&self) -> Option<String> {
		let url = self.thread_url.as_deref()?;
		Some(url[url.find("?thread=")? + 8..].to_owned()).filter(|t| t.starts_with("cmsg_"))
	}

	/// Where a press goes: the project thread if it is one, else the session.
	pub fn url(&self) -> String {
		self.thread_url
			.clone()
			.unwrap_or_else(|| continue_url(&self.local_id))
	}
}

/// First `<prefix><alphanumerics>` id in `text`.
fn first_id(text: &str, prefix: &str) -> Option<String> {
	let i = text.find(prefix)?;
	let id: String = text[i..]
		.chars()
		.take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
		.collect();
	(id.len() > prefix.len() + 8).then_some(id)
}

/// `claude://code/project/<chan>?thread=<cmsg>`. A `cmsg_` id starts with its project's
/// `chan_` id (24 chars after the prefix), so the thread id alone is enough.
pub fn thread_url(thread: &str) -> Option<String> {
	let chan = format!("chan_{}", thread.strip_prefix("cmsg_")?.get(..24)?);
	Some(format!("claude://code/project/{chan}?thread={thread}"))
}

/// A real thread id (not a doc example like `cmsg_A` or `cmsg_…`): the 24-char project id plus
/// a message part.
fn real_thread_id(text: &str) -> Option<String> {
	first_id(text, "cmsg_").filter(|id| id.len() >= 5 + 24 + 4)
}

/// Every real thread id right after `marker` in `text`, first one wins.
fn after_marker(text: &str, marker: &str) -> Option<String> {
	let mut rest = text;
	while let Some(i) = rest.find(marker) {
		rest = &rest[i + marker.len()..];
		let near = rest.trim_start_matches(['\\', '"']);
		if near.starts_with("cmsg_")
			&& let Some(id) = real_thread_id(near)
		{
			return Some(id);
		}
	}
	None
}

/// The thread id in a Remote Control session's transcript. The session's opening instructions
/// carry its link (`/code/project/chan_…?thread=cmsg_…`); the project's relayed messages carry
/// `thread_id="cmsg_…"` (JSON-escaped), but often only megabytes in.
pub fn thread_in_transcript(text: &str) -> Option<String> {
	after_marker(text, "?thread=").or_else(|| after_marker(text, "thread_id="))
}

/// Only the start of a transcript is read (on GUY-PC the link sat ~300 KB in, the first relayed
/// `thread_id=` ~2.5 MB in). Read once per session, then cached.
const TRANSCRIPT_HEAD: u64 = 4 * 1024 * 1024;

fn transcript_head(cli_id: &str) -> Option<String> {
	use std::io::Read;
	let name = format!("{cli_id}.jsonl");
	for root in crate::logusage::roots() {
		for dir in std::fs::read_dir(&root).into_iter().flatten().flatten() {
			let path = dir.path().join(&name);
			if let Ok(file) = std::fs::File::open(&path) {
				let mut text = String::new();
				let _ = file.take(TRANSCRIPT_HEAD).read_to_string(&mut text);
				if text.is_empty() {
					// Cut mid-character: read lossily instead.
					let bytes = std::fs::read(&path).ok()?;
					let end = bytes.len().min(TRANSCRIPT_HEAD as usize);
					return Some(String::from_utf8_lossy(&bytes[..end]).into_owned());
				}
				return Some(text);
			}
		}
	}
	None
}

/// fork: the project thread a session belongs to, when the app spawned it for a project
/// thread over Remote Control (`remoteControlSpawn.projectThreadChild`). The session file has
/// no thread id, so it comes from the session's transcript.
pub fn project_thread_url(session: &serde_json::Value, cli_id: &str) -> Option<String> {
	let spawn = session.get("remoteControlSpawn")?;
	if spawn.get("projectThreadChild").and_then(|v| v.as_bool()) != Some(true) {
		return None;
	}
	thread_url(&thread_in_transcript(&transcript_head(cli_id)?)?)
}

/// Search `dir` (recursively, bounded) for `local_*.json` whose `cliSessionId` is `cli_id`.
pub fn find_in(dir: &Path, cli_id: &str, depth: usize) -> Option<DesktopSession> {
	let entries = std::fs::read_dir(dir).ok()?;
	let mut subdirs = Vec::new();
	for entry in entries.flatten() {
		let path = entry.path();
		if path.is_dir() {
			subdirs.push(path);
			continue;
		}
		let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
			continue;
		};
		if !stem.starts_with("local_") || path.extension().is_none_or(|e| e != "json") {
			continue;
		}
		let Ok(text) = std::fs::read_to_string(&path) else {
			continue;
		};
		let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
			continue;
		};
		if value.get("cliSessionId").and_then(|v| v.as_str()) == Some(cli_id) {
			let title = value
				.get("title")
				.and_then(|v| v.as_str())
				.map(str::trim)
				.filter(|t| !t.is_empty() && !is_placeholder_title(t))
				.map(str::to_owned);
			return Some(DesktopSession {
				local_id: stem.to_owned(),
				title,
				thread_url: project_thread_url(&value, cli_id),
			});
		}
	}
	if depth == 0 {
		return None;
	}
	subdirs
		.into_iter()
		.find_map(|d| find_in(&d, cli_id, depth - 1))
}

/// The app names sessions "Local session (from …)" until it makes a real title. That tells
/// sessions apart worse than the project folder, so treat it as no title.
pub fn is_placeholder_title(title: &str) -> bool {
	title.starts_with("Local session") || title == "New session" || title == "Untitled"
}

/// The desktop app's `local_<id>` for a hook session id, if the app knows it.
pub fn desktop_session(cli_id: &str) -> Option<DesktopSession> {
	if cli_id.is_empty() {
		return None;
	}
	roots().iter().find_map(|r| find_in(r, cli_id, MAX_DEPTH))
}

pub fn continue_url(local_id: &str) -> String {
	let safe: String = local_id
		.chars()
		.filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
		.collect();
	format!("claude://code/continue?session={safe}")
}

/// Percent-encode a query value (like JS `encodeURIComponent`).
fn encode(value: &str) -> String {
	let mut out = String::new();
	for b in value.bytes() {
		match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				out.push(b as char)
			}
			_ => out.push_str(&format!("%{b:02X}")),
		}
	}
	out
}

/// F5: documented route for a new Code session, optionally in `folder` with `prompt` filled in.
pub fn new_session_url(folder: &str, prompt: &str) -> String {
	let mut params = Vec::new();
	if !folder.trim().is_empty() {
		params.push(format!("folder={}", encode(folder.trim())));
	}
	if !prompt.trim().is_empty() {
		params.push(format!("q={}", encode(prompt.trim())));
	}
	if params.is_empty() {
		"claude://code/new".to_owned()
	} else {
		format!("claude://code/new?{}", params.join("&"))
	}
}

/// Deck UX v2 Launchpad: project folders from the app's session files, newest first.
pub const MAX_PROJECTS: usize = 18;

/// Collect (cwd, last modified) from `local_*.json` under `dir`.
pub fn collect_projects(dir: &Path, depth: usize, out: &mut Vec<(String, std::time::SystemTime)>) {
	let Ok(entries) = std::fs::read_dir(dir) else {
		return;
	};
	for entry in entries.flatten() {
		let path = entry.path();
		if path.is_dir() {
			if depth > 0 {
				collect_projects(&path, depth - 1, out);
			}
			continue;
		}
		let is_session = path
			.file_stem()
			.and_then(|s| s.to_str())
			.is_some_and(|s| s.starts_with("local_"))
			&& path.extension().is_some_and(|e| e == "json");
		if !is_session {
			continue;
		}
		let Ok(text) = std::fs::read_to_string(&path) else {
			continue;
		};
		let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
			continue;
		};
		let Some(cwd) = value
			.get("cwd")
			.and_then(|v| v.as_str())
			.map(str::trim)
			.filter(|c| !c.is_empty())
		else {
			continue;
		};
		let modified = entry
			.metadata()
			.and_then(|m| m.modified())
			.unwrap_or(std::time::UNIX_EPOCH);
		out.push((cwd.to_owned(), modified));
	}
}

/// Newest first, one entry per folder (case- and slash-insensitive), at most `limit`.
pub fn rank_projects(mut found: Vec<(String, std::time::SystemTime)>, limit: usize) -> Vec<String> {
	found.sort_by_key(|f| std::cmp::Reverse(f.1));
	let key = |p: &str| {
		p.trim_end_matches(['/', '\\'])
			.replace('\\', "/")
			.to_lowercase()
	};
	let mut seen = std::collections::HashSet::new();
	found
		.into_iter()
		.filter(|(p, _)| seen.insert(key(p)))
		.map(|(p, _)| p)
		.take(limit)
		.collect()
}

pub fn recent_projects() -> Vec<String> {
	let mut found = Vec::new();
	for root in roots() {
		collect_projects(&root, MAX_DEPTH, &mut found);
	}
	rank_projects(found, MAX_PROJECTS)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn ranks_projects_newest_first_without_duplicates() {
		use std::time::{Duration, UNIX_EPOCH};
		let t = |s| UNIX_EPOCH + Duration::from_secs(s);
		let ranked = rank_projects(
			vec![
				("E:\\Git\\old".into(), t(1)),
				("E:\\Git\\aideck".into(), t(5)),
				("e:/git/aideck/".into(), t(3)),
				("E:\\Git\\woke".into(), t(4)),
			],
			10,
		);
		assert_eq!(ranked, ["E:\\Git\\aideck", "E:\\Git\\woke", "E:\\Git\\old"]);
		assert_eq!(
			rank_projects(vec![("a".into(), t(1)), ("b".into(), t(2))], 1),
			["b"]
		);
	}

	#[test]
	fn collects_cwd_from_session_files() {
		let root =
			std::env::temp_dir().join(format!("aideck-projects-test-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&root);
		let dir = root.join("acct").join("org");
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(dir.join("local_a.json"), r#"{"cwd":"E:\\Git\\aideck"}"#).unwrap();
		std::fs::write(dir.join("local_b.json"), r#"{"cwd":" "}"#).unwrap();
		std::fs::write(dir.join("notes.json"), r#"{"cwd":"x"}"#).unwrap();
		let mut found = Vec::new();
		collect_projects(&root, MAX_DEPTH, &mut found);
		let paths: Vec<_> = found.into_iter().map(|(p, _)| p).collect();
		assert_eq!(paths, ["E:\\Git\\aideck"]);
		let _ = std::fs::remove_dir_all(&root);
	}

	#[test]
	fn finds_session_file_by_cli_id() {
		let root = std::env::temp_dir().join(format!("aideck-desktop-test-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&root);
		let dir = root.join("acct").join("org");
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(
			dir.join("local_abc.json"),
			r#"{"cliSessionId":"uuid-1","title":"x"}"#,
		)
		.unwrap();
		std::fs::write(dir.join("local_def.json"), r#"{"cliSessionId":"uuid-2"}"#).unwrap();
		std::fs::write(dir.join("other.json"), r#"{"cliSessionId":"uuid-3"}"#).unwrap();
		std::fs::write(dir.join("local_bad.json"), "not json").unwrap();

		assert_eq!(
			find_in(&root, "uuid-2", MAX_DEPTH),
			Some(DesktopSession {
				local_id: "local_def".into(),
				title: None,
				thread_url: None,
			})
		);
		assert_eq!(
			find_in(&root, "uuid-1", MAX_DEPTH)
				.and_then(|d| d.title)
				.as_deref(),
			Some("x")
		);
		assert_eq!(
			find_in(&root, "uuid-3", MAX_DEPTH),
			None,
			"only local_* files"
		);
		assert_eq!(find_in(&root, "uuid-1", 0), None, "depth bound");
		let _ = std::fs::remove_dir_all(&root);
	}

	#[test]
	fn project_threads_open_the_thread() {
		let line = r#"{"type":"user","message":{"content":"<project_claude_message session=\"session_01HX\" thread_id=\"cmsg_01TFAVQEVFL8KKQ8fhVfpfJoQdBaxks72pi5H7QdjssfM3\">"}}"#;
		let id = thread_in_transcript(&format!(
			"{{\"x\":\"thread_id= nothing, thread_id=\\\"cmsg_A\\\", ?thread=cmsg_…\"}}\n{line}"
		));
		assert_eq!(
			id.as_deref(),
			Some("cmsg_01TFAVQEVFL8KKQ8fhVfpfJoQdBaxks72pi5H7QdjssfM3")
		);
		assert_eq!(
			thread_url(&id.unwrap()).as_deref(),
			Some(
				"claude://code/project/chan_01TFAVQEVFL8KKQ8fhVfpfJo?thread=cmsg_01TFAVQEVFL8KKQ8fhVfpfJoQdBaxks72pi5H7QdjssfM3"
			)
		);
		assert_eq!(thread_url("cmsg_short"), None);
		assert_eq!(thread_in_transcript("no ids here"), None);
		// The opening link wins over a later relayed thread_id.
		assert_eq!(
			thread_in_transcript(
				"see claude.ai/code/project/chan_01TFAVQEVFL8KKQ8fhVfpfJo?thread=cmsg_01TFAVQEVFL8KKQ8fhVfpfJoAAAA then thread_id=\\\"cmsg_01TFAVQEVFL8KKQ8fhVfpfJoBBBB"
			)
			.as_deref(),
			Some("cmsg_01TFAVQEVFL8KKQ8fhVfpfJoAAAA")
		);
		let plain: serde_json::Value =
			serde_json::from_str(r#"{"remoteControlSpawn":{"projectThreadChild":false}}"#).unwrap();
		assert_eq!(project_thread_url(&plain, "u"), None);
		let s = DesktopSession {
			local_id: "local_x".into(),
			title: None,
			thread_url: None,
		};
		assert_eq!(s.url(), "claude://code/continue?session=local_x");
	}

	#[test]
	fn thread_ids_from_urls() {
		let mut d = DesktopSession {
			local_id: "local_1".into(),
			title: None,
			thread_url: thread_url("cmsg_01LrQmRCUprLC9gPPMHTigccABCD"),
		};
		assert_eq!(
			d.thread_id().as_deref(),
			Some("cmsg_01LrQmRCUprLC9gPPMHTigccABCD")
		);
		d.thread_url = None;
		assert_eq!(d.thread_id(), None);
	}

	#[test]
	fn placeholder_titles() {
		assert!(is_placeholder_title("Local session (from E:\\Git)"));
		assert!(!is_placeholder_title("Fix Safari export"));
	}

	#[test]
	fn url_is_sanitised() {
		assert_eq!(
			continue_url("local_ab-1"),
			"claude://code/continue?session=local_ab-1"
		);
		assert_eq!(
			continue_url("local_x&y=1"),
			"claude://code/continue?session=local_xy1"
		);
	}

	#[test]
	fn new_session_urls_are_encoded() {
		assert_eq!(new_session_url("", " "), "claude://code/new");
		assert_eq!(
			new_session_url("E:\\Git\\aideck", ""),
			"claude://code/new?folder=E%3A%5CGit%5Caideck"
		);
		assert_eq!(
			new_session_url("", "fix bug #3 & test"),
			"claude://code/new?q=fix%20bug%20%233%20%26%20test"
		);
		assert!(new_session_url("/x", "é").ends_with("folder=%2Fx&q=%C3%A9"));
	}
}
