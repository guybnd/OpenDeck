//! Live usage from Claude Code's own session logs (no network).
//!
//! Every Claude Code session (terminal or the desktop app's Code tab) appends JSONL to
//! `~/.claude/projects/<project>/<session>.jsonl` (subagents under `<session>/subagents/`).
//! Assistant lines carry `message.usage` (input / output / cache write / cache read tokens),
//! `message.model`, `message.id`, `requestId` and an ISO `timestamp`. One API response is
//! often split over several lines with the same ids, so lines are de-duplicated on them.
//!
//! From those entries this works out:
//! - the current 5-hour block, the way Claude plans count it: it starts on the hour of the
//!   first message after a quiet spell and resets 5 hours later;
//! - today (local midnight on) and the last 7 days.
//!
//! Cost is the API list price for the tokens, so on a subscription it's "what this would
//! cost on the API", not a bill. Files are read incrementally: only new bytes on each scan.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const HOUR_MS: u64 = 60 * 60 * 1000;
/// Length of a Claude plan usage window.
pub const BLOCK_MS: u64 = 5 * HOUR_MS;
const DAY_MS: u64 = 24 * HOUR_MS;
/// Entries older than this are dropped; files not touched since are skipped.
const KEEP_MS: u64 = 8 * DAY_MS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
	pub input: u64,
	pub output: u64,
	pub cache_write: u64,
	pub cache_read: u64,
}

impl Tokens {
	pub fn total(&self) -> u64 {
		self.input + self.output + self.cache_write + self.cache_read
	}

	fn add(&mut self, other: &Tokens) {
		self.input += other.input;
		self.output += other.output;
		self.cache_write += other.cache_write;
		self.cache_read += other.cache_read;
	}
}

/// One API response.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
	pub at_ms: u64,
	pub model: String,
	pub tokens: Tokens,
	pub cost_usd: f64,
}

/// US$ per million tokens: input, output, cache read. Cache writes are 1.25x input (5 min)
/// or 2x input (1 hour). First match wins, so longer names come first.
const PRICES: &[(&str, f64, f64, f64)] = &[
	("fable-5-2", 8.0, 40.0, 0.20),
	("mythos-5-2", 8.0, 40.0, 0.20),
	("fable-5", 10.0, 50.0, 1.0),
	("mythos-5", 10.0, 50.0, 1.0),
	("opus-5-5", 4.0, 20.0, 0.20),
	("opus-5", 5.0, 25.0, 0.50),
	("opus-4-8", 5.0, 25.0, 0.50),
	("opus-4-7", 5.0, 25.0, 0.50),
	("opus-4-6", 5.0, 25.0, 0.50),
	("opus-4-5", 5.0, 25.0, 0.50),
	("opus", 15.0, 75.0, 1.50),
	("sonnet-5-5", 2.0, 10.0, 0.10),
	("sonnet-5", 2.0, 10.0, 0.20),
	("sonnet", 3.0, 15.0, 0.30),
	("haiku-5-5", 0.10, 0.50, 0.01),
	("haiku-4-5", 1.0, 5.0, 0.10),
	("haiku", 0.80, 4.0, 0.08),
];

/// `message.usage` as Claude Code logs it. Typed (not `Value`) so the rest of a big line,
/// e.g. tool output, is skipped without building it: the first scan reads ~1 GB.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LineUsage {
	#[serde(default)]
	input_tokens: u64,
	#[serde(default)]
	output_tokens: u64,
	#[serde(default)]
	cache_creation_input_tokens: u64,
	#[serde(default)]
	cache_read_input_tokens: u64,
	#[serde(default)]
	cache_creation: Option<CacheSplit>,
	#[serde(default)]
	speed: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct CacheSplit {
	#[serde(default)]
	ephemeral_1h_input_tokens: u64,
}

#[derive(Deserialize)]
struct LineMessage {
	#[serde(default)]
	id: Option<String>,
	#[serde(default)]
	model: Option<String>,
	usage: Option<LineUsage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
	timestamp: Option<String>,
	request_id: Option<String>,
	uuid: Option<String>,
	message: Option<LineMessage>,
}

