//! fork: sessions resolved from the deck's project view, saved in
//! `%LOCALAPPDATA%\aideck\resolved.json` so a restart doesn't bring them back from their
//! transcripts ([`crate::restore`]). Prompting a session again takes it off the list.
//!
//! Project threads resolved from the deck go in `resolved-threads.json` as
//! `{"<thread key>": <its latest activity then, epoch ms>}`: hidden until something newer
//! happens on them ([`crate::thread_keys`]).

use std::collections::HashMap;
use std::path::PathBuf;

/// Kept at most (restore only looks back a few hours, so old ids don't matter).
const MAX: usize = 200;

fn file(name: &str) -> Option<PathBuf> {
	std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("aideck").join(name))
}

/// Write `text` to `path` atomically (temp file + rename).
fn write(path: PathBuf, text: &str) {
	if let Some(dir) = path.parent() {
		let _ = std::fs::create_dir_all(dir);
	}
	let temp = path.with_extension("json.temp");
	if std::fs::write(&temp, text).is_ok() {
		let _ = std::fs::rename(&temp, &path);
	}
}

pub fn parse(text: &str) -> Vec<String> {
	serde_json::from_str::<Vec<String>>(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

pub fn load() -> Vec<String> {
	file("resolved.json")
		.and_then(|p| std::fs::read_to_string(p).ok())
		.map(|t| parse(&t))
		.unwrap_or_default()
}

pub fn save(ids: &[String]) {
	let keep = &ids[ids.len().saturating_sub(MAX)..];
	if let (Some(path), Ok(text)) = (file("resolved.json"), serde_json::to_string(keep)) {
		write(path, &text);
	}
}

pub fn parse_threads(text: &str) -> HashMap<String, u64> {
	serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

/// fork: dismissed project threads (key -> latest activity when dismissed).
pub fn load_threads() -> HashMap<String, u64> {
	file("resolved-threads.json")
		.and_then(|p| std::fs::read_to_string(p).ok())
		.map(|t| parse_threads(&t))
		.unwrap_or_default()
}

pub fn save_threads(threads: &HashMap<String, u64>) {
	if let (Some(path), Ok(text)) = (
		file("resolved-threads.json"),
		serde_json::to_string(threads),
	) {
		write(path, &text);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_or_empty() {
		assert_eq!(parse(r#"["a","b"]"#), ["a", "b"]);
		assert_eq!(parse("\u{feff}[]"), Vec::<String>::new());
		assert!(parse("nope").is_empty());
	}

	#[test]
	fn parses_threads_or_empty() {
		assert_eq!(parse_threads("\u{feff}{\"cmsg_a\":5}")["cmsg_a"], 5);
		assert!(parse_threads("[]").is_empty());
	}
}
