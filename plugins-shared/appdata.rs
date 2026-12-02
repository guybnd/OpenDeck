//! fork: find files under `%LOCALAPPDATA%` that the Claude desktop app's MSIX sandbox hid.
//!
//! Claude for Windows is an MSIX package with file-system virtualisation. Everything a process
//! inside it writes to `%LOCALAPPDATA%\<x>` (the aideck-projects mod, and every Claude Code
//! session: whisper model downloads, builds) really lands in
//! `%LOCALAPPDATA%\Packages\Claude_<id>\LocalCache\Local\<x>`. Processes inside the package see
//! both merged; processes outside (the installed AI Dock, and the dev app since it's launched
//! through WMI) see only the real folder. On 2026-12-02 that left push-to-talk with "model not
//! downloaded" and the deck blind to the projects mod's state.
//!
//! So readers look in the real folder and in each Claude package's copy. Writers keep using the
//! real folder, which packaged processes can still read.
//!
//! Shared by the AI Dock plugins via `#[path]` (outside plugins/: build.rs builds every folder
//! there as a plugin). Std only.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// `%LOCALAPPDATA%` (falls back to `HOME`, for non-Windows dev).
pub fn local() -> Option<PathBuf> {
	std::env::var_os("LOCALAPPDATA")
		.or_else(|| std::env::var_os("HOME"))
		.filter(|p| !p.is_empty())
		.map(PathBuf::from)
}

/// `LocalCache\Local` of every installed Claude package under `local`'s `Packages`.
fn package_roots(local: &Path) -> Vec<PathBuf> {
	let Ok(entries) = std::fs::read_dir(local.join("Packages")) else {
		return Vec::new();
	};
	let mut out: Vec<PathBuf> = entries
		.flatten()
		.filter(|e| {
			e.file_name()
				.to_str()
				.is_some_and(|n| n.starts_with("Claude_") || n.starts_with("AnthropicPBC."))
		})
		.map(|e| e.path().join("LocalCache").join("Local"))
		.filter(|p| p.is_dir())
		.collect();
	out.sort();
	out
}

/// Every place `%LOCALAPPDATA%\<rel>` may live: the real one first, then the sandboxed copies.
pub fn candidates(rel: &Path) -> Vec<PathBuf> {
	match local() {
		Some(local) => candidates_in(&local, rel),
		None => Vec::new(),
	}
}

pub fn candidates_in(local: &Path, rel: &Path) -> Vec<PathBuf> {
	let mut out = vec![local.join(rel)];
	out.extend(package_roots(local).into_iter().map(|r| r.join(rel)));
	out
}

/// The first copy of `rel` that exists (real folder wins).
pub fn existing(rel: &Path) -> Option<PathBuf> {
	candidates(rel).into_iter().find(|p| p.exists())
}

/// The most recently modified copy of `rel` (for files several writers update).
pub fn newest(rel: &Path) -> Option<PathBuf> {
	newest_of(candidates(rel))
}

pub fn newest_of(paths: Vec<PathBuf>) -> Option<PathBuf> {
	paths
		.into_iter()
		.filter_map(|p| {
			let modified = std::fs::metadata(&p)
				.and_then(|m| m.modified())
				.unwrap_or(SystemTime::UNIX_EPOCH);
			p.exists().then_some((modified, p))
		})
		.max_by_key(|(m, _)| *m)
		.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp(name: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("aideck-appdata-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	#[test]
	fn finds_the_sandboxed_copy() {
		let local = temp("sandbox");
		let boxed = local
			.join("Packages")
			.join("Claude_abc123")
			.join("LocalCache")
			.join("Local");
		std::fs::create_dir_all(boxed.join("aideck").join("whisper")).unwrap();
		std::fs::create_dir_all(local.join("Packages").join("Other_x")).unwrap();
		std::fs::write(boxed.join("aideck").join("whisper").join("m.bin"), b"x").unwrap();
		let rel = Path::new("aideck").join("whisper").join("m.bin");
		let all = candidates_in(&local, &rel);
		assert_eq!(all.len(), 2, "real + one Claude package, not Other_x");
		assert_eq!(all[0], local.join(&rel), "real folder first");
		let found = all.into_iter().find(|p| p.exists()).unwrap();
		assert!(found.starts_with(&boxed));
		let _ = std::fs::remove_dir_all(&local);
	}

	#[test]
	fn newest_wins() {
		let dir = temp("newest");
		let old = dir.join("old.json");
		let new = dir.join("new.json");
		std::fs::write(&old, b"1").unwrap();
		std::thread::sleep(std::time::Duration::from_millis(30));
		std::fs::write(&new, b"2").unwrap();
		let missing = dir.join("missing.json");
		assert_eq!(
			newest_of(vec![old.clone(), missing, new.clone()]),
			Some(new)
		);
		assert_eq!(newest_of(vec![dir.join("nope")]), None);
		let _ = std::fs::remove_dir_all(&dir);
	}
}