/// API list price of one response. Unknown models (and Claude Code's `<synthetic>`) cost 0.
pub fn cost(model: &str, usage: &LineUsage) -> f64 {
	let model = model.to_ascii_lowercase();
	let Some(&(_, input, output, read)) = PRICES.iter().find(|(name, ..)| model.contains(name))
	else {
		return 0.0;
	};
	let write_total = usage.cache_creation_input_tokens as f64;
	let write_1h = usage
		.cache_creation
		.as_ref()
		.map_or(0.0, |c| c.ephemeral_1h_input_tokens as f64)
		.min(write_total);
	let write_5m = write_total - write_1h;
	let mut usd = usage.input_tokens as f64 * input
		+ usage.output_tokens as f64 * output
		+ write_5m * input * 1.25
		+ write_1h * input * 2.0
		+ usage.cache_read_input_tokens as f64 * read;
	if usage.speed.as_deref() == Some("fast") {
		usd *= 2.0;
	}
	usd / 1_000_000.0
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
	let y = if m <= 2 { y - 1 } else { y };
	let era = y.div_euclid(400);
	let yoe = y - era * 400;
	let m = m as i64;
	let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	era * 146_097 + doe - 719_468
}

/// `2026-11-30T14:55:15.123Z` (or `+hh:mm`) to epoch ms.
pub fn parse_timestamp(s: &str) -> Option<u64> {
	let b = s.as_bytes();
	if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[13] != b':' || b[16] != b':' {
		return None;
	}
	let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<u32>().ok();
	let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
	let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
	if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
		return None;
	}
	let mut rest = &s[19..];
	let mut ms = 0u64;
	if let Some(frac) = rest.strip_prefix('.') {
		let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
		let first3 = &frac[..digits.min(3)];
		ms = first3.parse::<u64>().unwrap_or(0) * 10u64.pow(3 - first3.len() as u32);
		rest = &frac[digits..];
	}
	let offset_min: i64 = match rest {
		"" | "Z" | "z" => 0,
		_ => {
			let sign = match rest.as_bytes()[0] {
				b'+' => 1,
				b'-' => -1,
				_ => return None,
			};
			let hh = rest.get(1..3)?.parse::<i64>().ok()?;
			let mm = rest.get(4..6).or(rest.get(3..5))?.parse::<i64>().ok()?;
			sign * (hh * 60 + mm)
		}
	};
	let secs = days_from_civil(y as i64, mo, d) * 86_400
		+ (h as i64) * 3600
		+ (mi as i64) * 60
		+ sec as i64
		- offset_min * 60;
	u64::try_from(secs).ok().map(|s| s * 1000 + ms)
}

/// One JSONL line to (dedupe key, entry). None for anything that isn't a usage line.
pub fn parse_line(line: &str) -> Option<(String, Entry)> {
	// Cheap filter first: most lines are tool output, prompts, summaries.
	if !line.contains("\"usage\"") {
		return None;
	}
	let v: Line = serde_json::from_str(line).ok()?;
	let message = v.message?;
	let usage = message.usage?;
	let at_ms = parse_timestamp(v.timestamp.as_deref()?)?;
	let model = message.model.unwrap_or_default();
	let tokens = Tokens {
		input: usage.input_tokens,
		output: usage.output_tokens,
		cache_write: usage.cache_creation_input_tokens,
		cache_read: usage.cache_read_input_tokens,
	};
	if tokens.total() == 0 {
		return None;
	}
	let key = match (message.id, v.request_id) {
		(None, None) => v
			.uuid
			.unwrap_or_else(|| format!("{at_ms}:{}", tokens.total())),
		(m, r) => format!("{}:{}", m.unwrap_or_default(), r.unwrap_or_default()),
	};
	let cost_usd = cost(&model, &usage);
	Some((
		key,
		Entry {
			at_ms,
			model,
			tokens,
			cost_usd,
		},
	))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
	pub tokens: Tokens,
	pub total_tokens: u64,
	pub cost_usd: f64,
	/// API responses counted.
	pub requests: u64,
}

impl Totals {
	fn add(&mut self, e: &Entry) {
		self.tokens.add(&e.tokens);
		self.total_tokens = self.tokens.total();
		self.cost_usd += e.cost_usd;
		self.requests += 1;
	}
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
	pub start_ms: u64,
	/// When this window resets.
	pub end_ms: u64,
	pub last_ms: u64,
	#[serde(flatten)]
	pub totals: Totals,
	/// US$ per hour since the block started (0 for the first minute).
	pub burn_usd_per_hour: f64,
	/// Models used, most expensive first.
	pub models: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
	pub generated_ms: u64,
	/// The 5-hour window in progress; None when idle for 5 hours.
	pub block: Option<Block>,
	pub today: Totals,
	pub week: Totals,
	/// Log folders read (for "why is it empty?").
	pub sources: Vec<String>,
}

