//! F9: plan usage from the Claude desktop app's own local file (no network).
//!
//! `%LOCALAPPDATA%\Claude-Data\<package>\plan-usage-history.json` holds
//! `{"version":2,"samples":[{"t":<epoch ms>,"org":..,"u":{"fh":<5-hour %>,"sd":<7-day %>}}]}`.
//! The app writes it now and then (e.g. when its usage panel opens), so it can be days old:
//! the key always shows how old the number is.

use std::path::PathBuf;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
	/// 5-hour window, percent used. Newer samples often leave it out.
	pub five_hour: Option<u8>,
	/// 7-day window, percent used.
	pub week: Option<u8>,
	/// When the app sampled it, epoch ms.
	pub at_ms: u64,
}

/// The newest sample in the file.
pub fn parse(text: &str) -> Option<Usage> {
	let value: Value = serde_json::from_str(text).ok()?;
	let pct = |u: &Value, k: &str| u.get(k).and_then(Value::as_u64).map(|p| p.min(100) as u8);
	value
		.get("samples")?
		.as_array()?
		.iter()
		.filter_map(|s| {
			let at_ms = s.get("t")?.as_u64()?;
			let u = s.get("u")?;
			Some(Usage {
				five_hour: pct(u, "fh"),
				week: pct(u, "sd"),
				at_ms,
			})
		})
		.filter(|u| u.five_hour.is_some() || u.week.is_some())
		.max_by_key(|u| u.at_ms)
}

fn candidates() -> Vec<PathBuf> {
	let mut files = Vec::new();
	if let Some(local) = std::env::var_os("LOCALAPPDATA")
		&& let Ok(entries) = std::fs::read_dir(PathBuf::from(local).join("Claude-Data"))
	{
		for e in entries.flatten() {
			files.push(e.path().join("plan-usage-history.json"));
		}
	}
	if let Some(roaming) = std::env::var_os("APPDATA") {
		files.push(
			PathBuf::from(roaming)
				.join("Claude")
				.join("plan-usage-history.json"),
		);
	}
	files
}

/// Newest sample across the app's data folders.
pub fn read() -> Option<Usage> {
	candidates()
		.into_iter()
		.filter_map(|p| std::fs::read_to_string(p).ok())
		.filter_map(|t| parse(&t))
		.max_by_key(|u| u.at_ms)
}

pub fn now_ms() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_millis() as u64)
		.unwrap_or(0)
}

/// "now", "12m", "3h", "8d".
pub fn age(now_ms: u64, at_ms: u64) -> String {
	let mins = now_ms.saturating_sub(at_ms) / 60_000;
	match mins {
		0..2 => "now".to_owned(),
		2..120 => format!("{mins}m"),
		120..2880 => format!("{}h", mins / 60),
		_ => format!("{}d", mins / 1440),
	}
}

/// Older than this, the number is shown greyed out.
pub const STALE_MS: u64 = 6 * 60 * 60 * 1000;

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_newest_sample() {
		let text = r#"{"version":2,"samples":[
			{"t":1792718437040,"org":"o","u":{"fh":2,"sd":16}},
			{"t":1795298858482,"org":"o","u":{"sd":32}},
			{"t":1795283815824,"org":"o","u":{"fh":60,"sd":30}},
			{"t":1795298858999,"org":"o","u":{}}
		]}"#;
		assert_eq!(
			parse(text),
			Some(Usage {
				five_hour: None,
				week: Some(32),
				at_ms: 1795298858482
			})
		);
		assert_eq!(parse(r#"{"samples":[]}"#), None);
		assert_eq!(parse("nope"), None);
		assert_eq!(
			parse(r#"{"samples":[{"t":1,"u":{"fh":250}}]}"#)
				.unwrap()
				.five_hour,
			Some(100)
		);
	}

	#[test]
	fn ages_are_short() {
		let m = 60_000;
		assert_eq!(age(10 * m, 9 * m), "now");
		assert_eq!(age(100 * m, 88 * m), "12m");
		assert_eq!(age(300 * m, 0), "5h");
		assert_eq!(age(8 * 1440 * m, 0), "8d");
		assert_eq!(age(0, 5 * m), "now", "clock skew");
	}
}
