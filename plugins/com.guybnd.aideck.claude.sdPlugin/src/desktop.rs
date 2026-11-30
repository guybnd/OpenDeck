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

/// Search `dir` (recursively, bounded) for `local_*.json` whose `cliSessionId` is `cli_id`.
pub fn find_in(dir: &Path, cli_id: &str, depth: usize) -> Option<String> {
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
			return Some(stem.to_owned());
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
pub fn desktop_session(cli_id: &str) -> Option<String> {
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
			find_in(&root, "uuid-2", MAX_DEPTH).as_deref(),
			Some("local_def")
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
}
