//! Claude projects on the deck: the poll loop, the Claude Project keys and the Project Replies
//! summary key. Data comes from [`crate::threads`] (the Claude app's Windows toasts, read-only)
//! and [`crate::projects`] (real per-thread states from the aideck-projects mod).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use openaction::*;

use crate::relay;
use crate::render::{data_url, escape, shorten, text_lines};
use crate::threads::{self, Book, Kind, Thread};
use crate::{NoSettings, SENT, keys_by_device};

pub const THREAD: &str = "com.guybnd.aideck.claude.thread";
pub const THREADS: &str = "com.guybnd.aideck.claude.threads";

/// How often the notification database is read.
const POLL: Duration = Duration::from_secs(3);

static BOOK: LazyLock<Mutex<Book>> = LazyLock::new(Default::default);
/// Thread key instance -> the thread it showed when last drawn (so a press does what you saw).
static SHOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
/// The last read failed (logged once until it works again).
static FAILING: AtomicBool = AtomicBool::new(false);
/// Open decision cards by thread id, from the projects mod's feed.
static DECISIONS: LazyLock<Mutex<HashMap<String, crate::projects::Decision>>> =
	LazyLock::new(Default::default);
/// Modified time of the projects feed last merged (0 = never read since start).
static PROJECTS_MS: AtomicU64 = AtomicU64::new(0);
/// Modified time (epoch ms) of the projects feed last read; 0 = none.
static RELAY_FILE_MS: AtomicU64 = AtomicU64::new(0);

/// Read new toasts. `initial`: nothing counts as news (first run without saved state).
fn poll_once(initial: bool) -> Vec<Thread> {
	let after = BOOK.lock().unwrap().last_arrival;
	let toasts = match threads::read_since(after) {
		Ok(t) => {
			if FAILING.swap(false, Ordering::Relaxed) {
				log::info!("project threads: reading notifications again");
			}
			t
		}
		Err(error) => {
			if !FAILING.swap(true, Ordering::Relaxed) {
				log::warn!("project threads: {error}");
			}
			Vec::new()
		}
	};
	let now = crate::usage::now_ms();
	// The projects mod's feed (the only source of real thread states). Old data stays on the
	// keys, marked "stale", until the mod writes again.
	let mut snapshots: Vec<(relay::Snapshot, bool)> = Vec::new();
	let mut names = HashMap::new();
	if let Some((state, ms)) = crate::projects::read() {
		let last = PROJECTS_MS.swap(ms, Ordering::Relaxed);
		if last != ms {
			let (snaps, n, decisions) = crate::projects::snapshots(&state);
			// First read since start: states changed while off show as unread, without a chime.
			snapshots.extend(snaps.into_iter().map(|s| (s, last == 0)));
			names = n;
			*DECISIONS.lock().unwrap() = decisions;
		}
		RELAY_FILE_MS.store(ms, Ordering::Relaxed);
		if now.saturating_sub(ms) >= crate::projects::FRESH_MS {
			// Too old to answer from: a card may be closed by now.
			DECISIONS.lock().unwrap().clear();
		}
	}
	for outcome in crate::projects::take_results() {
		if outcome.ok {
			log::info!("projects: answer {} sent", outcome.id);
		} else {
			let why = outcome.error.unwrap_or_default();
			log::warn!("projects: answer {} failed: {why}", outcome.id);
			crate::deck::notify_for(
				&format!("Couldn't answer from the deck: {why}"),
				Some(Duration::from_secs(8)),
			);
		}
	}
	let mut book = BOOK.lock().unwrap();
	let before = book.threads.clone();
	// fork: with the mod's feed, toast guesses (project-level, needs-you from reply text) are
	// left out: every key is a real thread with its real state.
	let feed = PROJECTS_MS.load(Ordering::Relaxed) != 0;
	let mut fresh = if feed {
		book.last_arrival = book
			.last_arrival
			.max(toasts.iter().map(|t| t.arrival).max().unwrap_or(0));
		book.threads.retain(|t| t.thread_id.is_some());
		Vec::new()
	} else {
		book.absorb(&toasts, initial)
	};
	for (snap, first) in &snapshots {
		fresh.extend(relay::merge(&mut book, snap, *first));
	}
	if !names.is_empty() {
		for t in book.threads.iter_mut().filter(|t| t.thread_id.is_some()) {
			if let Some(name) = names.get(&t.project_id).filter(|n| !n.is_empty()) {
				t.project.clone_from(name);
			}
		}
	}
	book.prune(now);
	if book.threads != before || !toasts.is_empty() {
		threads::save(&book);
	}
	fresh
}

