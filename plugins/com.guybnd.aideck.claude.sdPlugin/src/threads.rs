//! Claude Projects threads on the deck (read-only), from the Claude desktop app's Windows toasts.
//!
//! Projects have no API, so we read what the app already tells Windows. Each project reply
//! toast lands in `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db`
//! (handler `Claude_<pkg>!Claude`), opened read-only and polled:
//! - `Tag` = `channel-thread-<chan_id>-cm~<16 hex>`: one per thread (the hash is not a `cmsg_` id),
//! - `Group` = `group-chan_<id>`,
//! - `Payload` = `<toast><header title="<project>"/>..<text><project></text><text>Claude: <~130 chars></text>`,
//! - `ArrivalTime` = FILETIME.
//!
//! Windows condenses older toasts (payload NULL) after ~20 newer ones and keeps ~100 per app,
//! so each payload is captured as it arrives and kept in `%LOCALAPPDATA%\aideck\threads.json`.
//! No thread id in the toast means a press opens the project (`claude://code/project/<chan>`),
//! not the exact thread.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Threads older than this drop off the deck.
pub const KEEP_MS: u64 = 24 * 60 * 60 * 1000;
/// At most this many threads are kept.
pub const MAX_THREADS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
	/// The reply asks something of you (question, decision, blocker).
	NeedsYou,
	/// The reply reports finished work.
	Done,
	/// Any other update.
	Update,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
	/// `chan_<id>`: replies are grouped per project, because every toast's Tag is unique
	/// (`cm~<hash>` is per message) and carries no thread id.
	pub key: String,
	/// `chan_<id>`.
	pub project_id: String,
	pub project: String,
	/// Latest reply, without the "Claude: " prefix.
	pub text: String,
	pub kind: Kind,
	/// Epoch ms of the latest reply.
	pub at_ms: u64,
	/// Pressed (or seen on start) since the latest reply.
	pub seen: bool,
	/// Replies since it was last pressed.
	#[serde(default)]
	pub unread: u32,
	/// `cmsg_<id>` when the entry is one real thread from the relay file ([`crate::relay`]).
	#[serde(default)]
	pub thread_id: Option<String>,
	/// Thread title (relay entries).
	#[serde(default)]
	pub title: Option<String>,
	/// Thread state from the relay: working, blocked, review_ready, done, failed, stopped.
	#[serde(default)]
	pub state: Option<String>,
}

impl Thread {
	/// Real "waiting on you" (relay says blocked/failed), not a guess from reply text.
	pub fn blocked(&self) -> bool {
		self.thread_id.is_some() && self.kind == Kind::NeedsYou
	}

	/// Where a press goes: the exact thread when known, else the project.
	pub fn url(&self) -> String {
		match &self.thread_id {
			Some(id) => format!("{}?thread={id}", project_url(&self.project_id)),
			None => project_url(&self.project_id),
		}
	}
}

/// One toast row from the database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
	pub tag: String,
	pub group: String,
	/// FILETIME.
	pub arrival: i64,
	pub payload: Option<String>,
}

/// FILETIME (100 ns since 1601) to epoch ms.
pub fn filetime_ms(filetime: i64) -> u64 {
	const EPOCH_DIFF_MS: i64 = 11_644_473_600_000;
	(filetime / 10_000 - EPOCH_DIFF_MS).max(0) as u64
}

fn unescape(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut rest = text;
	while let Some(i) = rest.find('&') {
		out.push_str(&rest[..i]);
		rest = &rest[i..];
		let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
			out.push('&');
			rest = &rest[1..];
			continue;
		};
		let entity = &rest[1..end];
		let decoded = match entity {
			"amp" => Some('&'),
			"lt" => Some('<'),
			"gt" => Some('>'),
			"quot" => Some('"'),
			"apos" => Some('\''),
			_ => entity
				.strip_prefix("#x")
				.and_then(|h| u32::from_str_radix(h, 16).ok())
				.or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
				.and_then(char::from_u32),
		};
		match decoded {
			Some(c) => {
				out.push(c);
				rest = &rest[end + 1..];
			}
			None => {
				out.push('&');
				rest = &rest[1..];
			}
		}
	}
	out.push_str(rest);
	out
}

