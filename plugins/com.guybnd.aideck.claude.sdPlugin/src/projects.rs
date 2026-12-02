//! Live Claude Code project threads from the `aideck-projects` mod (repo `mods/aideck-projects`).
//!
//! The mod runs inside Guy's local Claude Code sessions, signed in as him, and reads the same
//! API the Claude app uses for Projects (`/v1/code/channels/...`). It writes
//! `%LOCALAPPDATA%\aideck\projects\state.json` (heartbeat at least every 30 s) and carries out
//! answers the deck drops in `actions\<id>.json`, reporting in `results\<id>.json`.
//!
//! State shape (v2): `{"v":2,"updatedAt":"..","projects":[{"id":"chan_..","name":"..",
//! "unread":bool}],"threads":[{"id":"cmsg_..","project":"chan_..","title":"..",
//! "status":"needs_input|failed|working|idle","working":bool,"unread":n,"lastActivity":"..",
//! "preview":".."|null,"decision":null|{"id":"cmsg_..","question":"..","options":[".."],
//! "recommended":n|null}}]}`
//!
//! When the file is fresher than [`FRESH_MS`] it wins over the cloud relay file
//! ([`crate::relay`]), which stays as the fallback for when no Claude session is open.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::relay::{Row, Snapshot};

/// The mod writes at least every 30 s; older than this, the relay file is used instead.
pub const FRESH_MS: u64 = 2 * 60 * 1000;