/// Start the poll loop (call once from main).
pub fn spawn() {
	tokio::spawn(async {
		let (book, had_state) = tokio::task::spawn_blocking(|| {
			let book = threads::load();
			let had = book.last_arrival > 0;
			(book, had)
		})
		.await
		.unwrap_or_default();
		*BOOK.lock().unwrap() = book;
		let mut initial = !had_state;
		let mut tick = tokio::time::interval(POLL);
		loop {
			tick.tick().await;
			let first = initial;
			let fresh = tokio::task::spawn_blocking(move || poll_once(first))
				.await
				.unwrap_or_default();
			initial = false;
			if !fresh.is_empty() {
				announce(&fresh);
			}
			// Ages on the keys move too, so redraw every tick (only changed images are sent).
			redraw().await;
			// fork: the home page's drill-down shows threads too.
			crate::spawn_redraw();
		}
	});
}

/// New replies: each one notifies (key flash / badge / strip, sound) as the notification
/// settings say for its kind and project.
fn announce(fresh: &[Thread]) {
	use crate::notify::{self, Event, Style, Target};
	let settings = notify::get();
	let focused = crate::system::claude_focused();
	let mut sound = false;
	let mut strip: Option<&Thread> = None;
	for thread in fresh {
		let event = match thread.kind {
			Kind::NeedsYou => Event::ProjectNeedsYou,
			Kind::Done => Event::ProjectDone,
			Kind::Update => Event::ProjectOther,
		};
		let decision = notify::decide(&settings, event, &thread.project, focused);
		if decision.show.is_some() || decision.sound {
			log::info!("project threads: {} ({:?})", thread.project, thread.kind);
		}
		sound |= decision.sound;
		match decision.show {
			// One strip at a time: a reply that needs you wins.
			Some(Style::Strip) => {
				if strip.is_none_or(|t| t.kind != Kind::NeedsYou || thread.kind == Kind::NeedsYou) {
					strip = Some(thread);
				}
			}
			Some(style) => notify::raise(Target::Project(thread.key.clone()), style),
			None => {}
		}
	}
	if let Some(thread) = strip {
		crate::deck::notify_for(&threads::toast_line(thread), settings.duration());
	}
	if sound {
		notify::sound();
	}
}

pub async fn redraw() {
	let thread_keys = keys_by_device(THREAD).await;
	let summary_keys = keys_by_device(THREADS).await;
	if thread_keys.is_empty() && summary_keys.is_empty() {
		return;
	}
	let (order, unseen) = {
		let book = BOOK.lock().unwrap();
		(book.ordered(), book.unseen())
	};
	// fork: resolved from the project view: off these keys too.
	let resolved = RESOLVED.lock().unwrap().clone();
	let order: Vec<Thread> = order
		.into_iter()
		.filter(|t| !hidden(resolved.get(&t.key).copied(), t.at_ms))
		.collect();
	// Read (here or in the Claude app): its flash or badge goes.
	for t in order.iter().filter(|t| t.seen) {
		crate::notify::clear(&crate::notify::Target::Project(t.key.clone()));
	}
	let now = crate::usage::now_ms();
	let mut sent = SENT.lock().await;
	for keys in thread_keys {
		for (i, instance) in keys.iter().enumerate() {
			let thread = order.get(i);
			{
				let mut shown = SHOWN.lock().unwrap();
				match thread {
					Some(t) => shown.insert(instance.instance_id.clone(), t.key.clone()),
					None => shown.remove(&instance.instance_id),
				};
			}
			let image = thread_key(thread, now, i == 0);
			let image = match thread {
				Some(t) => crate::notify::decorate_for(
					image,
					&crate::notify::Target::Project(t.key.clone()),
				),
				None => image,
			};
			if sent.get(&instance.instance_id) != Some(&image)
				&& instance.set_image(Some(image.clone()), None).await.is_ok()
			{
				sent.insert(instance.instance_id.clone(), image);
			}
		}
	}
	let image = crate::notify::decorate(
		summary_key(unseen, !order.is_empty()),
		crate::notify::any_project_mark(std::time::Instant::now()),
	);
	for keys in summary_keys {
		for instance in keys {
			if sent.get(&instance.instance_id) != Some(&image)
				&& instance.set_image(Some(image.clone()), None).await.is_ok()
			{
				sent.insert(instance.instance_id.clone(), image.clone());
			}
		}
	}
}