/// `attr="value"` inside the first `<tag ...>`.
fn attr(xml: &str, tag: &str, name: &str) -> Option<String> {
	let start = xml.find(&format!("<{tag} "))?;
	let open = &xml[start..start + xml[start..].find('>')?];
	let key = format!(" {name}=\"");
	let from = open.find(&key)? + key.len();
	let len = open[from..].find('"')?;
	Some(unescape(&open[from..from + len]))
}

/// Text of every `<text ...>..</text>` node, in order.
fn texts(xml: &str) -> Vec<String> {
	let mut out = Vec::new();
	let mut rest = xml;
	while let Some(i) = rest.find("<text") {
		rest = &rest[i + 5..];
		// `<text>` or `<text attr..>`, not `<texts`.
		if !rest.starts_with('>') && !rest.starts_with(' ') {
			continue;
		}
		let Some(gt) = rest.find('>') else { break };
		if rest[..gt].ends_with('/') {
			rest = &rest[gt + 1..];
			continue;
		}
		rest = &rest[gt + 1..];
		let Some(end) = rest.find("</text>") else {
			break;
		};
		out.push(unescape(&rest[..end]));
		rest = &rest[end + 7..];
	}
	out
}

/// `chan_<id>` from the Group (`group-chan_<id>`) or Tag.
pub fn project_id(toast: &Toast) -> Option<String> {
	let from = |s: &str| {
		let i = s.find("chan_")?;
		let id: String = s[i..]
			.chars()
			.take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
			.collect();
		(id.len() > 5).then_some(id)
	};
	from(&toast.group).or_else(|| from(&toast.tag))
}

/// Guess what a reply wants from its first ~130 chars.
pub fn classify(text: &str) -> Kind {
	let lower = text.to_lowercase();
	const NEEDS: [&str; 14] = [
		"?",
		"tl;dr",
		"decision",
		"decide",
		"need your",
		"needs your",
		"need you",
		"blocked",
		"waiting on you",
		"waiting for you",
		"approve",
		"your call",
		"pick ",
		"can you ",
	];
	const DONE: [&str; 8] = [
		"merged",
		"done",
		"finished",
		"shipped",
		"complete",
		"pr is open",
		"opened pr",
		"all set",
	];
	if NEEDS.iter().any(|w| lower.contains(w)) {
		Kind::NeedsYou
	} else if DONE.iter().any(|w| lower.contains(w)) {
		Kind::Done
	} else {
		Kind::Update
	}
}

/// A project reply from a toast row (None for condensed rows or other toasts).
pub fn parse(toast: &Toast) -> Option<Thread> {
	if !toast.tag.starts_with("channel-thread-") {
		return None;
	}
	let project_id = project_id(toast)?;
	let xml = toast.payload.as_deref()?;
	let texts = texts(xml);
	let project = attr(xml, "header", "title")
		.or_else(|| texts.first().cloned())
		.map(|p| p.trim().to_owned())
		.filter(|p| !p.is_empty())
		.unwrap_or_else(|| "Project".to_owned());
	let body = texts.get(1).or(texts.first())?;
	let text = body
		.trim()
		.strip_prefix("Claude:")
		.unwrap_or(body)
		.trim()
		.to_owned();
	Some(Thread {
		key: project_id.clone(),
		project_id,
		project,
		kind: classify(&text),
		text,
		at_ms: filetime_ms(toast.arrival),
		seen: false,
		unread: 1,
		thread_id: None,
		title: None,
		state: None,
	})
}

/// Projects seen so far, newest reply per project.
#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Book {
	pub threads: Vec<Thread>,
	/// Newest ArrivalTime read (FILETIME), so each poll only reads new rows.
	pub last_arrival: i64,
}

