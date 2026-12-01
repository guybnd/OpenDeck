//! Real project-thread states from the relay file.
//!
//! A cloud "deck relay" thread in the Claude project reads every thread's state (the project's
//! own thread list) and copies it to a file on this PC on each change, plus a periodic
//! re-copy as a heartbeat. Shape:
//! `{"v":1,"project":"chan_..","updatedAt":"..","relayThread":"cmsg_..",
//!   "threads":[{"id":"cmsg_..","title":"..","state":"blocked","bucket":"..","resolved":false,
//!   "lastActivity":"2026-12-01T05:20:11Z"}]}`
//!
//! Where the file is: env `AIDECK_RELAY_FILE`, else the path written in
//! `%LOCALAPPDATA%\aideck\relay.txt`. No file = feature off (toasts only).
//! Freshness = the file's modified time, so a heartbeat copy of unchanged content still counts.

use std::path::PathBuf;
use std::time::SystemTime;

use serde::Deserialize;

use crate::threads::{Book, Kind, Thread};

/// Older than this (no copy, not even a heartbeat), the relay keys say "stale".
pub const STALE_MS: u64 = 45 * 60 * 1000;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Row {
	pub id: String,
	#[serde(default)]
	pub title: String,
	#[serde(default)]
	pub state: String,
	#[serde(default)]
	pub resolved: bool,
	#[serde(default, rename = "lastActivity")]
	pub last_activity: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
	pub v: u32,
	pub project: String,
	#[serde(default)]
	pub threads: Vec<Row>,
}

pub fn parse(text: &str) -> Option<Snapshot> {
	let snap: Snapshot = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
	(snap.v == 1 && snap.project.starts_with("chan_")).then_some(snap)
}

pub fn kind_of(state: &str) -> Kind {
	match state {
		"blocked" | "failed" => Kind::NeedsYou,
		"review_ready" | "done" => Kind::Done,
		_ => Kind::Update,
	}
}

/// Short label for the key's bottom line.
pub fn label(state: &str) -> &'static str {
	match state {
		"blocked" => "needs you",
		"failed" => "failed",
		"review_ready" => "review",
		"done" => "done",
		"working" => "working",
		"stopped" => "stopped",
		_ => "",
	}
}

/// Text for the deck strip and the CLI.
fn describe(state: &str) -> &'static str {
	match state {
		"blocked" => "waiting on you",
		"failed" => "failed",
		"review_ready" => "ready for review",
		"done" => "done",
		"working" => "working",
		"stopped" => "stopped (machine off)",
		_ => "unknown state",
	}
}

/// Fold a snapshot into the book: one entry per unresolved thread, keyed by its `cmsg_` id.
/// A thread that moves into blocked/failed/review/done becomes unread and is returned as news
/// (unless `quiet`: first read after start). Moving back to working marks it read (you
/// answered). Threads gone or resolved are dropped.
pub fn merge(book: &mut Book, snap: &Snapshot, quiet: bool) -> Vec<Thread> {
	let project = book
		.threads
		.iter()
		.find(|t| t.project_id == snap.project && t.thread_id.is_none())
		.map(|t| t.project.clone())
		.or_else(|| {
			book.threads
				.iter()
				.find(|t| t.project_id == snap.project)
				.map(|t| t.project.clone())
		})
		.unwrap_or_else(|| "Project".to_owned());
	let live: Vec<&Row> = snap.threads.iter().filter(|r| !r.resolved).collect();
	book.threads.retain(|t| {
		t.thread_id.is_none()
			|| t.project_id != snap.project
			|| live.iter().any(|r| Some(&r.id) == t.thread_id.as_ref())
	});
	let mut fresh = Vec::new();
	for row in live {
		let kind = kind_of(&row.state);
		let at_ms = crate::logusage::parse_timestamp(&row.last_activity).unwrap_or(0);
		let text = describe(&row.state).to_owned();
		match book
			.threads
			.iter_mut()
			.find(|t| t.thread_id.as_ref() == Some(&row.id))
		{
			Some(old) => {
				let changed = old.state.as_deref() != Some(row.state.as_str());
				old.title = Some(row.title.clone());
				old.at_ms = old.at_ms.max(at_ms);
				old.project.clone_from(&project);
				if changed {
					old.state = Some(row.state.clone());
					old.kind = kind;
					old.text = text;
					if kind == Kind::Update {
						old.seen = true;
						old.unread = 0;
					} else {
						old.seen = false;
						old.unread += 1;
						if !quiet {
							fresh.push(old.clone());
						}
					}
				}
			}
			None => {
				let news = kind != Kind::Update;
				let thread = Thread {
					key: row.id.clone(),
					project_id: snap.project.clone(),
					project: project.clone(),
					text,
					kind,
					at_ms,
					seen: !news,
					unread: news as u32,
					thread_id: Some(row.id.clone()),
					title: Some(row.title.clone()),
					state: Some(row.state.clone()),
				};
				if news && !quiet {
					fresh.push(thread.clone());
				}
				book.threads.push(thread);
			}
		}
	}
	fresh
}