/// A string field the mod may write as `null`: read as "".
fn text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
	Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Project {
	pub id: String,
	#[serde(default, deserialize_with = "text")]
	pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Decision {
	/// The card's message id (also its decision id).
	pub id: String,
	#[serde(default, deserialize_with = "text")]
	pub question: String,
	#[serde(default)]
	pub options: Vec<String>,
	#[serde(default)]
	pub recommended: Option<usize>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ThreadRow {
	pub id: String,
	pub project: String,
	#[serde(default, deserialize_with = "text")]
	pub title: String,
	#[serde(default, deserialize_with = "text")]
	pub status: String,
	#[serde(default)]
	pub working: bool,
	#[serde(default)]
	pub unread: u32,
	#[serde(default, rename = "lastActivity", deserialize_with = "text")]
	pub last_activity: String,
	#[serde(default)]
	pub decision: Option<Decision>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct State {
	pub v: u32,
	#[serde(default)]
	pub projects: Vec<Project>,
	#[serde(default)]
	pub threads: Vec<ThreadRow>,
}

pub fn parse(text: &str) -> Option<State> {
	let state: State = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
	(state.v == 2).then_some(state)
}

/// The API's thread status in the relay's words (what [`crate::relay::merge`] understands).
pub fn relay_state(row: &ThreadRow) -> &'static str {
	match row.status.as_str() {
		"needs_input" => "blocked",
		"failed" => "failed",
		"working" => "working",
		_ if row.working => "working",
		// Idle with replies you haven't read: ready for you to look at.
		"idle" if row.unread > 0 => "review_ready",
		_ => "done",
	}
}

/// One relay snapshot per project (threads of projects with none are still listed, so their
/// old entries are dropped), plus project names and open decisions by thread id.
pub fn snapshots(
	state: &State,
) -> (
	Vec<Snapshot>,
	HashMap<String, String>,
	HashMap<String, Decision>,
) {
	let names = state
		.projects
		.iter()
		.map(|p| (p.id.clone(), p.name.clone()))
		.collect();
	let mut by_project: Vec<Snapshot> = state
		.projects
		.iter()
		.map(|p| Snapshot {
			v: 1,
			project: p.id.clone(),
			threads: Vec::new(),
		})
		.collect();
	let mut decisions = HashMap::new();
	for row in &state.threads {
		if let Some(d) = row
			.decision
			.as_ref()
			.filter(|d| d.id.starts_with("cmsg_") && (1..=4).contains(&d.options.len()))
		{
			decisions.insert(row.id.clone(), d.clone());
		}
		let snap = match by_project.iter_mut().find(|s| s.project == row.project) {
			Some(s) => s,
			None => {
				by_project.push(Snapshot {
					v: 1,
					project: row.project.clone(),
					threads: Vec::new(),
				});
				by_project.last_mut().unwrap()
			}
		};
		snap.threads.push(Row {
			id: row.id.clone(),
			title: row.title.clone(),
			state: relay_state(row).to_owned(),
			resolved: false,
			last_activity: row.last_activity.clone(),
		});
	}
	(by_project, names, decisions)
}

pub fn dir() -> Option<PathBuf> {
	if let Some(p) = std::env::var_os("AIDECK_PROJECTS_DIR").filter(|p| !p.is_empty()) {
		return Some(PathBuf::from(p));
	}
	// fork: the mod runs inside the Claude app's MSIX sandbox, so its folder may be the
	// sandboxed copy (plugins-shared/appdata.rs). Use the copy with the newest state.json; the
	// deck's actions go there too, where the mod surely sees them.
	let rel = PathBuf::from("aideck").join("projects");
	appdata::newest(&rel.join("state.json"))
		.and_then(|p| p.parent().map(PathBuf::from))
		.or_else(|| Some(appdata::local()?.join(rel)))
}

#[path = "../../../plugins-shared/appdata.rs"]
mod appdata;

/// The state file and its modified time (epoch ms), if present and parseable.
pub fn read() -> Option<(State, u64)> {
	let path = dir()?.join("state.json");
	let modified = std::fs::metadata(&path)
		.and_then(|m| m.modified())
		.ok()?
		.duration_since(std::time::UNIX_EPOCH)
		.ok()?
		.as_millis() as u64;
	let state = parse(&std::fs::read_to_string(&path).ok()?)?;
	Some((state, modified))
}

/// Something for the mod to send: pick `option` on decision card `decision` ("choose"), or
/// fork: resolve thread `thread` ("resolve", from the deck's project view).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Action {
	pub v: u32,
	pub id: String,
	pub kind: &'static str,
	pub project: String,
	#[serde(skip_serializing_if = "String::is_empty")]
	pub decision: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub option: Option<usize>,
	#[serde(skip_serializing_if = "String::is_empty")]
	pub thread: String,
}

impl Action {
	pub fn choose(id: String, project: &str, decision: &str, option: usize) -> Self {
		Action {
			v: 1,
			id,
			kind: "choose",
			project: project.to_owned(),
			decision: decision.to_owned(),
			option: Some(option),
			thread: String::new(),
		}
	}

	pub fn resolve(id: String, project: &str, thread: &str) -> Self {
		Action {
			v: 1,
			id,
			kind: "resolve",
			project: project.to_owned(),
			decision: String::new(),
			option: None,
			thread: thread.to_owned(),
		}
	}
}

/// Drop the action for the mod (written to a temp name first, so it never reads half a file).
pub fn send(action: &Action) -> Result<(), String> {
	let dir = dir().ok_or("no LOCALAPPDATA")?.join("actions");
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	let text = serde_json::to_string(action).map_err(|e| e.to_string())?;
	let temp = dir.join(format!("{}.json.temp", action.id));
	std::fs::write(&temp, text).map_err(|e| e.to_string())?;
	// Windows: a virus scanner may hold the new file for a moment ("Access is denied").
	let target = dir.join(format!("{}.json", action.id));
	let mut last = String::new();
	for _ in 0..10 {
		match std::fs::rename(&temp, &target) {
			Ok(()) => return Ok(()),
			Err(e) => last = e.to_string(),
		}
		std::thread::sleep(std::time::Duration::from_millis(50));
	}
	let _ = std::fs::remove_file(&temp);
	Err(last)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Outcome {
	pub id: String,
	pub ok: bool,
	#[serde(default)]
	pub error: Option<String>,
}

/// Results the mod wrote, removed once read.
pub fn take_results() -> Vec<Outcome> {
	let Some(dir) = dir().map(|d| d.join("results")) else {
		return Vec::new();
	};
	let mut out = Vec::new();
	for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
		let path = entry.path();
		if path.extension().is_none_or(|e| e != "json") {
			continue;
		}
		if let Some(o) = std::fs::read_to_string(&path)
			.ok()
			.and_then(|t| serde_json::from_str::<Outcome>(&t).ok())
		{
			out.push(o);
			let _ = std::fs::remove_file(&path);
		}
	}
	out
}

pub fn new_id() -> String {
	use std::sync::atomic::{AtomicU64, Ordering};
	static N: AtomicU64 = AtomicU64::new(0);
	format!(
		"deck-{}-{}",
		crate::usage::now_ms(),
		N.fetch_add(1, Ordering::Relaxed)
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	const FILE: &str = r#"{"v":2,"updatedAt":"2026-12-01T13:00:00Z",
	 "projects":[{"id":"chan_A","name":"AI Dock","unread":true},{"id":"chan_B","name":"Poetools","unread":false}],
	 "threads":[
	  {"id":"cmsg_1","project":"chan_A","title":"Explore a Claude mod","status":"needs_input","working":false,"unread":2,
	   "lastActivity":"2026-12-01T12:59:00Z","preview":"Which?","decision":{"id":"cmsg_card","question":"Ship it?","options":["Yes","No"],"recommended":0}},
	  {"id":"cmsg_2","project":"chan_A","title":"Visual design","status":"idle","working":false,"unread":1,"lastActivity":"2026-12-01T12:00:00Z","preview":null,"decision":null},
	  {"id":"cmsg_3","project":"chan_A","title":null,"status":"idle","working":false,"unread":0,"lastActivity":null},
	  {"id":"cmsg_4","project":"chan_A","title":"Busy","status":"idle","working":true,"unread":0,"lastActivity":"2026-12-01T10:00:00Z"}
	 ]}"#;

	#[test]
	fn parses_and_maps() {
		let s = parse(FILE).unwrap();
		assert_eq!(s.threads.len(), 4);
		assert_eq!(parse(r#"{"v":1,"project":"chan_x"}"#), None);
		let states: Vec<&str> = s.threads.iter().map(relay_state).collect();
		assert_eq!(states, ["blocked", "review_ready", "done", "working"]);
		let (snaps, names, decisions) = snapshots(&s);
		assert_eq!(
			snaps.len(),
			2,
			"a project with no threads still clears old entries"
		);
		assert_eq!(snaps[0].threads.len(), 4);
		assert!(snaps[1].threads.is_empty());
		assert_eq!(names["chan_B"], "Poetools");
		assert_eq!(decisions["cmsg_1"].options, ["Yes", "No"]);
		assert!(!decisions.contains_key("cmsg_2"));
	}

	#[test]
	fn merges_into_book_with_names() {
		let s = parse(FILE).unwrap();
		let (snaps, _, _) = snapshots(&s);
		let mut book = crate::threads::Book::default();
		for snap in &snaps {
			crate::relay::merge(&mut book, snap, true);
		}
		assert_eq!(book.threads.len(), 4);
		assert_eq!(book.ordered()[0].key, "cmsg_1");
		assert!(book.ordered()[0].blocked());
	}

	#[test]
	fn actions_round_trip() {
		let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("target")
			.join(format!("aideck-projects-test-{}", std::process::id()));
		// SAFETY: only this test reads AIDECK_PROJECTS_DIR.
		unsafe { std::env::set_var("AIDECK_PROJECTS_DIR", &dir) };
		let a = Action::choose(new_id(), "chan_A", "cmsg_card", 1);
		send(&a).unwrap();
		let written: serde_json::Value = serde_json::from_str(
			&std::fs::read_to_string(dir.join("actions").join(format!("{}.json", a.id))).unwrap(),
		)
		.unwrap();
		assert_eq!(written["kind"], "choose");
		assert_eq!(written["option"], 1);
		assert!(written.get("thread").is_none());
		let r = serde_json::to_value(Action::resolve("r1".into(), "chan_A", "cmsg_t")).unwrap();
		assert_eq!(r["kind"], "resolve");
		assert_eq!(r["thread"], "cmsg_t");
		assert!(r.get("decision").is_none() && r.get("option").is_none());
		std::fs::create_dir_all(dir.join("results")).unwrap();
		std::fs::write(
			dir.join("results").join("x.json"),
			r#"{"id":"x","ok":false,"status":403,"error":"refused","at":"t"}"#,
		)
		.unwrap();
		let r = take_results();
		assert_eq!(r.len(), 1);
		assert!(!r[0].ok);
		assert!(take_results().is_empty(), "removed once read");
		let _ = std::fs::remove_dir_all(&dir);
	}
}