impl Book {
	/// Take in new rows. `initial`: first read after start, so nothing counts as news.
	/// Returns the threads that got a new reply (for the deck toast).
	pub fn absorb(&mut self, toasts: &[Toast], initial: bool) -> Vec<Thread> {
		let mut fresh = Vec::new();
		for toast in toasts {
			self.last_arrival = self.last_arrival.max(toast.arrival);
			let Some(mut thread) = parse(toast) else {
				continue;
			};
			if initial {
				thread.seen = true;
				thread.unread = 0;
			}
			match self.threads.iter_mut().find(|t| t.key == thread.key) {
				Some(old)
					if old.at_ms > thread.at_ms
						|| (old.at_ms == thread.at_ms && old.text == thread.text) =>
				{
					continue;
				}
				Some(old) => {
					if !initial && !old.seen {
						thread.unread += old.unread;
						// An unread reply that needed you still does.
						if old.kind == Kind::NeedsYou {
							thread.kind = Kind::NeedsYou;
						}
					}
					*old = thread.clone();
				}
				None => self.threads.push(thread.clone()),
			}
			if !initial {
				fresh.push(thread);
			}
		}
		fresh
	}

	/// Drop old threads and keep the newest [`MAX_THREADS`].
	pub fn prune(&mut self, now_ms: u64) {
		// Relay threads leave when the relay drops them, however old (a blocked one still is).
		self.threads
			.retain(|t| t.thread_id.is_some() || now_ms.saturating_sub(t.at_ms) < KEEP_MS);
		self.threads.sort_by_key(|t| std::cmp::Reverse(t.at_ms));
		self.threads.truncate(MAX_THREADS);
	}

	/// Deck order: unseen needs-you (and threads the relay says wait on you), unseen others,
	/// then seen; newest first within each.
	pub fn ordered(&self) -> Vec<Thread> {
		let mut list = self.threads.clone();
		list.sort_by_key(|t| {
			let rank = match (t.seen, t.kind) {
				_ if t.blocked() => 0,
				(false, Kind::NeedsYou) => 0,
				(false, _) => 1,
				(true, _) => 2,
			};
			(rank, std::cmp::Reverse(t.at_ms))
		});
		list
	}

	pub fn mark_seen(&mut self, key: &str) -> bool {
		match self.threads.iter_mut().find(|t| t.key == key && !t.seen) {
			Some(t) => {
				t.seen = true;
				t.unread = 0;
				true
			}
			None => false,
		}
	}

	pub fn unseen(&self) -> (usize, usize) {
		let needs = self
			.threads
			.iter()
			.filter(|t| t.blocked() || (!t.seen && t.kind == Kind::NeedsYou))
			.count();
		let other = self
			.threads
			.iter()
			.filter(|t| !t.seen && t.kind != Kind::NeedsYou)
			.count();
		(needs, other)
	}
}

/// `claude://code/project/<chan>` (the app's router; opens the project, not the thread).
pub fn project_url(project_id: &str) -> String {
	format!("claude://code/project/{project_id}")
}

/// One line for the deck's message strip.
pub fn toast_line(thread: &Thread) -> String {
	format!(
		"{}: {}",
		thread.title.as_ref().unwrap_or(&thread.project),
		thread.text
	)
}

fn state_path() -> Option<PathBuf> {
	std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("aideck").join("threads.json"))
}

pub fn load() -> Book {
	state_path()
		.and_then(|p| std::fs::read_to_string(p).ok())
		.and_then(|t| serde_json::from_str(&t).ok())
		.unwrap_or_default()
}

pub fn save(book: &Book) {
	let Some(path) = state_path() else { return };
	if let Some(dir) = path.parent() {
		let _ = std::fs::create_dir_all(dir);
	}
	let Ok(text) = serde_json::to_string(book) else {
		return;
	};
	let temp = path.with_extension("json.temp");
	if std::fs::write(&temp, text).is_ok() {
		let _ = std::fs::rename(&temp, &path);
	}
}