/// Mark seen, clear its deck message, and open it (the thread, or its project) in the Claude app.
async fn open(instance: &Instance, thread: Thread) {
	let changed = {
		let mut book = BOOK.lock().unwrap();
		let changed = book.mark_seen(&thread.key);
		crate::notify::clear(&crate::notify::Target::Project(thread.key.clone()));
		if changed {
			threads::save(&book);
		}
		changed
	};
	if let Some(crate::deck::Shown::Message(text)) = crate::deck::shown(std::time::Instant::now())
		&& text == threads::toast_line(&thread)
	{
		crate::deck::dismiss();
	}
	let _ = tokio::task::spawn_blocking(crate::system::focus_claude).await;
	if let Err(error) = open_url(thread.url()).await {
		log::warn!("open_url failed: {error}");
		let _ = instance.show_alert().await;
	}
	if changed {
		redraw().await;
	}
}

/// fork: threads resolved from the deck: book key -> their latest activity then. Hidden until
/// something newer happens on them.
static RESOLVED: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

/// Still hidden after being resolved at `resolved_at` (nothing newer since)?
pub fn hidden(resolved_at: Option<u64>, at_ms: u64) -> bool {
	resolved_at.is_some_and(|r| at_ms <= r)
}

/// fork: threads for the home page's drill-down, from what the keys show.
pub fn infos() -> Vec<crate::nav::ThreadInfo> {
	let resolved = RESOLVED.lock().unwrap().clone();
	BOOK.lock()
		.unwrap()
		.ordered()
		.iter()
		.filter(|t| !hidden(resolved.get(&t.key).copied(), t.at_ms))
		.map(|t| crate::nav::ThreadInfo {
			key: t.key.clone(),
			project: t.project.clone(),
			project_id: t.project_id.clone(),
			needs: nav_state(t) == crate::sessions::State::Waiting,
			working: nav_state(t) == crate::sessions::State::Working,
			at_ms: t.at_ms,
		})
		.collect()
}

/// fork: project view: (has an open decision card, is working) for a thread.
pub fn context(key: &str) -> (bool, bool) {
	match find(key) {
		Some(t) => (
			t.thread_id.as_deref().and_then(decision_for).is_some(),
			nav_state(&t) == crate::sessions::State::Working,
		),
		None => (false, false),
	}
}

/// fork: Resolve on the project view: ask the projects mod to resolve it in the app, and hide
/// it on the deck. False when the thread is gone.
pub fn resolve(key: &str) -> bool {
	let Some(thread) = find(key) else {
		return false;
	};
	RESOLVED
		.lock()
		.unwrap()
		.insert(thread.key.clone(), thread.at_ms);
	crate::notify::clear(&crate::notify::Target::Project(thread.key.clone()));
	{
		let mut book = BOOK.lock().unwrap();
		if book.mark_seen(&thread.key) {
			threads::save(&book);
		}
	}
	if let Some(thread_id) = &thread.thread_id {
		let action = crate::projects::Action::resolve(
			crate::projects::new_id(),
			&thread.project_id,
			thread_id,
		);
		match crate::projects::send(&action) {
			Ok(()) => log::info!("projects: resolve {} queued ({thread_id})", action.id),
			Err(error) => log::warn!("projects: couldn't queue resolve: {error}"),
		}
	}
	true
}