/// Group entries (any order) into 5-hour blocks and return the one still running at `now_ms`.
pub fn current_block(entries: &[&Entry], now_ms: u64) -> Option<Block> {
	let mut sorted: Vec<&Entry> = entries.to_vec();
	sorted.sort_by_key(|e| e.at_ms);
	let mut block: Option<Block> = None;
	let mut models: HashMap<&str, f64> = HashMap::new();
	for e in sorted {
		let new_block = match &block {
			None => true,
			Some(b) => e.at_ms >= b.end_ms || e.at_ms.saturating_sub(b.last_ms) >= BLOCK_MS,
		};
		if new_block {
			let start_ms = e.at_ms - e.at_ms % HOUR_MS;
			block = Some(Block {
				start_ms,
				end_ms: start_ms + BLOCK_MS,
				..Block::default()
			});
			models.clear();
		}
		let b = block.as_mut().expect("set above");
		b.last_ms = e.at_ms;
		b.totals.add(e);
		if !e.model.is_empty() && e.model != "<synthetic>" {
			*models.entry(&e.model).or_default() += e.cost_usd;
		}
	}
	let mut b = block.filter(|b| now_ms < b.end_ms && now_ms >= b.start_ms)?;
	let mut by_cost: Vec<(&str, f64)> = models.into_iter().collect();
	by_cost.sort_by(|a, z| z.1.total_cmp(&a.1).then(a.0.cmp(z.0)));
	b.models = by_cost.into_iter().map(|(m, _)| m.to_owned()).collect();
	let elapsed = now_ms.saturating_sub(b.start_ms);
	if elapsed >= 60_000 {
		b.burn_usd_per_hour = b.totals.cost_usd * HOUR_MS as f64 / elapsed as f64;
	}
	Some(b)
}

/// Totals from `entries` for: the running block, today since local midnight, the last 7 days.
/// `utc_offset_min`: local time minus UTC, in minutes.
pub fn summarise(entries: &[&Entry], now_ms: u64, utc_offset_min: i64) -> Summary {
	let offset_ms = utc_offset_min * 60_000;
	let local_now = now_ms as i64 + offset_ms;
	let midnight = (local_now - local_now.rem_euclid(DAY_MS as i64) - offset_ms).max(0) as u64;
	let week_start = now_ms.saturating_sub(7 * DAY_MS);
	let mut today = Totals::default();
	let mut week = Totals::default();
	for e in entries.iter().filter(|e| e.at_ms <= now_ms) {
		if e.at_ms >= midnight {
			today.add(e);
		}
		if e.at_ms >= week_start {
			week.add(e);
		}
	}
	Summary {
		generated_ms: now_ms,
		block: current_block(entries, now_ms),
		today,
		week,
		sources: Vec::new(),
	}
}

/// Where Claude Code keeps its logs: `$CLAUDE_CONFIG_DIR` (comma-separated) or
/// `~/.config/claude` and `~/.claude`, each with a `projects` folder.
pub fn roots() -> Vec<PathBuf> {
	let mut dirs: Vec<PathBuf> = Vec::new();
	if let Some(custom) = std::env::var_os("CLAUDE_CONFIG_DIR") {
		dirs.extend(
			custom
				.to_string_lossy()
				.split(',')
				.map(str::trim)
				.filter(|s| !s.is_empty())
				.map(PathBuf::from),
		);
	}
	let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
	if let Some(home) = home {
		let home = PathBuf::from(home);
		dirs.push(home.join(".config").join("claude"));
		dirs.push(home.join(".claude"));
	}
	let mut out: Vec<PathBuf> = Vec::new();
	for d in dirs {
		let p = d.join("projects");
		if p.is_dir() && !out.contains(&p) {
			out.push(p);
		}
	}
	out
}

#[derive(Default)]
struct FileState {
	/// Bytes consumed (up to the last full line).
	offset: u64,
}

/// Keeps what's been read so each scan only reads new bytes.
#[derive(Default)]
pub struct Scanner {
	files: HashMap<PathBuf, FileState>,
	entries: HashMap<String, Entry>,
}