/// Rows from the Claude app's toasts newer than `after` (FILETIME), oldest first.
#[cfg(windows)]
pub fn read_since(after: i64) -> Result<Vec<Toast>, String> {
	use rusqlite::{Connection, OpenFlags};
	let local = std::env::var_os("LOCALAPPDATA").ok_or("no LOCALAPPDATA")?;
	let path = PathBuf::from(local)
		.join("Microsoft")
		.join("Windows")
		.join("Notifications")
		.join("wpndatabase.db");
	let uri = format!("file:{}?mode=ro", path.to_string_lossy().replace('\\', "/"));
	let conn = Connection::open_with_flags(
		uri,
		OpenFlags::SQLITE_OPEN_READ_ONLY
			| OpenFlags::SQLITE_OPEN_URI
			| OpenFlags::SQLITE_OPEN_NO_MUTEX,
	)
	.map_err(|e| format!("open: {e}"))?;
	let _ = conn.busy_timeout(std::time::Duration::from_millis(500));
	let mut stmt = conn
		.prepare(
			"SELECT n.[Tag], n.[Group], n.[ArrivalTime], n.[Payload]
			 FROM Notification n JOIN NotificationHandler h ON n.[HandlerId] = h.[RecordId]
			 WHERE h.[PrimaryId] LIKE 'Claude%!Claude' AND n.[ArrivalTime] > ?1
			 ORDER BY n.[ArrivalTime]",
		)
		.map_err(|e| format!("query: {e}"))?;
	let rows = stmt
		.query_map([after], |row| {
			let payload: Option<Vec<u8>> = match row.get_ref(3)? {
				rusqlite::types::ValueRef::Blob(b) => Some(b.to_vec()),
				rusqlite::types::ValueRef::Text(t) => Some(t.to_vec()),
				_ => None,
			};
			Ok(Toast {
				tag: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
				group: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
				arrival: row.get(2)?,
				payload: payload.map(|p| String::from_utf8_lossy(&p).into_owned()),
			})
		})
		.map_err(|e| format!("rows: {e}"))?;
	Ok(rows.flatten().collect())
}

#[cfg(not(windows))]
pub fn read_since(_after: i64) -> Result<Vec<Toast>, String> {
	Err("project threads are read from Windows notifications".to_owned())
}

#[cfg(test)]
mod tests {
	use super::*;

	const T: i64 = 134405241088136192; // 2026-11-30T14:55:08Z

	fn toast(tag: &str, text: &str, arrival: i64) -> Toast {
		Toast {
			tag: format!("channel-thread-chan_01TFAVQEVFL8KKQ8fhVfpfJo-cm~{tag}"),
			group: "group-chan_01TFAVQEVFL8KKQ8fhVfpfJo".to_owned(),
			arrival,
			payload: Some(format!(
				r#"<toast><header id="group-chan_01TFAVQEVFL8KKQ8fhVfpfJo" title="Poe &amp; tools" arguments="" /><visual><binding template="ToastGeneric"><text>Poe &amp; tools</text><text>Claude: {text}</text></binding></visual></toast>"#
			)),
		}
	}

	#[test]
	fn filetime_to_epoch() {
		// 2026-11-30T14:55:08.813Z
		assert_eq!(filetime_ms(T), 1_796_050_508_813);
		assert_eq!(filetime_ms(0), 0);
	}

	#[test]
	fn parses_real_shape() {
		let t = parse(&toast(
			"43ce4fc36adf5313",
			"The PoE 2 &lt;waystone&gt; fix is in. Merge it?",
			T,
		))
		.unwrap();
		assert_eq!(t.project, "Poe & tools");
		assert_eq!(t.project_id, "chan_01TFAVQEVFL8KKQ8fhVfpfJo");
		assert_eq!(t.text, "The PoE 2 <waystone> fix is in. Merge it?");
		assert_eq!(t.kind, Kind::NeedsYou);
		assert!(!t.seen);
		assert_eq!(
			project_url(&t.project_id),
			"claude://code/project/chan_01TFAVQEVFL8KKQ8fhVfpfJo"
		);
	}