/// A thread's state in session terms, for the drill-down's state icon.
fn nav_state(t: &Thread) -> crate::sessions::State {
	use crate::sessions::State;
	match t.state.as_deref() {
		Some("blocked" | "failed") => State::Waiting,
		Some("working") => State::Working,
		Some("review_ready" | "done") if !t.seen => State::Done,
		Some(_) => State::Idle,
		None => match (t.seen, t.kind) {
			(false, Kind::NeedsYou) => State::Waiting,
			(false, Kind::Done) => State::Done,
			_ => State::Idle,
		},
	}
}

/// fork: drill-down key for a thread (title word + state icon), with its flash / badge.
pub fn nav_tile(key: &str) -> String {
	match find(key) {
		Some(t) => crate::notify::decorate_for(
			crate::render_home::thread_tile(
				t.title.as_deref().unwrap_or(&t.project),
				nav_state(&t),
			),
			&crate::notify::Target::Project(t.key.clone()),
		),
		None => crate::render_home::empty_tile(true),
	}
}

/// fork: drill-down key for a thread with its project's icon (and the frame when framed).
pub fn nav_tile_marked(key: &str, framed: bool, icon: &crate::icons::Icon) -> String {
	match find(key) {
		Some(t) => crate::notify::decorate_for(
			crate::render_home::thread_tile_marked(
				t.title.as_deref().unwrap_or(&t.project),
				nav_state(&t),
				framed,
				icon,
			),
			&crate::notify::Target::Project(t.key.clone()),
		),
		None => crate::render_home::empty_tile(true),
	}
}

/// fork: a thread's title (or its project's name), for the ping key.
pub fn title(key: &str) -> String {
	find(key)
		.map(|t| t.title.unwrap_or(t.project))
		.unwrap_or_default()
}

/// fork: press a thread in the drill-down: answer its open decision on the keys, else open it.
pub async fn open_key(instance: &Instance, key: &str) {
	match find(key) {
		Some(thread) => press(instance, thread).await,
		None => {
			let _ = instance.show_alert().await;
		}
	}
}

/// Open decision card on a thread, if the projects mod reported one.
pub fn decision_for(thread_id: &str) -> Option<crate::projects::Decision> {
	DECISIONS.lock().unwrap().get(thread_id).cloned()
}

/// Press on a thread: answer its open decision on the deck's keys when the home row is on
/// screen, else open it in the app.
async fn press(instance: &Instance, thread: Thread) {
	let decision = thread.thread_id.as_deref().and_then(decision_for);
	match decision {
		Some(d) if crate::questions::VISIBLE.load(Ordering::Relaxed) => ask(thread, d),
		_ => open(instance, thread).await,
	}
}

/// Put a thread's decision on the deck. The answer goes to the projects mod, which sends it.
fn ask(thread: Thread, decision: crate::projects::Decision) {
	let Some(thread_id) = thread.thread_id.clone() else {
		return;
	};
	let question = crate::questions::Question {
		text: decision.question.clone(),
		header: String::new(),
		options: decision.options.clone(),
	};
	let title = thread
		.title
		.clone()
		.unwrap_or_else(|| thread.project.clone());
	let project = thread.project_id.clone();
	let card = decision.id.clone();
	let key = thread.key.clone();
	let shown = crate::questions::ask_external(
		thread_id,
		title,
		question,
		crate::questions::EXTERNAL_WAIT,
		Box::new(move |index| {
			let Some(index) = index else { return };
			let action =
				crate::projects::Action::choose(crate::projects::new_id(), &project, &card, index);
			match crate::projects::send(&action) {
				Ok(()) => {
					log::info!(
						"projects: answer {} queued ({card} option {index})",
						action.id
					);
					let mut book = BOOK.lock().unwrap();
					if book.mark_seen(&key) {
						threads::save(&book);
					}
					DECISIONS.lock().unwrap().retain(|_, d| d.id != card);
				}
				Err(error) => {
					log::warn!("projects: couldn't queue answer: {error}");
					crate::deck::notify_for(
						"Couldn't answer from the deck: is the projects mod running?",
						Some(Duration::from_secs(8)),
					);
				}
			}
		}),
	);
	if shown {
		crate::notify::clear(&crate::notify::Target::Project(thread.key.clone()));
	}
}