/// The relay file's path, if set up.
pub fn path() -> Option<PathBuf> {
	if let Some(p) = std::env::var_os("AIDECK_RELAY_FILE").filter(|p| !p.is_empty()) {
		return Some(PathBuf::from(p));
	}
	let config = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
		.join("aideck")
		.join("relay.txt");
	let line = std::fs::read_to_string(config).ok()?;
	let line = line.trim().trim_start_matches('\u{feff}').trim_matches('"');
	(!line.is_empty()).then(|| PathBuf::from(line))
}

fn mtime_ms(time: SystemTime) -> u64 {
	time.duration_since(SystemTime::UNIX_EPOCH)
		.map(|d| d.as_millis() as u64)
		.unwrap_or(0)
}

/// What the poll loop remembers between reads.
#[derive(Default)]
pub struct Watch {
	/// Modified time (epoch ms) of the last file read; 0 = never.
	pub seen_ms: u64,
	last_error: Option<String>,
}

impl Watch {
	/// The snapshot when the file changed since the last call (None if unchanged or missing).
	pub fn poll(&mut self) -> Option<Snapshot> {
		let path = path()?;
		let modified = match std::fs::metadata(&path).and_then(|m| m.modified()) {
			Ok(m) => mtime_ms(m),
			Err(error) => {
				self.report(format!("{}: {error}", path.display()));
				return None;
			}
		};
		if modified == self.seen_ms {
			return None;
		}
		let text = std::fs::read_to_string(&path).ok()?;
		let Some(snap) = parse(&text) else {
			// Maybe mid-copy: try again next poll.
			self.report(format!("{}: not a relay file (yet)", path.display()));
			return None;
		};
		self.seen_ms = modified;
		if self.last_error.take().is_some() {
			log::info!("relay: reading {} again", path.display());
		}
		Some(snap)
	}

	fn report(&mut self, error: String) {
		if self.last_error.as_ref() != Some(&error) {
			log::warn!("relay: {error}");
			self.last_error = Some(error);
		}
	}
}

/// "stale" once the file hasn't been copied for [`STALE_MS`].
pub fn is_stale(now_ms: u64, file_ms: u64) -> bool {
	file_ms > 0 && now_ms.saturating_sub(file_ms) > STALE_MS
}

#[cfg(test)]
mod tests {
	use super::*;