	#[test]
	fn skips_condensed_and_foreign() {
		let mut condensed = toast("a", "x", T);
		condensed.payload = None;
		assert_eq!(parse(&condensed), None);
		let mut other = toast("a", "x", T);
		other.tag = "something-else".to_owned();
		assert_eq!(parse(&other), None);
	}

	#[test]
	fn classifies() {
		assert_eq!(classify("PR is open: PoE 2 filters"), Kind::Done);
		assert_eq!(classify("Merged #31 and cleaned up."), Kind::Done);
		assert_eq!(
			classify("Will do. Today's plan is three threads"),
			Kind::Update
		);
		assert_eq!(
			classify("Blocked: I need your OK to restart"),
			Kind::NeedsYou
		);
		assert_eq!(classify("TL;DR / decisions: pick A or B"), Kind::NeedsYou);
	}

	#[test]
	fn entities_and_odd_text() {
		assert_eq!(
			unescape("a &amp;&#33;&#x41; &bogus; & b"),
			"a &!A &bogus; & b"
		);
		assert_eq!(
			texts("<text/><texts>no</texts><text id=\"1\">yes</text>"),
			vec!["yes"]
		);
	}

	#[test]
	fn book_tracks_news() {
		let mut book = Book::default();
		// Start: existing toasts are history, not news.
		let fresh = book.absorb(
			&[
				toast("a", "Working on it", T - 10),
				toast("b", "Done, merged", T),
			],
			true,
		);
		assert!(fresh.is_empty());
		assert_eq!(book.last_arrival, T);
		assert_eq!(book.unseen(), (0, 0));
		assert_eq!(book.threads.len(), 1, "one entry per project");
		assert_eq!(book.threads[0].text, "Done, merged");
		// A reply that needs you, then a plain one: still needs you, 2 unread.
		let fresh = book.absorb(&[toast("c", "Which option?", T + 5)], false);
		assert_eq!(fresh.len(), 1);
		book.absorb(&[toast("d", "Working on it", T + 6)], false);
		assert_eq!(book.threads.len(), 1);
		assert_eq!(book.unseen(), (1, 0));
		let order = book.ordered();
		assert_eq!(order[0].kind, Kind::NeedsYou);
		assert_eq!(order[0].unread, 2);
		assert_eq!(order[0].text, "Working on it");
		// Same row read twice: no news.
		assert!(
			book.absorb(&[toast("d", "Working on it", T + 6)], false)
				.is_empty()
		);
		assert!(book.mark_seen(&order[0].key));
		assert!(!book.mark_seen(&order[0].key));
		assert_eq!(book.unseen(), (0, 0));
		assert_eq!(book.threads[0].unread, 0);
		// Another project is its own entry.
		let mut other = toast("e", "Hi", T + 7);
		other.group = "group-chan_02OTHER".into();
		other.tag = "channel-thread-chan_02OTHER-cm~e".into();
		book.absorb(&[other], false);
		assert_eq!(book.threads.len(), 2);
		assert_eq!(book.unseen(), (0, 1));
	}

	#[test]
	fn prune_keeps_recent() {
		let mut book = Book::default();
		let mut old = toast("old", "x", T - 25 * 3600 * 10_000_000);
		old.group = "group-chan_02OLD".into();
		old.tag = "channel-thread-chan_02OLD-cm~old".into();
		book.absorb(&[old, toast("new", "y", T)], false);
		book.prune(filetime_ms(T));
		assert_eq!(book.threads.len(), 1);
		assert_eq!(book.threads[0].text, "y");
	}
}
