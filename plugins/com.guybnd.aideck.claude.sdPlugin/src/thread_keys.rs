//! Claude projects on the deck: the poll loop, the Claude Project keys and the Project Replies
//! summary key. Data comes from [`crate::threads`] (the Claude app's Windows toasts, read-only).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use openaction::*;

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
			return Vec::new();
		}
	};
	let now = crate::usage::now_ms();
	let mut book = BOOK.lock().unwrap();
	let before = book.threads.clone();
	let fresh = book.absorb(&toasts, initial);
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

/// Mark seen, clear its deck message, and open its project in the Claude app.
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
	if let Err(error) = open_url(threads::project_url(&thread.project_id)).await {
		log::warn!("open_url failed: {error}");
		let _ = instance.show_alert().await;
	}
	if changed {
		redraw().await;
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
	match (thread.seen, thread.kind) {
		(false, Kind::NeedsYou) => ("#f59e0b", "#1c1917", "needs you"),
		(false, Kind::Done) => ("#16a34a", "#f0fdf4", "done"),
		(false, Kind::Update) => ("#2563eb", "#eff6ff", "new"),
		(true, _) => ("#27272a", "#d4d4d8", ""),
	}
}

/// One thread: project on top, the reply's start in the middle, state + age at the bottom.
pub fn thread_key(thread: Option<&Thread>, now_ms: u64, first: bool) -> String {
	let Some(t) = thread else {
		let hint = if first { "no threads" } else { "" };
		let svg = format!(
			r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="#111113"/><text x="72" y="80" font-size="20" fill="#52525b" text-anchor="middle" font-family="Segoe UI, sans-serif">{hint}</text></svg>"##
		);
		return data_url(&svg);
	};
	let (background, ink, label) = colours(t);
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
			Some(thread) => open(instance, thread).await,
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
			Some(thread) => open(instance, thread).await,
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
			for t in book.ordered() {
				println!(
					"{:>4} ago  {:?}  {}  {}  {}",
					age(now, t.at_ms),
					t.kind,
					t.project,
					threads::project_url(&t.project_id),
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
}
