//! Folder drill-down on the AI Dock home page (Guy's design, 2026-12-01; project view 2026-12-02).
//!
//! Three levels:
//! - Overview: top row = projects (repo folders, plus Claude projects from the relay) with a
//!   count of what needs you; bottom row = what's inside the framed one.
//! - Project view (left knob turn, or a project key): top row = the project's sessions/threads,
//!   most recent activity first (Guy, 2026-12-03: one order everywhere), framed one moved by the big knob (wraps, pages the
//!   row); bottom row = Chat / contextual / Resolve for the framed one.
//! - Session: pressed a session key. Top row as the project view, bottom row = its actions
//!   (and its prompts take over the page).
//!
//! Back = press the left knob: session -> project view -> overview -> let go of the pick.
//! Pure logic; wiring in main.rs, drawing in render_home.rs.

use std::time::{Duration, Instant};

use crate::sessions::{Session, State};

/// Keys per row on the home page.
pub const ROW: usize = 3;

/// Deck untouched this long: a prompt that needs you opens its session's level by itself.
pub const JUMP_IDLE: Duration = Duration::from_secs(30);

/// Left knob turn: the projects show across the top row this long before the project view.
pub const PEEK: Duration = Duration::from_millis(1500);

/// Something inside a project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Item {
	/// A local Claude Code session (id).
	Session(String),
	/// A cloud project thread (book key).
	Thread(String),
}

/// What nav needs to know about a cloud thread.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ThreadInfo {
	pub key: String,
	pub project: String,
	/// `chan_…` (for the project's chat).
	pub project_id: String,
	pub needs: bool,
	pub working: bool,
	/// Latest activity, epoch ms.
	pub at_ms: u64,
}

/// One project key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
	/// Stable id: "local:<folder>" or "cloud:<project>".
	pub id: String,
	pub name: String,
	pub items: Vec<Item>,
	/// How many items need you.
	pub needs: usize,
	pub working: bool,
	pub cloud: bool,
	/// Latest activity of anything inside, epoch ms (projects are ordered by it).
	pub at_ms: u64,
	/// Where its Chat key goes: the repo folder (local) or the `chan_…` id (cloud).
	pub open: String,
}

/// Path parts of the repo a working directory is in (cut before a worktree inside it).
fn repo_parts(cwd: &str) -> Vec<&str> {
	let parts: Vec<&str> = cwd.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
	let cut = parts
		.iter()
		.position(|p| p.eq_ignore_ascii_case(".worktrees") || p.eq_ignore_ascii_case(".claude"))
		.unwrap_or(parts.len());
	parts[..cut].to_vec()
}

/// Project folder of a working directory: the repo, not the worktree inside it
/// (`E:\Git\aideck\.worktrees\x` and `…/aideck/.claude/worktrees/x` are both "aideck").
pub fn project_of(cwd: &str) -> String {
	match repo_parts(cwd).last() {
		Some(name) if !name.ends_with(':') => (*name).to_owned(),
		_ => "Claude".to_owned(),
	}
}

/// The repo folder itself (`E:\Git\aideck\.worktrees\x` -> `E:\Git\aideck`). Empty for a drive root.
pub fn project_root(cwd: &str) -> String {
	let parts = repo_parts(cwd);
	if parts.last().is_none_or(|p| p.ends_with(':')) {
		return String::new();
	}
	if cwd.contains('\\') || parts[0].ends_with(':') {
		parts.join("\\")
	} else {
		format!("/{}", parts.join("/"))
	}
}

fn needs(s: &Session) -> bool {
	s.state == State::Waiting
}

/// A session's latest activity as epoch ms (`now` is `now_ms`).
pub fn session_ms(s: &Session, now: Instant, now_ms: u64) -> u64 {
	now_ms.saturating_sub(now.saturating_duration_since(s.last_event).as_millis() as u64)
}