/// `.jsonl` files under `dir`, up to a few levels deep, touched since `since`.
fn jsonl_files(dir: &Path, since: std::time::SystemTime, depth: u8, out: &mut Vec<PathBuf>) {
	let Ok(read) = std::fs::read_dir(dir) else {
		return;
	};
	for e in read.flatten() {
		let Ok(kind) = e.file_type() else { continue };
		let path = e.path();
		if kind.is_dir() {
			if depth > 0 {
				jsonl_files(&path, since, depth - 1, out);
			}
		} else if path.extension().is_some_and(|x| x == "jsonl")
			&& e.metadata()
				.and_then(|m| m.modified())
				.is_ok_and(|t| t >= since)
		{
			out.push(path);
		}
	}
}

impl Scanner {
	/// Read new lines from every recent log file under `roots`.
	pub fn scan(&mut self, roots: &[PathBuf], now_ms: u64) {
		use std::io::{Read as _, Seek as _, SeekFrom};
		let since = std::time::UNIX_EPOCH
			+ std::time::Duration::from_millis(now_ms.saturating_sub(KEEP_MS));
		let mut files = Vec::new();
		for root in roots {
			jsonl_files(root, since, 4, &mut files);
		}
		for path in files {
			let Ok(mut file) = std::fs::File::open(&path) else {
				continue;
			};
			let len = file.metadata().map(|m| m.len()).unwrap_or(0);
			let state = self.files.entry(path).or_default();
			if len < state.offset {
				// Rewritten or truncated: start over (de-dup keeps totals right).
				state.offset = 0;
			}
			if len == state.offset || file.seek(SeekFrom::Start(state.offset)).is_err() {
				continue;
			}
			let mut bytes = Vec::new();
			if file
				.take(len - state.offset)
				.read_to_end(&mut bytes)
				.is_err()
			{
				continue;
			}
			// Only whole lines; a half-written last line is read next time.
			let Some(end) = bytes.iter().rposition(|&b| b == b'\n') else {
				continue;
			};
			state.offset += end as u64 + 1;
			for line in String::from_utf8_lossy(&bytes[..end]).lines() {
				if let Some((key, entry)) = parse_line(line) {
					self.entries.insert(key, entry);
				}
			}
		}
		let cutoff = now_ms.saturating_sub(KEEP_MS);
		self.entries.retain(|_, e| e.at_ms >= cutoff);
	}

	pub fn summary(&self, now_ms: u64, utc_offset_min: i64) -> Summary {
		let entries: Vec<&Entry> = self.entries.values().collect();
		summarise(&entries, now_ms, utc_offset_min)
	}
}

/// Local time minus UTC, in minutes, right now.
#[cfg(windows)]
pub fn utc_offset_min() -> i64 {
	use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
	let mut tz = TIME_ZONE_INFORMATION::default();
	// SAFETY: plain out-parameter call.
	let id = unsafe { GetTimeZoneInformation(&mut tz) };
	let extra = match id {
		2 => tz.DaylightBias, // TIME_ZONE_ID_DAYLIGHT
		1 => tz.StandardBias, // TIME_ZONE_ID_STANDARD
		_ => 0,
	};
	-((tz.Bias + extra) as i64)
}

#[cfg(not(windows))]
pub fn utc_offset_min() -> i64 {
	0
}

/// "$0.42", "$4.20", "$42", "$1.2k".
pub fn money(usd: f64) -> String {
	match usd {
		u if u < 10.0 => format!("${u:.2}"),
		u if u < 1000.0 => format!("${u:.0}"),
		u => format!("${:.1}k", u / 1000.0),
	}
}

/// "950", "12k", "1.2M", "34M", "1.2B".
pub fn count(n: u64) -> String {
	let f = n as f64;
	match n {
		0..1000 => n.to_string(),
		1000..999_500 => format!("{:.0}k", f / 1e3),
		999_500..9_950_000 => format!("{:.1}M", f / 1e6),
		9_950_000..999_500_000 => format!("{:.0}M", f / 1e6),
		_ => format!("{:.1}B", f / 1e9),
	}
}