/// Open a project thread by its `cmsg_` id (from a question passed to the app).
pub async fn open_thread_id(instance: &Instance, thread_id: &str) {
	let known = BOOK
		.lock()
		.unwrap()
		.threads
		.iter()
		.find(|t| t.thread_id.as_deref() == Some(thread_id))
		.cloned();
	match known {
		Some(thread) => open(instance, thread).await,
		None => {
			let _ = tokio::task::spawn_blocking(crate::system::focus_claude).await;
			if let Some(url) = crate::desktop::thread_url(thread_id)
				&& let Err(error) = open_url(url).await
			{
				log::warn!("open_url failed: {error}");
			}
		}
	}
}

/// Project names seen in replies (for per-project mutes in Mission Control).
pub fn project_names() -> Vec<String> {
	BOOK.lock()
		.unwrap()
		.threads
		.iter()
		.map(|t| t.project.clone())
		.collect()
}

fn find(key: &str) -> Option<Thread> {
	BOOK.lock()
		.unwrap()
		.threads
		.iter()
		.find(|t| t.key == key)
		.cloned()
}

fn age(now_ms: u64, at_ms: u64) -> String {
	crate::usage::age(now_ms, at_ms)
}

fn colours(thread: &Thread) -> (&'static str, &'static str, &'static str) {
	// (background, text, label)
	if let Some(state) = &thread.state {
		// Relay threads: colour = real state; read/unread only changes order and flashing.
		let decides = state == "blocked"
			&& thread
				.thread_id
				.as_deref()
				.is_some_and(|id| DECISIONS.lock().unwrap().contains_key(id));
		let label = if decides {
			"decide"
		} else {
			relay::label(state)
		};
		return match state.as_str() {
			"blocked" => ("#f59e0b", "#1c1917", label),
			"failed" => ("#dc2626", "#fef2f2", label),
			"review_ready" | "done" if !thread.seen => ("#16a34a", "#f0fdf4", label),
			"working" => ("#1e293b", "#cbd5e1", label),
			_ => ("#27272a", "#d4d4d8", label),
		};
	}
	match (thread.seen, thread.kind) {
		(false, Kind::NeedsYou) => ("#f59e0b", "#1c1917", "needs you"),
		(false, Kind::Done) => ("#16a34a", "#f0fdf4", "done"),
		(false, Kind::Update) => ("#2563eb", "#eff6ff", "new"),
		(true, _) => ("#27272a", "#d4d4d8", ""),
	}
}

/// One thread: project on top, the reply's start in the middle, state + age at the bottom.
pub fn thread_key(thread: Option<&Thread>, now_ms: u64, first: bool) -> String {
	thread_key_at(thread, now_ms, first, RELAY_FILE_MS.load(Ordering::Relaxed))
}

/// [`thread_key`] with the relay file's age given (0 = no relay).
fn thread_key_at(thread: Option<&Thread>, now_ms: u64, first: bool, relay_ms: u64) -> String {
	let Some(t) = thread else {
		let hint = if first { "no threads" } else { "" };
		let svg = format!(
			r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="#111113"/><text x="72" y="80" font-size="20" fill="#52525b" text-anchor="middle" font-family="Segoe UI, sans-serif">{hint}</text></svg>"##
		);
		return data_url(&svg);
	};
	let (background, ink, label) = colours(t);
	if let Some(title) = &t.title {
		return relay_key(t, title, background, ink, label, now_ms, relay_ms);
	}
	let mut lines = text_lines(&t.text, 13);
	if lines.len() > 3 {
		lines.truncate(3);
		let last = lines.last_mut().unwrap();
		*last = shorten(&format!("{last}…"), 13);
	}
	let mut body = String::new();
	for (i, line) in lines.iter().enumerate() {
		body.push_str(&format!(
			r##"<text x="8" y="{}" font-size="19" fill="{ink}" font-family="Segoe UI, sans-serif">{}</text>"##,
			60 + i as i32 * 22,
			escape(line)
		));
	}
	let ago = age(now_ms, t.at_ms);
	let label = if t.unread > 1 && !t.seen {
		format!("{} new", t.unread)
	} else {
		label.to_owned()
	};
	let sub = if label.is_empty() {
		ago
	} else {
		format!("{label} · {ago}")
	};
	let svg = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="{background}"/><text x="8" y="28" font-size="21" font-weight="700" fill="{ink}" font-family="Segoe UI, sans-serif">{}</text>{body}<text x="72" y="134" font-size="17" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text></svg>"##,
		escape(&shorten(&t.project, 11)),
		escape(&sub)
	);
	data_url(&svg)
}