/// Projects and the items inside them, most recent activity first (Guy, 2026-12-03: one
/// order, so keys don't jump between "needs you" and "recent"; what needs you shows in colour
/// and the count badge). Ties keep name / id order so equal times don't flicker.
pub fn groups(
	sessions: &[Session],
	threads: &[ThreadInfo],
	now: Instant,
	now_ms: u64,
) -> Vec<Group> {
	let mut out: Vec<Group> = Vec::new();
	let mut local: Vec<(&Session, u64)> = sessions
		.iter()
		.map(|s| (s, session_ms(s, now, now_ms)))
		.collect();
	local.sort_by(|(a, at), (b, bt)| bt.cmp(at).then_with(|| a.id.cmp(&b.id)));
	for (s, at_ms) in local {
		let name = project_of(&s.cwd);
		let id = format!("local:{}", name.to_lowercase());
		let g = match out.iter_mut().find(|g| g.id == id) {
			Some(g) => g,
			None => {
				out.push(Group {
					id,
					name,
					items: Vec::new(),
					needs: 0,
					working: false,
					cloud: false,
					at_ms: 0,
					open: project_root(&s.cwd),
				});
				out.last_mut().unwrap()
			}
		};
		g.items.push(Item::Session(s.id.clone()));
		g.needs += needs(s) as usize;
		g.working |= s.state == State::Working;
		g.at_ms = g.at_ms.max(at_ms);
	}
	let mut ordered: Vec<&ThreadInfo> = threads.iter().collect();
	ordered.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.key.cmp(&b.key)));
	for t in ordered {
		let id = format!("cloud:{}", t.project.to_lowercase());
		let g = match out.iter_mut().find(|g| g.id == id) {
			Some(g) => g,
			None => {
				out.push(Group {
					id,
					name: t.project.clone(),
					items: Vec::new(),
					needs: 0,
					working: false,
					cloud: true,
					at_ms: 0,
					open: t.project_id.clone(),
				});
				out.last_mut().unwrap()
			}
		};
		g.items.push(Item::Thread(t.key.clone()));
		g.needs += t.needs as usize;
		g.working |= t.working;
		g.at_ms = g.at_ms.max(t.at_ms);
	}
	out.sort_by(|a, b| {
		b.at_ms
			.cmp(&a.at_ms)
			.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
	});
	out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
	/// Overview: the projects row.
	#[default]
	Projects,
	/// One project fills the deck: its items on top, Chat / contextual / Resolve below.
	Project,
	/// Inside a project, one session picked (pressed).
	Session,
}

/// Where you are. Kept by id so live reordering doesn't move you.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Nav {
	pub level: Level,
	/// Picked project (group id). None = follow the most urgent.
	pub group: Option<String>,
	/// First item shown on the bottom row (overview).
	pub item_off: usize,
	/// Picked session (session level).
	pub session: Option<String>,
	/// Framed item (project view). None = the first (most urgent).
	pub framed: Option<Item>,
}

/// What a key shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
	Group { index: usize, framed: bool },
	Item { item: Item, framed: bool },
	Empty,
}

/// Project view, bottom middle: what the framed item wants next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ctx {
	/// A permission prompt is pending: allow it (Always / Deny: press the session key).
	Allow,
	/// A question (or a thread's decision card) is open: answer it on the deck.
	Answer,
	/// Working: stop it.
	Stop,
	/// Otherwise: open it.
	Open,
}

/// The contextual key for the framed item. Threads can't be stopped from here.
pub fn contextual(permission: bool, question: bool, working: bool, thread: bool) -> Ctx {
	if permission {
		Ctx::Allow
	} else if question {
		Ctx::Answer
	} else if working && !thread {
		Ctx::Stop
	} else {
		Ctx::Open
	}
}

/// First index of the page of `keys` that holds `at`.
pub fn page_start(at: usize, keys: usize) -> usize {
	at.checked_div(keys).map_or(0, |page| page * keys)
}

/// Something waiting for you, for the project view's ping key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
	pub group: String,
	pub item: Item,
	/// How long ago it started waiting (smaller = later).
	pub age: Duration,
}

/// The project view's ping key: the latest thing waiting for you in another project than
/// `current` (the one on screen). None = the key shows Chat.
pub fn ping<'a>(waiting: &'a [Waiting], current: Option<&str>) -> Option<&'a Waiting> {
	waiting
		.iter()
		.filter(|w| Some(w.group.as_str()) != current)
		.min_by_key(|w| w.age)
}

