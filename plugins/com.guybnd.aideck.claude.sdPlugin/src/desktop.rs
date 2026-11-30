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
				.filter(|t| !t.is_empty())
				.map(str::to_owned);
			return Some(DesktopSession {
				local_id: stem.to_owned(),
				title,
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

#[cfg(test)]
mod tests {
	use super::*;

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
				title: None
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