/// A relay thread, readable at the N3's 64 px: two short title words, big, and the state
/// word underneath (no age: Guy dropped timers from tiles). A stale relay says "stale" instead
/// of the state, since the state may be old. Unread = a bar on top.
fn relay_key(
	t: &Thread,
	title: &str,
	background: &str,
	ink: &str,
	label: &str,
	now_ms: u64,
	relay_ms: u64,
) -> String {
	let words = crate::render::short_words(title, 2, 7);
	let mut body = String::new();
	for (i, word) in words.iter().enumerate() {
		body.push_str(&format!(
			r##"<text x="72" y="{}" font-size="32" font-weight="700" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text>"##,
			if words.len() == 1 { 66 } else { 48 + i as i32 * 38 },
			escape(word)
		));
	}
	let sub = if relay::is_stale(now_ms, relay_ms) {
		"stale"
	} else {
		label
	};
	let bar = if t.seen {
		String::new()
	} else {
		format!(r##"<rect x="0" y="0" width="144" height="10" fill="{ink}" opacity="0.85"/>"##)
	};
	let svg = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="{background}"/>{bar}{body}<text x="72" y="130" font-size="26" font-weight="600" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text></svg>"##,
		escape(sub)
	);
	data_url(&svg)
}

/// Summary: how many threads have unread replies (needs you / other).
pub fn summary_key((needs, other): (usize, usize), any: bool) -> String {
	let (background, ink, big, sub) = if needs > 0 {
		(
			"#f59e0b",
			"#1c1917",
			needs.to_string(),
			"need you".to_owned(),
		)
	} else if other > 0 {
		(
			"#2563eb",
			"#eff6ff",
			other.to_string(),
			"new replies".to_owned(),
		)
	} else {
		(
			"#18181b",
			"#a1a1aa",
			"✓".to_owned(),
			if any { "all read" } else { "no threads" }.to_owned(),
		)
	};
	let extra = if needs > 0 && other > 0 {
		format!("+{other} new")
	} else {
		String::new()
	};
	let svg = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="{background}"/><text x="72" y="28" font-size="19" font-weight="700" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">Threads</text><text x="72" y="84" font-size="46" font-weight="700" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text><text x="72" y="108" font-size="16" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text><text x="72" y="132" font-size="18" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text></svg>"##,
		escape(&big),
		escape(&extra),
		escape(&sub)
	);
	data_url(&svg)
}

/// One project thread per key, in reading order: unread needs-you first, then unread, then read.
/// Press = mark read and open its project in the Claude app.
pub(crate) struct ThreadAction;
#[async_trait]
impl Action for ThreadAction {
	const UUID: ActionUuid = THREAD;
	type Settings = NoSettings;

	async fn will_appear(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		redraw().await;
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		SENT.lock().await.remove(&instance.instance_id);
		SHOWN.lock().unwrap().remove(&instance.instance_id);
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let key = SHOWN.lock().unwrap().get(&instance.instance_id).cloned();
		match key.and_then(|k| find(&k)) {
			Some(thread) => press(instance, thread).await,
			None => {
				let _ = tokio::task::spawn_blocking(crate::system::focus_claude).await;
			}
		}
		Ok(())
	}
}

/// Count of threads with unread replies. Press = open the most urgent unread one (or the latest).
pub(crate) struct ThreadsAction;
#[async_trait]
impl Action for ThreadsAction {
	const UUID: ActionUuid = THREADS;
	type Settings = NoSettings;

	async fn will_appear(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		redraw().await;
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		SENT.lock().await.remove(&instance.instance_id);
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let first = BOOK.lock().unwrap().ordered().into_iter().next();
		match first {
			Some(thread) => press(instance, thread).await,
			None => {
				let _ = tokio::task::spawn_blocking(crate::system::focus_claude).await;
			}
		}
		Ok(())
	}