/// Is the left knob's projects peek still showing?
pub fn peeking(until: Option<Instant>, now: Instant) -> bool {
	until.is_some_and(|u| now < u)
}

impl Nav {
	/// Index of the picked project, falling back to the first (most urgent).
	pub fn group_index(&self, groups: &[Group]) -> Option<usize> {
		if groups.is_empty() {
			return None;
		}
		Some(
			self.group
				.as_ref()
				.and_then(|id| groups.iter().position(|g| &g.id == id))
				.unwrap_or(0),
		)
	}

	/// The picked project.
	pub fn group_of<'a>(&self, groups: &'a [Group]) -> Option<&'a Group> {
		groups.get(self.group_index(groups)?)
	}

	/// Index of the framed item in the picked project (project view and session level).
	fn framed_index(&self, groups: &[Group]) -> Option<usize> {
		let items = &self.group_of(groups)?.items;
		if items.is_empty() {
			return None;
		}
		let want = match self.level {
			Level::Session => self.session.clone().map(Item::Session),
			_ => self.framed.clone(),
		};
		Some(
			want.and_then(|w| items.iter().position(|it| *it == w))
				.unwrap_or(0),
		)
	}

	/// The framed item (project view: the big knob's frame; session level: the session).
	pub fn framed_item(&self, groups: &[Group]) -> Option<Item> {
		let i = self.framed_index(groups)?;
		self.group_of(groups)?.items.get(i).cloned()
	}

	/// Drop what no longer exists: a gone session goes back to its project's view, a gone
	/// project re-follows urgency on the overview.
	pub fn resolve(&mut self, groups: &[Group]) {
		if self
			.group
			.as_ref()
			.is_some_and(|id| !groups.iter().any(|g| &g.id == id))
		{
			*self = Nav::default();
		}
		let gi = self.group_index(groups);
		let inside = |item: &Item| gi.is_some_and(|i| groups[i].items.contains(item));
		if self.level == Level::Session
			&& !self
				.session
				.clone()
				.is_some_and(|s| inside(&Item::Session(s)))
		{
			self.level = if self.group.is_some() {
				Level::Project
			} else {
				Level::Projects
			};
			self.session = None;
		}
		if self.framed.as_ref().is_some_and(|f| !inside(f)) {
			self.framed = None;
		}
		if let Some(i) = gi {
			let max = groups[i].items.len().saturating_sub(ROW);
			self.item_off = self.item_off.min(max);
		}
	}

	/// Left knob turn: next/previous project (wrapping), into its project view. From the
	/// overview with nothing picked, the first click opens the framed (most urgent) project.
	pub fn turn_groups(&mut self, groups: &[Group], delta: i64) {
		let Some(i) = self.group_index(groups) else {
			return;
		};
		let next = if self.level == Level::Projects && self.group.is_none() {
			i
		} else {
			(i as i64 + delta).rem_euclid(groups.len() as i64) as usize
		};
		self.group = Some(groups[next].id.clone());
		self.level = Level::Project;
		self.session = None;
		self.framed = None;
		self.item_off = 0;
	}

	/// Big knob turn. Overview: scroll the bottom row. Project view: move the frame (wraps).
	/// Session level: move between the project's sessions. Returns the session now picked.
	pub fn turn_items(&mut self, groups: &[Group], delta: i64) -> Option<String> {
		let items = self.group_of(groups)?.items.clone();
		match self.level {
			Level::Projects => {
				let max = items.len().saturating_sub(ROW) as i64;
				self.item_off = (self.item_off as i64 + delta).clamp(0, max) as usize;
				None
			}
			Level::Project => {
				let at = self.framed_index(groups)?;
				let next = (at as i64 + delta).rem_euclid(items.len() as i64) as usize;
				self.framed = Some(items[next].clone());
				match &items[next] {
					Item::Session(id) => Some(id.clone()),
					Item::Thread(_) => None,
				}
			}
			Level::Session => {
				let sessions: Vec<&String> = items
					.iter()
					.filter_map(|it| match it {
						Item::Session(id) => Some(id),
						Item::Thread(_) => None,
					})
					.collect();
				let at = self
					.session
					.as_ref()
					.and_then(|s| sessions.iter().position(|x| *x == s))
					.unwrap_or(0);
				let next = (at as i64 + delta).clamp(0, sessions.len() as i64 - 1) as usize;
				self.session = sessions.get(next).map(|s| (*s).clone());
				self.framed = self.session.clone().map(Item::Session);
				self.session.clone()
			}
		}
	}

	/// Press a project (overview top row): open its project view.
	pub fn pick_group(&mut self, groups: &[Group], index: usize) {
		if let Some(g) = groups.get(index) {
			self.group = Some(g.id.clone());
			self.level = Level::Project;
			self.session = None;
			self.framed = None;
			self.item_off = 0;
		}
	}

	/// Frame an item in its project's view (a thread press).
	pub fn frame(&mut self, groups: &[Group], item: &Item) {
		if let Some(g) = groups.iter().find(|g| g.items.contains(item)) {
			self.group = Some(g.id.clone());
			self.level = Level::Project;
			self.session = None;
			self.framed = Some(item.clone());
		}
	}

	/// Drill into a session.
	pub fn enter(&mut self, groups: &[Group], session: &str) {
		let item = Item::Session(session.to_owned());
		if let Some(g) = groups.iter().find(|g| g.items.contains(&item)) {
			self.group = Some(g.id.clone());
			self.level = Level::Session;
			self.session = Some(session.to_owned());
			self.framed = Some(item);
		}
	}

	/// Up one level: session -> project view -> overview -> let go of the pick.
	pub fn back(&mut self) {
		match self.level {
			Level::Session => {
				self.level = Level::Project;
				self.framed = self.session.take().map(Item::Session);
			}
			Level::Project => {
				self.level = Level::Projects;
				self.framed = None;
				self.item_off = 0;
			}
			Level::Projects => *self = Nav::default(),
		}
	}

	/// Top row, `keys` wide. `peek`: show the projects row (the left knob just turned).
	pub fn top(&self, groups: &[Group], keys: usize, peek: bool) -> Vec<Cell> {
		let Some(gi) = self.group_index(groups) else {
			return vec![Cell::Empty; keys];
		};
		if self.level == Level::Projects || peek {
			let start = crate::home::window_start(Some(gi), keys, groups.len());
			return (0..keys)
				.map(|k| match groups.get(start + k) {
					Some(_) => Cell::Group {
						index: start + k,
						framed: start + k == gi,
					},
					None => Cell::Empty,
				})
				.collect();
		}
		let items = &groups[gi].items;
		let at = self.framed_index(groups).unwrap_or(0);
		let start = match self.level {
			Level::Project => page_start(at, keys),
			_ => crate::home::window_start(Some(at), keys, items.len()),
		};
		(0..keys)
			.map(|k| match items.get(start + k) {
				Some(item) => Cell::Item {
					item: item.clone(),
					framed: start + k == at,
				},
				None => Cell::Empty,
			})
			.collect()
	}

	/// Bottom row at the overview: the picked project's items from `item_off`.
	/// None in the project view and session level (the bottom row holds actions then).
	pub fn bottom(&self, groups: &[Group]) -> Option<Vec<Cell>> {
		if self.level != Level::Projects {
			return None;
		}
		let items = &self.group_of(groups)?.items;
		Some(
			(0..ROW)
				.map(|k| match items.get(self.item_off + k) {
					Some(item) => Cell::Item {
						item: item.clone(),
						framed: false,
					},
					None => Cell::Empty,
				})
				.collect(),
		)
	}
}

