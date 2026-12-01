//! fork: sessions resolved from the deck's project view, saved in
//! `%LOCALAPPDATA%\aideck\resolved.json` so a restart doesn't bring them back from their
//! transcripts ([`crate::restore`]). Prompting a session again takes it off the list.

use std::path::PathBuf;

/// Kept at most (restore only looks back a few hours, so old ids don't matter).
const MAX: usize = 200;

fn path() -> Option<PathBuf> {
	std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("aideck").join("resolved.json"))
}

pub fn parse(text: &str) -> Vec<String> {
	serde_json::from_str::<Vec<String>>(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

pub fn load() -> Vec<String> {
	path()
		.and_then(|p| std::fs::read_to_string(p).ok())
		.map(|t| parse(&t))
		.unwrap_or_default()
}

pub fn save(ids: &[String]) {
	let Some(path) = path() else { return };
	if let Some(dir) = path.parent() {
		let _ = std::fs::create_dir_all(dir);
	}
	let keep = &ids[ids.len().saturating_sub(MAX)..];
	let Ok(text) = serde_json::to_string(keep) else {
		return;
	};
	let temp = path.with_extension("json.temp");
	if std::fs::write(&temp, text).is_ok() {
		let _ = std::fs::rename(&temp, &path);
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
}