	const FILE: &str = r#"{
 "v": 1,
 "project": "chan_01LrQ",
 "updatedAt": "2026-12-01T05:20:13.222Z",
 "relayThread": "cmsg_relay",
 "threads": [
  {"id": "cmsg_a", "title": "Give AI Dock a premium visual design", "state": "working", "bucket": "working", "resolved": false, "lastActivity": "2026-12-01T05:20:11Z"},
  {"id": "cmsg_b", "title": "Make deck keys readable", "state": "review_ready", "bucket": "review_ready", "resolved": false, "lastActivity": "2026-12-01T04:45:30Z"},
  {"id": "cmsg_c", "title": "Old finished", "state": "done", "bucket": "completed", "resolved": true, "lastActivity": "2026-12-01T04:44:43Z"}
 ]
}"#;

	fn snap(rows: &[(&str, &str, bool)]) -> Snapshot {
		Snapshot {
			v: 1,
			project: "chan_01LrQ".into(),
			threads: rows
				.iter()
				.map(|(id, state, resolved)| Row {
					id: (*id).into(),
					title: format!("Thread {id}"),
					state: (*state).into(),
					resolved: *resolved,
					last_activity: "2026-12-01T05:20:11Z".into(),
				})
				.collect(),
		}
	}

	#[test]
	fn parses_real_file() {
		let s = parse(&format!("\u{feff}{FILE}")).unwrap();
		assert_eq!(s.project, "chan_01LrQ");
		assert_eq!(s.threads.len(), 3);
		assert_eq!(s.threads[1].state, "review_ready");
		assert!(s.threads[2].resolved);
		assert_eq!(parse("{\"v\":2,\"project\":\"chan_x\"}"), None);
		assert_eq!(parse("{\"v\":1,\"pro"), None, "half-written file");
	}

	#[test]
	fn merges_states() {
		let mut book = Book::default();
		// First read: entries appear, nothing announced; review is unread, working is not.
		let s = parse(FILE).unwrap();
		assert!(merge(&mut book, &s, true).is_empty());
		assert_eq!(book.threads.len(), 2, "resolved thread skipped");
		let a = book.threads.iter().find(|t| t.key == "cmsg_a").unwrap();
		assert!(a.seen);
		assert_eq!(
			a.title.as_deref(),
			Some("Give AI Dock a premium visual design")
		);
		assert_eq!(a.url(), "claude://code/project/chan_01LrQ?thread=cmsg_a");
		assert_eq!(a.at_ms, 1_796_102_411_000);
		assert_eq!(book.unseen(), (0, 1));

		// a blocks: news, real needs-you, first in order.
		let fresh = merge(
			&mut book,
			&snap(&[
				("cmsg_a", "blocked", false),
				("cmsg_b", "review_ready", false),
			]),
			false,
		);
		assert_eq!(fresh.len(), 1);
		assert_eq!(fresh[0].text, "waiting on you");
		assert_eq!(book.ordered()[0].key, "cmsg_a");
		assert_eq!(book.unseen(), (1, 1));
		// Pressing it reads it, but it still waits on you.
		book.mark_seen("cmsg_a");
		assert_eq!(book.unseen(), (1, 1));
		assert_eq!(book.ordered()[0].key, "cmsg_a");
		// Same snapshot again: no news.
		assert!(
			merge(
				&mut book,
				&snap(&[
					("cmsg_a", "blocked", false),
					("cmsg_b", "review_ready", false)
				]),
				false
			)
			.is_empty()
		);
		// You answered: back to working, read. b resolved: gone.
		merge(
			&mut book,
			&snap(&[
				("cmsg_a", "working", false),
				("cmsg_b", "review_ready", true),
			]),
			false,
		);
		assert_eq!(book.threads.len(), 1);
		assert_eq!(book.unseen(), (0, 0));
		assert_eq!(book.threads[0].kind, Kind::Update);
	}

	#[test]
	fn keeps_toast_entries_and_project_name() {
		let mut book = Book::default();
		book.threads.push(Thread {
			key: "chan_01LrQ".into(),
			project_id: "chan_01LrQ".into(),
			project: "AI Dock".into(),
			text: "Project chat reply".into(),
			kind: Kind::Update,
			at_ms: 5,
			seen: true,
			unread: 0,
			thread_id: None,
			title: None,
			state: None,
		});
		merge(&mut book, &snap(&[("cmsg_a", "failed", false)]), false);
		assert_eq!(book.threads.len(), 2);
		let a = book.threads.iter().find(|t| t.key == "cmsg_a").unwrap();
		assert_eq!(a.project, "AI Dock");
		assert!(a.blocked());
		assert_eq!(crate::threads::toast_line(a), "Thread cmsg_a: failed");
		// A relay thread survives prune however old; the toast entry ages out.
		book.prune(10 * crate::threads::KEEP_MS);
		assert_eq!(book.threads.len(), 1);
		assert_eq!(book.threads[0].key, "cmsg_a");
	}

	#[test]
	fn staleness() {
		assert!(!is_stale(1_000, 0), "no file yet is not stale");
		assert!(!is_stale(STALE_MS, 1));
		assert!(is_stale(STALE_MS + 2, 1));
		assert_eq!(label("blocked"), "needs you");
		assert_eq!(kind_of("stopped"), Kind::Update);
	}
}