/// Should a prompt for `session` show now? Yes when you're inside that session, or when the deck
/// has sat idle long enough that it may come to you.
pub fn prompt_visible(nav: &Nav, session: &str, idle: Option<Duration>) -> bool {
	(nav.level == Level::Session && nav.session.as_deref() == Some(session))
		|| idle.is_none_or(|d| d >= JUMP_IDLE)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::sessions::{HookEvent, Store};

	/// Events in order, each 1 s after the last (so later = more recent).
	fn store(events: &[(&str, &str, &str)]) -> Store {
		let mut s = Store::default();
		let start = Instant::now();
		for (i, (name, id, cwd)) in events.iter().enumerate() {
			s.apply(
				&HookEvent {
					hook_event_name: (*name).into(),
					session_id: (*id).into(),
					cwd: (*cwd).into(),
					notification_type: (*name == "Notification")
						.then(|| "permission_prompt".into()),
					..Default::default()
				},
				start + Duration::from_secs(i as u64),
			);
		}
		s
	}

	fn thread(key: &str, project: &str, needs: bool, at_ms: u64) -> ThreadInfo {
		ThreadInfo {
			key: key.into(),
			project: project.into(),
			project_id: format!("chan_{project}"),
			needs,
			working: false,
			at_ms,
		}
	}

	/// [`groups`] an hour after the test events (so later events are more recent).
	fn groups_now(sessions: &[Session], threads: &[ThreadInfo]) -> Vec<Group> {
		groups(
			sessions,
			threads,
			Instant::now() + Duration::from_secs(3600),
			100_000_000,
		)
	}

	fn s(id: &str) -> Item {
		Item::Session(id.into())
	}

	#[test]
	fn project_folders() {
		assert_eq!(project_of(r"E:\Git\aideck"), "aideck");
		assert_eq!(project_of(r"E:\Git\aideck\"), "aideck");
		assert_eq!(project_of(r"E:\Git\aideck\.worktrees\knobs"), "aideck");
		assert_eq!(project_of("/home/g/woke/.claude/worktrees/x/src"), "woke");
		assert_eq!(project_of(r"E:\"), "Claude");
		assert_eq!(project_of(""), "Claude");
		assert_eq!(
			project_root(r"E:\Git\aideck\.worktrees\knobs"),
			r"E:\Git\aideck"
		);
		assert_eq!(project_root("E:/Git/woke"), r"E:\Git\woke");
		assert_eq!(
			project_root("/home/g/woke/.claude/worktrees/x"),
			"/home/g/woke"
		);
		assert_eq!(project_root(r"E:\"), "");
	}

	#[test]
	fn groups_by_repo_most_recent_first() {
		let s = store(&[
			("UserPromptSubmit", "a1", r"E:\Git\aideck"),
			("Stop", "w1", r"E:\Git\woke"),
			("Notification", "r1", r"E:\Git\rooftap"),
			("Notification", "a2", r"E:\Git\aideck\.worktrees\modes"),
		]);
		let g = groups_now(s.sessions(), &[thread("t1", "AI Dock", false, 1)]);
		let names: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
		assert_eq!(names, ["aideck", "rooftap", "woke", "AI Dock"]);
		assert_eq!(g[0].needs, 1);
		assert_eq!(
			g[0].items,
			[Item::Session("a2".into()), Item::Session("a1".into())],
			"latest session first"
		);
		assert_eq!(g[0].open, r"E:\Git\aideck");
		assert!(g[0].at_ms > g[1].at_ms);
		assert!(g[3].cloud);
		assert_eq!(g[3].open, "chan_AI Dock");
		assert_eq!(g[3].at_ms, 1);
		assert_eq!(g[3].items, [Item::Thread("t1".into())]);
	}

	#[test]
	fn items_most_recent_first() {
		let st = store(&[
			("Stop", "old_done", r"E:\Git\a"),
			("SessionStart", "old_idle", r"E:\Git\a"),
			("Notification", "needy", r"E:\Git\a"),
			("SessionStart", "new_idle", r"E:\Git\a"),
			("UserPromptSubmit", "working", r"E:\Git\a"),
			("Stop", "new_done", r"E:\Git\a"),
		]);
		let g = groups_now(st.sessions(), &[]);
		assert_eq!(
			g[0].items,
			[
				s("new_done"),
				s("working"),
				s("new_idle"),
				s("needy"),
				s("old_idle"),
				s("old_done")
			]
		);
		let t = groups_now(
			&[],
			&[
				thread("old", "P", false, 1),
				thread("needs", "P", true, 0),
				thread("new", "P", false, 9),
			],
		);
		assert_eq!(
			t[0].items,
			[
				Item::Thread("new".into()),
				Item::Thread("old".into()),
				Item::Thread("needs".into())
			]
		);
	}

	#[test]
	fn left_knob_opens_project_view() {
		let st = store(&[
			("Stop", "b1", r"E:\Git\b"),
			("Stop", "a1", r"E:\Git\a"),
			("Stop", "a2", r"E:\Git\a"),
		]);
		let g = groups_now(st.sessions(), &[]);
		let mut nav = Nav::default();
		nav.turn_groups(&g, 1);
		assert_eq!(nav.level, Level::Project);
		assert_eq!(
			nav.group.as_deref(),
			Some("local:a"),
			"first click: framed project"
		);
		// Peek: projects across the top, framed.
		assert_eq!(
			nav.top(&g, 3, true)[0],
			Cell::Group {
				index: 0,
				framed: true
			}
		);
		// Settled: the project's items, first framed; actions below.
		assert_eq!(
			nav.top(&g, 3, false)[..2],
			[
				Cell::Item {
					item: s("a2"),
					framed: true
				},
				Cell::Item {
					item: s("a1"),
					framed: false
				}
			]
		);
		assert!(nav.bottom(&g).is_none());
		nav.turn_groups(&g, 1);
		assert_eq!(nav.group.as_deref(), Some("local:b"));
		nav.turn_groups(&g, 1);
		assert_eq!(nav.group.as_deref(), Some("local:a"), "wraps");
		nav.turn_groups(&g, -1);
		assert_eq!(nav.group.as_deref(), Some("local:b"), "and back");
	}

	#[test]
	fn big_knob_frames_pages_and_wraps() {
		let st = store(&[
			("Stop", "a5", r"E:\Git\a"),
			("Stop", "a4", r"E:\Git\a"),
			("Stop", "a3", r"E:\Git\a"),
			("Stop", "a2", r"E:\Git\a"),
			("Stop", "a1", r"E:\Git\a"),
		]);
		let g = groups_now(st.sessions(), &[]);
		let mut nav = Nav::default();
		nav.pick_group(&g, 0);
		assert_eq!(nav.framed_item(&g), Some(s("a1")));
		assert_eq!(nav.turn_items(&g, 1).as_deref(), Some("a2"));
		assert_eq!(nav.turn_items(&g, 2).as_deref(), Some("a4"));
		// a4 is on the second page: the row pages rather than slides.
		assert_eq!(
			nav.top(&g, 3, false),
			[
				Cell::Item {
					item: s("a4"),
					framed: true
				},
				Cell::Item {
					item: s("a5"),
					framed: false
				},
				Cell::Empty
			]
		);
		assert_eq!(nav.turn_items(&g, 2).as_deref(), Some("a1"), "wraps");
		assert_eq!(nav.turn_items(&g, -1).as_deref(), Some("a5"), "wraps back");
		assert_eq!(page_start(4, 3), 3);
		assert_eq!(page_start(2, 3), 0);
		assert_eq!(page_start(2, 0), 0);
	}

	#[test]
	fn back_session_project_overview() {
		let st = store(&[
			("Stop", "w1", r"E:\Git\woke"),
			("UserPromptSubmit", "a1", r"E:\Git\aideck"),
			("Stop", "a2", r"E:\Git\aideck"),
		]);
		let g = groups_now(st.sessions(), &[]);
		let mut nav = Nav::default();
		// Overview: top = projects, bottom = its items.
		assert_eq!(
			nav.top(&g, 3, false)[0],
			Cell::Group {
				index: 0,
				framed: true
			}
		);
		assert_eq!(
			nav.bottom(&g).unwrap()[0],
			Cell::Item {
				item: s("a2"),
				framed: false
			},
			"most recent first"
		);
		nav.pick_group(&g, 0);
		nav.enter(&g, "a1");
		assert_eq!(nav.level, Level::Session);
		assert!(nav.bottom(&g).is_none(), "actions below");
		assert_eq!(
			nav.top(&g, 3, false)[1],
			Cell::Item {
				item: s("a1"),
				framed: true
			}
		);
		assert_eq!(nav.turn_items(&g, -1).as_deref(), Some("a2"));
		assert_eq!(nav.turn_items(&g, -5).as_deref(), Some("a2"), "clamped");
		nav.back();
		assert_eq!(nav.level, Level::Project, "session -> project view");
		assert_eq!(
			nav.framed_item(&g),
			Some(s("a2")),
			"keeps the session framed"
		);
		nav.back();
		assert_eq!(nav.level, Level::Projects, "project view -> overview");
		assert_eq!(nav.group.as_deref(), Some("local:aideck"), "stays framed");
		nav.back();
		assert_eq!(nav, Nav::default(), "back at the top lets go");
	}

	#[test]
	fn contextual_key() {
		assert_eq!(contextual(true, true, true, false), Ctx::Allow);
		assert_eq!(contextual(false, true, true, false), Ctx::Answer);
		assert_eq!(contextual(false, false, true, false), Ctx::Stop);
		assert_eq!(contextual(false, false, false, false), Ctx::Open);
		assert_eq!(
			contextual(false, true, true, true),
			Ctx::Answer,
			"thread decision"
		);
		assert_eq!(
			contextual(false, false, true, true),
			Ctx::Open,
			"threads can not stop"
		);
	}

	#[test]
	fn ping_is_latest_elsewhere() {
		let w = |g: &str, id: &str, secs: u64| Waiting {
			group: g.into(),
			item: s(id),
			age: Duration::from_secs(secs),
		};
		let list = [
			w("local:a", "a1", 5),
			w("local:b", "b1", 60),
			w("local:c", "c1", 20),
		];
		assert_eq!(ping(&list, None).unwrap().item, s("a1"), "latest overall");
		assert_eq!(
			ping(&list, Some("local:a")).unwrap().item,
			s("c1"),
			"not the project on screen"
		);
		assert!(
			ping(&list[..1], Some("local:a")).is_none(),
			"nothing elsewhere: Chat"
		);
		assert!(ping(&[], None).is_none());
	}

	#[test]
	fn peek_times_out() {
		let now = Instant::now();
		assert!(peeking(Some(now + PEEK), now));
		assert!(!peeking(Some(now), now));
		assert!(!peeking(None, now));
	}

	#[test]
	fn gone_things_resolve() {
		let st = store(&[("Stop", "a1", r"E:\Git\a")]);
		let g = groups_now(st.sessions(), &[]);
		let mut nav = Nav {
			level: Level::Session,
			group: Some("local:a".into()),
			item_off: 4,
			session: Some("gone".into()),
			framed: Some(s("gone")),
		};
		nav.resolve(&g);
		assert_eq!(
			nav.level,
			Level::Project,
			"gone session: back to its project"
		);
		assert_eq!(nav.framed, None);
		assert_eq!(nav.item_off, 0);
		let mut nav = Nav {
			level: Level::Project,
			group: Some("local:zzz".into()),
			..Default::default()
		};
		nav.resolve(&g);
		assert_eq!(nav, Nav::default(), "gone project: overview");
		assert!(
			Nav::default()
				.top(&[], 3, false)
				.iter()
				.all(|c| *c == Cell::Empty)
		);
	}

	#[test]
	fn prompts_show_inside_or_when_idle() {
		let inside = Nav {
			level: Level::Session,
			group: Some("local:a".into()),
			item_off: 0,
			session: Some("a1".into()),
			framed: Some(s("a1")),
		};
		let busy = Some(Duration::from_secs(5));
		assert!(prompt_visible(&inside, "a1", busy));
		assert!(!prompt_visible(&inside, "a2", busy));
		assert!(!prompt_visible(&Nav::default(), "a1", busy));
		assert!(prompt_visible(&Nav::default(), "a1", Some(JUMP_IDLE)));
		assert!(prompt_visible(&Nav::default(), "a1", None), "never touched");
	}
}