/// Time left: "4h12m", "38m", "<1m".
pub fn left(ms: u64) -> String {
	let mins = ms / 60_000;
	match mins {
		0 => "<1m".to_owned(),
		1..60 => format!("{mins}m"),
		_ => format!("{}h{:02}m", mins / 60, mins % 60),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	const T0: u64 = 1_796_014_800_000; // 2026-11-30T05:00:00Z

	fn entry(at_ms: u64, usd: f64) -> Entry {
		Entry {
			at_ms,
			model: "claude-opus-5-5".to_owned(),
			tokens: Tokens {
				input: 10,
				output: 20,
				cache_write: 30,
				cache_read: 40,
			},
			cost_usd: usd,
		}
	}

	#[test]
	fn timestamps() {
		assert_eq!(parse_timestamp("2026-11-30T05:00:00Z"), Some(T0));
		assert_eq!(parse_timestamp("2026-11-30T05:00:00.123Z"), Some(T0 + 123));
		assert_eq!(parse_timestamp("2026-11-30T05:00:00.5Z"), Some(T0 + 500));
		assert_eq!(parse_timestamp("2026-11-30T16:00:00+11:00"), Some(T0));
		assert_eq!(
			parse_timestamp("2026-11-30T05:00:00.123456789Z"),
			Some(T0 + 123)
		);
		assert_eq!(parse_timestamp("1970-01-01T00:00:00Z"), Some(0));
		assert_eq!(
			parse_timestamp("2024-02-29T00:00:00Z"),
			Some(1_709_164_800_000)
		);
		assert_eq!(parse_timestamp("nope"), None);
		assert_eq!(parse_timestamp("2026-13-01T00:00:00Z"), None);
	}

	fn lu(v: &serde_json::Value) -> LineUsage {
		serde_json::from_value(v.clone()).unwrap()
	}

	#[test]
	fn prices() {
		let u = json!({"input_tokens": 1_000_000, "output_tokens": 1_000_000});
		assert!((cost("claude-opus-5-5", &lu(&u)) - 24.0).abs() < 1e-9);
		assert!((cost("claude-opus-5", &lu(&u)) - 30.0).abs() < 1e-9);
		assert!((cost("claude-opus-4-1-20250805", &lu(&u)) - 90.0).abs() < 1e-9);
		assert!((cost("claude-sonnet-4-5-20250929", &lu(&u)) - 18.0).abs() < 1e-9);
		assert!((cost("claude-fable-5-2", &lu(&u)) - 48.0).abs() < 1e-9);
		assert!((cost("claude-haiku-5-5", &lu(&u)) - 0.6).abs() < 1e-9);
		assert_eq!(cost("<synthetic>", &lu(&u)), 0.0);
		let cache = json!({
			"cache_creation_input_tokens": 1_000_000,
			"cache_creation": {"ephemeral_1h_input_tokens": 400_000},
			"cache_read_input_tokens": 1_000_000
		});
		// 600k * 4 * 1.25 + 400k * 4 * 2 + 1M * 0.20
		assert!((cost("claude-opus-5-5", &lu(&cache)) - (3.0 + 3.2 + 0.2)).abs() < 1e-9);
		let fast = json!({"output_tokens": 1_000_000, "speed": "fast"});
		assert!((cost("claude-opus-5-5", &lu(&fast)) - 40.0).abs() < 1e-9);
	}

	#[test]
	fn lines() {
		let line = r#"{"type":"assistant","timestamp":"2026-11-30T05:00:00Z","requestId":"req_1","message":{"id":"msg_1","model":"claude-opus-5-5","usage":{"input_tokens":3,"output_tokens":100,"cache_creation_input_tokens":0,"cache_read_input_tokens":5000}}}"#;
		let (key, e) = parse_line(line).unwrap();
		assert_eq!(key, "msg_1:req_1");
		assert_eq!(e.at_ms, T0);
		assert_eq!(e.tokens.total(), 5103);
		assert!(e.cost_usd > 0.0);
		assert!(parse_line(r#"{"type":"user","message":{"content":"hi"}}"#).is_none());
		assert!(parse_line("garbage \"usage\"").is_none());
		let zero = r#"{"timestamp":"2026-11-30T05:00:00Z","message":{"usage":{"input_tokens":0}}}"#;
		assert!(parse_line(zero).is_none());
	}

	#[test]
	fn blocks_start_on_the_hour_and_reset_five_hours_later() {
		let a = entry(T0 + 20 * 60_000, 1.0); // 05:20
		let b = entry(T0 + 2 * HOUR_MS, 2.0); // 07:00
		let b_now = T0 + 3 * HOUR_MS;
		let block = current_block(&[&a, &b], b_now).unwrap();
		assert_eq!(block.start_ms, T0);
		assert_eq!(block.end_ms, T0 + BLOCK_MS);
		assert_eq!(block.totals.requests, 2);
		assert!((block.totals.cost_usd - 3.0).abs() < 1e-9);
		assert!((block.burn_usd_per_hour - 1.0).abs() < 1e-9);
		assert_eq!(block.models, vec!["claude-opus-5-5".to_owned()]);
		// After the window ends with nothing new: idle.
		assert!(current_block(&[&a, &b], T0 + BLOCK_MS).is_none());
		// A message after the window starts a new block on its own hour.
		let c = entry(T0 + 5 * HOUR_MS + 30 * 60_000, 5.0); // 10:30
		let block = current_block(&[&c, &a, &b], T0 + 6 * HOUR_MS).unwrap();
		assert_eq!(block.start_ms, T0 + 5 * HOUR_MS);
		assert_eq!(block.totals.requests, 1);
		assert!(current_block(&[], T0).is_none());
	}

	#[test]
	fn today_uses_local_midnight() {
		// 05:00Z = 16:00 at +11:00, so local midnight is 13:00Z the day before.
		let yesterday_local = entry(T0 - 17 * HOUR_MS, 1.0); // 12:00Z prev day = 23:00 local
		let today_local = entry(T0 - 15 * HOUR_MS, 2.0); // 14:00Z prev day = 01:00 local
		let old = entry(T0 - 8 * DAY_MS, 100.0);
		let s = summarise(&[&yesterday_local, &today_local, &old], T0, 11 * 60);
		assert!((s.today.cost_usd - 2.0).abs() < 1e-9);
		assert!((s.week.cost_usd - 3.0).abs() < 1e-9);
		assert_eq!(s.week.requests, 2);
		// In UTC, both are yesterday.
		let s = summarise(&[&yesterday_local, &today_local], T0, 0);
		assert_eq!(s.today.requests, 0);
	}

	#[test]
	fn scanner_reads_incrementally_and_dedupes() {
		let dir = std::env::temp_dir().join(format!("aideck-logusage-{}", std::process::id()));
		let project = dir.join("E--Git-aideck");
		let sub = project.join("sess").join("subagents");
		std::fs::create_dir_all(&sub).unwrap();
		let now = parse_timestamp("2026-11-30T06:00:00Z").unwrap();
		let line = |id: &str, out: u64| {
			format!(
				r#"{{"timestamp":"2026-11-30T05:30:00Z","requestId":"r{id}","message":{{"id":"m{id}","model":"claude-opus-5-5","usage":{{"input_tokens":1,"output_tokens":{out}}}}}}}"#
			)
		};
		let main = project.join("sess.jsonl");
		// The same response twice (split content blocks), plus a half-written line.
		std::fs::write(
			&main,
			format!("{}\n{}\n{{\"partial", line("1", 10), line("1", 10)),
		)
		.unwrap();
		std::fs::write(sub.join("agent-1.jsonl"), format!("{}\n", line("2", 5))).unwrap();
		std::fs::write(project.join("notes.txt"), line("3", 999)).unwrap();
		let mut scanner = Scanner::default();
		scanner.scan(std::slice::from_ref(&dir), now);
		let s = scanner.summary(now, 0);
		assert_eq!(s.today.requests, 2);
		assert_eq!(s.today.tokens.output, 15);
		// Finish the half line with a new response; old ones aren't counted twice.
		let mut text = std::fs::read_to_string(&main).unwrap();
		text.truncate(text.rfind('\n').unwrap() + 1);
		text.push_str(&format!("{}\n", line("4", 100)));
		std::fs::write(&main, text).unwrap();
		scanner.scan(std::slice::from_ref(&dir), now);
		let s = scanner.summary(now, 0);
		assert_eq!(s.today.requests, 3);
		assert_eq!(s.today.tokens.output, 115);
		assert_eq!(s.block.unwrap().start_ms, T0);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn formats() {
		assert_eq!(money(0.4231), "$0.42");
		assert_eq!(money(42.4), "$42");
		assert_eq!(money(1234.0), "$1.2k");
		assert_eq!(count(950), "950");
		assert_eq!(count(12_345), "12k");
		assert_eq!(count(1_234_567), "1.2M");
		assert_eq!(count(34_000_000), "34M");
		assert_eq!(count(1_200_000_000), "1.2B");
		assert_eq!(left(30_000), "<1m");
		assert_eq!(left(38 * 60_000), "38m");
		assert_eq!(left(252 * 60_000), "4h12m");
	}
}
