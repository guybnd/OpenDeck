//! Folder drill-down on the AI Dock home page (Guy's design, 2026-12-01).
//!
//! Projects level: top row = projects (repo folders, plus Claude projects from the relay) with a
//! count of what needs you; bottom row = what's inside the picked one. Pressing a session drills
//! in. Session level: top row = that project's sessions (picked one framed), bottom row = its
//! actions. Back = press the left knob or tap the framed key again.
//! Pure logic; wiring in main.rs, drawing in render_home.rs.

use std::time::Duration;

use crate::sessions::{Session, State};

/// Keys per row on the home page.
pub const ROW: usize = 3;

/// Deck untouched this long: a prompt that needs you opens its session's level by itself.
pub const JUMP_IDLE: Duration = Duration::from_secs(30);

/// Something inside a project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Item {
	/// A local Claude Code session (id).
	Session(String),
	/// A cloud project thread (book key).
	Thread(String),
}

/// What nav needs to know about a cloud thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadInfo {
	pub key: String,
	pub project: String,
	pub needs: bool,
	pub working: bool,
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
}

/// Project folder of a working directory: the repo, not the worktree inside it
/// (`E:\Git\aideck\.worktrees\x` and `…/aideck/.claude/worktrees/x` are both "aideck").
pub fn project_of(cwd: &str) -> String {
	let parts: Vec<&str> = cwd.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
	let cut = parts
		.iter()
		.position(|p| p.eq_ignore_ascii_case(".worktrees") || p.eq_ignore_ascii_case(".claude"))
		.unwrap_or(parts.len());
	match parts[..cut].last() {
		Some(name) if !name.ends_with(':') => (*name).to_owned(),
		_ => "Claude".to_owned(),
	}
}

fn needs(s: &Session) -> bool {
	s.state == State::Waiting
}

/// Projects, most urgent first: something needs you, then something working, then by name.
/// Items inside keep the home page's urgency order.
pub fn groups(sessions: &[Session], threads: &[ThreadInfo]) -> Vec<Group> {
	let mut out: Vec<Group> = Vec::new();
	for s in crate::home::order(sessions) {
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
				});
				out.last_mut().unwrap()
			}
		};
		g.items.push(Item::Session(s.id.clone()));
		g.needs += needs(s) as usize;
		g.working |= s.state == State::Working;
	}
	let mut ordered: Vec<&ThreadInfo> = threads.iter().collect();
	ordered.sort_by_key(|t| (!t.needs, !t.working));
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
				});
				out.last_mut().unwrap()
			}
		};
		g.items.push(Item::Thread(t.key.clone()));
		g.needs += t.needs as usize;
		g.working |= t.working;
	}
	out.sort_by(|a, b| {
		(a.needs == 0, !a.working, a.name.to_lowercase()).cmp(&(
			b.needs == 0,
			!b.working,
			b.name.to_lowercase(),
		))
	});
	out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
	#[default]
	Projects,
	/// Inside a project, one session picked.
	Session,
}

/// Where you are. Kept by id so live reordering doesn't move you.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Nav {
	pub level: Level,
	/// Picked project (group id). None = follow the most urgent.
	pub group: Option<String>,
	/// First item shown on the bottom row (projects level).
	pub item_off: usize,
	/// Picked session (session level).
	pub session: Option<String>,
}