	async fn dial_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		self.key_down(instance, settings).await
	}
}

/// `aideck-claude.exe threads`: print what the deck would show (read-only check).
pub fn cli_dump() -> i32 {
	match threads::read_since(0) {
		Ok(toasts) => {
			let mut book = Book::default();
			book.absorb(&toasts, false);
			let parsed = book.threads.len();
			println!(
				"{} Claude toast rows, {} with a project reply, {} threads",
				toasts.len(),
				toasts
					.iter()
					.filter(|t| threads::parse(t).is_some())
					.count(),
				parsed
			);
			let now = crate::usage::now_ms();
			match crate::projects::read() {
				Some((state, ms)) => {
					let age_s = now.saturating_sub(ms) / 1000;
					let live = now.saturating_sub(ms) < crate::projects::FRESH_MS;
					println!(
						"projects mod: {} projects, {} threads, {age_s}s old ({})",
						state.projects.len(),
						state.threads.len(),
						if live { "live" } else { "stale" }
					);
					{
						let (snaps, names, decisions) = crate::projects::snapshots(&state);
						for snap in &snaps {
							relay::merge(&mut book, snap, true);
						}
						for t in book.threads.iter_mut() {
							if let Some(n) = names.get(&t.project_id).filter(|n| !n.is_empty()) {
								t.project.clone_from(n);
							}
						}
						println!("{} open decision cards", decisions.len());
					}
				}
				None => println!("projects mod: no state file"),
			}
			let now = crate::usage::now_ms();
			for t in book.ordered() {
				println!(
					"{:>4} ago  {:?}  {}  {}  {}",
					age(now, t.at_ms),
					t.kind,
					t.title.as_ref().unwrap_or(&t.project),
					t.url(),
					shorten(&t.text, 60)
				);
			}
			0
		}
		Err(error) => {
			eprintln!("{error}");
			1
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn resolved_threads_hide_until_newer() {
		assert!(!hidden(None, 5));
		assert!(hidden(Some(5), 5));
		assert!(hidden(Some(5), 3));
		assert!(!hidden(Some(5), 6), "new activity brings it back");
	}

	fn thread(kind: Kind, seen: bool) -> Thread {
		Thread {
			key: "k".into(),
			project_id: "chan_1".into(),
			project: "AI Dock <&>".into(),
			text: "Which layout do you want for the threads page, A or B?".into(),
			kind,
			at_ms: 1_000,
			seen,
			unread: 1,
			thread_id: None,
			title: None,
			state: None,
		}
	}

	#[test]
	fn keys_render() {
		let k = thread_key(Some(&thread(Kind::NeedsYou, false)), 61_000, true);
		assert!(k.starts_with("data:image/svg+xml,"));
		assert!(k.contains("needs you"));
		assert!(k.contains("%26amp;"), "project name escaped");
		let seen = thread_key(Some(&thread(Kind::NeedsYou, true)), 61_000, true);
		assert!(!seen.contains("needs you"));
		assert!(thread_key(None, 0, true).contains("no threads"));
		assert!(!thread_key(None, 0, false).contains("no threads"));
		assert!(summary_key((2, 1), true).contains("need you"));
		assert!(summary_key((0, 0), true).contains("all read"));
		assert!(summary_key((0, 3), true).contains("new replies"));
	}

	#[test]
	fn relay_keys_render() {
		let mut t = thread(Kind::NeedsYou, true);
		t.thread_id = Some("cmsg_a".into());
		t.title = Some("Explore a Claude mod for deck integration".into());
		t.state = Some("blocked".into());
		let now = 10 * 60_000;
		let k = thread_key_at(Some(&t), now, true, now - 60_000);
		assert!(k.contains("needs you"), "real state shown even when read");
		assert!(k.contains("Explore"));
		assert!(k.contains("Claude"), "two meaningful words");
		assert!(k.contains("%23f59e0b"), "amber");
		let stale = thread_key_at(Some(&t), now + relay::STALE_MS, true, now - 60_000);
		assert!(stale.contains("stale"));
		assert!(!stale.contains("needs you"));
		t.state = Some("working".into());
		assert!(thread_key_at(Some(&t), now, true, now).contains("working"));
	}
}