/// What a key shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
	Group { index: usize, framed: bool },
	Item { item: Item, framed: bool },
	Empty,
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

	/// Drop what no longer exists: a gone session goes back up, a gone project re-follows urgency.
	pub fn resolve(&mut self, groups: &[Group]) {
		if self
			.group
			.as_ref()
			.is_some_and(|id| !groups.iter().any(|g| &g.id == id))
		{
			self.group = None;
			self.item_off = 0;
		}
		if self.level == Level::Session {
			let inside = self.group_index(groups).is_some_and(|i| {
				self.session
					.as_ref()
					.is_some_and(|s| groups[i].items.contains(&Item::Session(s.clone())))
			});
			if !inside {
				self.level = Level::Projects;
				self.session = None;
			}
		}
		if let Some(i) = self.group_index(groups) {
			let max = groups[i].items.len().saturating_sub(ROW);
			self.item_off = self.item_off.min(max);
		}
	}

	/// Left knob turn: next/previous project (wrapping), back at projects level.
	pub fn turn_groups(&mut self, groups: &[Group], delta: i64) {
		let Some(i) = self.group_index(groups) else {
			return;
		};
		let next = (i as i64 + delta).rem_euclid(groups.len() as i64) as usize;
		self.group = Some(groups[next].id.clone());
		self.level = Level::Projects;
		self.session = None;
		self.item_off = 0;
	}

	/// Big knob turn: scroll the bottom row (projects level) or move between the project's
	/// sessions (session level). Returns the session now picked, if any.
	pub fn turn_items(&mut self, groups: &[Group], delta: i64) -> Option<String> {
		let i = self.group_index(groups)?;
		let items = &groups[i].items;
		match self.level {
			Level::Projects => {
				let max = items.len().saturating_sub(ROW) as i64;
				self.item_off = (self.item_off as i64 + delta).clamp(0, max) as usize;
				None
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
				self.session.clone()
			}
		}
	}

	/// Pick a project (top row, projects level).
	pub fn pick_group(&mut self, groups: &[Group], index: usize) {
		if let Some(g) = groups.get(index) {
			if self.group.as_deref() != Some(g.id.as_str()) {
				self.item_off = 0;
			}
			self.group = Some(g.id.clone());
			self.level = Level::Projects;
			self.session = None;
		}
	}

	/// Drill into a session.
	pub fn enter(&mut self, groups: &[Group], session: &str) {
		if let Some(g) = groups
			.iter()
			.find(|g| g.items.contains(&Item::Session(session.to_owned())))
		{
			self.group = Some(g.id.clone());
			self.level = Level::Session;
			self.session = Some(session.to_owned());
		}
	}

	/// Up one level. At the top, let go of the pick so the most urgent project shows.
	pub fn back(&mut self) {
		match self.level {
			Level::Session => {
				self.level = Level::Projects;
				self.session = None;
			}
			Level::Projects => *self = Nav::default(),
		}
	}

	/// Top row, `keys` wide.
	pub fn top(&self, groups: &[Group], keys: usize) -> Vec<Cell> {
		let Some(gi) = self.group_index(groups) else {
			return vec![Cell::Empty; keys];
		};
		match self.level {
			Level::Projects => {
				let start = crate::home::window_start(Some(gi), keys, groups.len());
				(0..keys)
					.map(|k| match groups.get(start + k) {
						Some(_) => Cell::Group {
							index: start + k,
							framed: start + k == gi,
						},
						None => Cell::Empty,
					})
					.collect()
			}
			Level::Session => {
				let items = &groups[gi].items;
				let at = self
					.session
					.as_ref()
					.and_then(|s| items.iter().position(|it| it == &Item::Session(s.clone())))
					.unwrap_or(0);
				let start = crate::home::window_start(Some(at), keys, items.len());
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
		}
	}

	/// Bottom row at projects level: the picked project's items from `item_off`.
	/// None at session level (the bottom row holds actions then).
	pub fn bottom(&self, groups: &[Group]) -> Option<Vec<Cell>> {
		if self.level == Level::Session {
			return None;
		}
		let gi = self.group_index(groups)?;
		let items = &groups[gi].items;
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
	use std::time::Instant;

	fn store(events: &[(&str, &str, &str)]) -> Store {
		let mut s = Store::default();
		let now = Instant::now();
		for (name, id, cwd) in events {
			s.apply(
				&HookEvent {
					hook_event_name: (*name).into(),
					session_id: (*id).into(),
					cwd: (*cwd).into(),
					notification_type: (*name == "Notification")
						.then(|| "permission_prompt".into()),
					..Default::default()
				},
				now,
			);
		}
		s
	}

	fn thread(key: &str, project: &str, needs: bool) -> ThreadInfo {
		ThreadInfo {
			key: key.into(),
			project: project.into(),
			needs,
			working: false,
		}
	}

	#[test]
	fn project_folders() {
		assert_eq!(project_of(r"E:\Git\aideck"), "aideck");
		assert_eq!(project_of(r"E:\Git\aideck\"), "aideck");
		assert_eq!(project_of(r"E:\Git\aideck\.worktrees\knobs"), "aideck");
		assert_eq!(project_of("/home/g/woke/.claude/worktrees/x/src"), "woke");
		assert_eq!(project_of(r"E:\"), "Claude");
		assert_eq!(project_of(""), "Claude");
	}

	#[test]
	fn groups_by_repo_needy_first() {
		let s = store(&[
			("UserPromptSubmit", "a1", r"E:\Git\aideck"),
			("Stop", "w1", r"E:\Git\woke"),
			("Notification", "r1", r"E:\Git\rooftap"),
			("Notification", "a2", r"E:\Git\aideck\.worktrees\modes"),
		]);
		let g = groups(s.sessions(), &[thread("t1", "AI Dock", false)]);
		let names: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
		assert_eq!(names, ["aideck", "rooftap", "AI Dock", "woke"]);
		assert_eq!(g[0].needs, 1);
		assert_eq!(
			g[0].items,
			[Item::Session("a2".into()), Item::Session("a1".into())],
			"needy session first"
		);
		assert!(g[2].cloud);
		assert_eq!(g[2].items, [Item::Thread("t1".into())]);
	}

	#[test]
	fn drill_down_and_back() {
		let s = store(&[
			("UserPromptSubmit", "a1", r"E:\Git\aideck"),
			("Stop", "a2", r"E:\Git\aideck"),
			("Stop", "w1", r"E:\Git\woke"),
		]);
		let g = groups(s.sessions(), &[]);
		let mut nav = Nav::default();
		// Projects level: top = projects (first framed), bottom = its sessions.
		assert_eq!(
			nav.top(&g, 3)[0],
			Cell::Group {
				index: 0,
				framed: true
			}
		);
		assert_eq!(
			nav.bottom(&g).unwrap()[0],
			Cell::Item {
				item: Item::Session("a2".into()),
				framed: false
			},
			"done before working"
		);
		nav.enter(&g, "a1");
		assert_eq!(nav.level, Level::Session);
		assert!(nav.bottom(&g).is_none(), "actions below");
		let top = nav.top(&g, 3);
		assert_eq!(
			top[1],
			Cell::Item {
				item: Item::Session("a1".into()),
				framed: true
			}
		);
		assert_eq!(nav.turn_items(&g, -1).as_deref(), Some("a2"));
		assert_eq!(nav.turn_items(&g, -5).as_deref(), Some("a2"), "clamped");
		nav.back();
		assert_eq!(nav.level, Level::Projects);
		assert_eq!(
			nav.group.as_deref(),
			Some("local:aideck"),
			"stays in the project"
		);
		nav.back();
		assert_eq!(nav, Nav::default(), "back at the top lets go");
	}

	#[test]
	fn knobs_scroll_and_wrap() {
		let s = store(&[
			("Stop", "a1", r"E:\Git\a"),
			("Stop", "a2", r"E:\Git\a"),
			("Stop", "a3", r"E:\Git\a"),
			("Stop", "a4", r"E:\Git\a"),
			("Stop", "b1", r"E:\Git\b"),
		]);
		let g = groups(s.sessions(), &[]);
		let mut nav = Nav::default();
		nav.turn_items(&g, 5);
		assert_eq!(nav.item_off, 1, "bottom row scrolls to the end, no further");
		nav.turn_groups(&g, 1);
		assert_eq!(nav.group.as_deref(), Some("local:b"));
		assert_eq!(nav.item_off, 0);
		nav.turn_groups(&g, 1);
		assert_eq!(nav.group.as_deref(), Some("local:a"), "wraps");
	}

	#[test]
	fn gone_things_resolve() {
		let s = store(&[("Stop", "a1", r"E:\Git\a")]);
		let g = groups(s.sessions(), &[]);
		let mut nav = Nav {
			level: Level::Session,
			group: Some("local:a".into()),
			item_off: 4,
			session: Some("gone".into()),
		};
		nav.resolve(&g);
		assert_eq!(nav.level, Level::Projects);
		assert_eq!(nav.item_off, 0);
		let mut nav = Nav {
			group: Some("local:zzz".into()),
			..Default::default()
		};
		nav.resolve(&g);
		assert_eq!(nav.group, None);
		assert!(Nav::default().top(&[], 3).iter().all(|c| *c == Cell::Empty));
	}

	#[test]
	fn prompts_show_inside_or_when_idle() {
		let inside = Nav {
			level: Level::Session,
			group: Some("local:a".into()),
			item_off: 0,
			session: Some("a1".into()),
		};
		let busy = Some(Duration::from_secs(5));
		assert!(prompt_visible(&inside, "a1", busy));
		assert!(!prompt_visible(&inside, "a2", busy));
		assert!(!prompt_visible(&Nav::default(), "a1", busy));
		assert!(prompt_visible(&Nav::default(), "a1", Some(JUMP_IDLE)));
		assert!(prompt_visible(&Nav::default(), "a1", None), "never touched");
	}
}
