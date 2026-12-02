//! AI Dock: Claude Code on the deck. Session status keys fed by Claude Code hooks, a knob to
//! scroll sessions, speaker/mic knobs, and a key to bring the Claude desktop app forward.

mod away;
mod deck;
mod desktop;
mod feed;
mod followup;
mod home;
mod hooks;
mod icons; // fork: project icons (stable glyph + colour per project)
mod logusage;
mod mcp;
mod menu;
mod nav; // fork: folder drill-down on the home page
mod notify; // fork: notification settings
mod notify_key;
mod pages; // fork: deck pages (PC stats, Media, Windows) + right-knob switcher
mod permissions;
mod projects; // fork: live project threads from the aideck-projects mod
mod prompt_text;
mod questions;
mod relay; // fork: real thread states from the deck relay file
mod render;
mod render_home;
mod resolved; // fork: sessions resolved from the project view
mod restore;
mod server;
mod sessions;
#[cfg_attr(not(windows), allow(dead_code))]
mod sound;
mod system;
mod talk;
mod thread_keys;
mod threads;
mod turns;
mod usage;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use openaction::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use sessions::Store;
use system::Endpoint;

const SESSION: &str = "com.guybnd.aideck.claude.session";
const SCROLL: &str = "com.guybnd.aideck.claude.scroll";
const FOCUS: &str = "com.guybnd.aideck.claude.focus";
const VOLUME: &str = "com.guybnd.aideck.claude.volume";
const MIC: &str = "com.guybnd.aideck.claude.mic";
const ALLOW: &str = "com.guybnd.aideck.claude.allow";
const DENY: &str = "com.guybnd.aideck.claude.deny";
const ALWAYS: &str = "com.guybnd.aideck.claude.always";
const NEEDS: &str = "com.guybnd.aideck.claude.needs";
const STOP: &str = "com.guybnd.aideck.claude.stop";
const NEW: &str = "com.guybnd.aideck.claude.new";
const MODE: &str = "com.guybnd.aideck.claude.mode";
const MODEL: &str = "com.guybnd.aideck.claude.model";
const EFFORT: &str = "com.guybnd.aideck.claude.effort";
const TITLE_LINE: &str = "com.guybnd.aideck.claude.titleline";
const SEND_TEXT: &str = "com.guybnd.aideck.claude.sendtext";
const LAUNCH: &str = "com.guybnd.aideck.claude.launch";
const USAGE: &str = "com.guybnd.aideck.claude.usage";
const ANSWER_1: &str = "com.guybnd.aideck.claude.answer1";
const ANSWER_2: &str = "com.guybnd.aideck.claude.answer2";
const ANSWER_3: &str = "com.guybnd.aideck.claude.answer3";
const MENU_ITEM: &str = "com.guybnd.aideck.claude.menuitem";
const MENU_BACK: &str = "com.guybnd.aideck.claude.menuback";
const MENU_PREV: &str = "com.guybnd.aideck.claude.menuprev";
const MENU_NEXT: &str = "com.guybnd.aideck.claude.menunext";
const MENU_KNOB: &str = "com.guybnd.aideck.claude.menuknob";
// Deck UX v2 (home page "AI Dock", layout Context).
const HOME_SLOT: &str = "com.guybnd.aideck.claude.homeslot";
const HOME_ACT_1: &str = "com.guybnd.aideck.claude.homeaction1";
const HOME_ACT_2: &str = "com.guybnd.aideck.claude.homeaction2";
const HOME_ACT_3: &str = "com.guybnd.aideck.claude.homeaction3";
const HOME_BUTTON: &str = "com.guybnd.aideck.claude.home";
const NEXT_BUTTON: &str = "com.guybnd.aideck.claude.next";
const STOP_SELECTED: &str = "com.guybnd.aideck.claude.stopselected";
const STEER: &str = "com.guybnd.aideck.claude.steer";
const LAUNCH_ITEM: &str = "com.guybnd.aideck.claude.launchitem";

/// Menu page: profile to return to, per device.
static RETURN_TO: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
static MENU_PAGE: AtomicUsize = AtomicUsize::new(0);

/// F5: how long a new session view gets to load before we press Enter on its prompt.
const NEW_SESSION_DELAY: Duration = Duration::from_millis(1500);

/// F6: how long the desktop app gets to switch session and focus its composer before we type.
const COMPOSER_DELAY: Duration = Duration::from_millis(400);

/// Volume change per knob tick.
const VOLUME_STEP: f32 = 0.02;

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);
/// How many sessions the session keys are scrolled by (big knob).
static OFFSET: AtomicUsize = AtomicUsize::new(0);
static HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
/// F4: session picked with the big knob (its id).
static SELECTED: Mutex<Option<String>> = Mutex::new(None);
/// When it was picked (the home page lets go of old picks, see `home::STICKY`).
static SELECTED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// Home page: what each slot / action key showed when last drawn, so a press does what you saw.
/// fork: top row cells (None = takeover strip); bottom row cells while it shows a project's items.
static HOME_SLOTS: LazyLock<Mutex<HashMap<String, Option<nav::Cell>>>> =
	LazyLock::new(Default::default);
static NAV_BOTTOM: Mutex<Option<Vec<nav::Cell>>> = Mutex::new(None);
/// fork: where you are in the folder drill-down.
static NAV: LazyLock<Mutex<nav::Nav>> = LazyLock::new(Default::default);
static HOME_ACTS: Mutex<Option<[home::Act; 3]>> = Mutex::new(None);
/// fork: project view: the bottom row's acts and the item they act on, as last drawn.
static PROJECT_ROW: Mutex<Option<ProjectRow>> = Mutex::new(None);
/// fork: left knob turned: the projects row shows on top until then.
static PEEK_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// Home keys are on screen (enables takeovers, breathing).
static HOME_VISIBLE: AtomicBool = AtomicBool::new(false);
/// Breathing phase for "needs you" (true = dim).
static BREATH: AtomicBool = AtomicBool::new(false);
/// Knob feedback over the action row, until the instant.
static HUD: Mutex<Option<(home::Hud, Instant)>> = Mutex::new(None);
/// Launchpad: recent project folders, newest first.
static PROJECTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Hook session id -> the link that opens it (its `local_<id>`, or its project thread), once found.
static LOCAL_IDS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
/// Sessions we already looked up in the desktop app's files.
static TITLES_TRIED: LazyLock<Mutex<std::collections::HashSet<String>>> =
	LazyLock::new(Default::default);
static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
/// Last image sent per instance, so we only send changes.
static SENT: LazyLock<tokio::sync::Mutex<HashMap<String, String>>> =
	LazyLock::new(Default::default);
/// Live usage: Claude Code's session logs, read incrementally.
static LOG_SCANNER: LazyLock<Mutex<logusage::Scanner>> = LazyLock::new(Default::default);
/// Usage key view: 0 = 5-hour block, 1 = today, 2 = last 7 days. Pressing cycles.
static USAGE_VIEW: AtomicUsize = AtomicUsize::new(0);
/// Quick wins (welcome back): last press or turn on the deck, and presence from idle time.
static LAST_DECK_INPUT: Mutex<Option<Instant>> = Mutex::new(None);
static PRESENCE: Mutex<away::Presence> = Mutex::new(away::Presence::new());

/// You used the deck: counts as being here.
fn touched() {
	*LAST_DECK_INPUT.lock().unwrap() = Some(Instant::now());
}

fn refresh_hooks_installed() {
	let installed = hooks::settings_path().is_some_and(|p| hooks::installed_at(&p));
	HOOKS_INSTALLED.store(installed, Ordering::Relaxed);
}

/// Session keys grouped per device, in reading order (row, then column).
async fn session_keys() -> Vec<Vec<Arc<Instance>>> {
	let mut by_device: HashMap<String, Vec<Arc<Instance>>> = HashMap::new();
	for instance in visible_instances(SESSION).await {
		if instance.is_in_multi_action || instance.coordinates.is_none() {
			continue;
		}
		by_device
			.entry(instance.device_id.clone())
			.or_default()
			.push(instance);
	}
	let mut groups: Vec<_> = by_device.into_values().collect();
	for keys in &mut groups {
		keys.sort_by_key(|i| i.coordinates.map(|c| (c.row, c.column)));
	}
	groups
}

/// Which session index a key shows, given its device's keys.
fn slot_of(keys: &[Arc<Instance>], instance_id: &str) -> Option<usize> {
	keys.iter()
		.position(|i| i.instance_id == instance_id)
		.map(|i| i + OFFSET.load(Ordering::Relaxed))
}

fn clamp_offset(sessions: usize, keys: usize) {
	let max = sessions.saturating_sub(keys.max(1));
	OFFSET.fetch_min(max, Ordering::Relaxed);
}

async fn redraw() {
	let groups = session_keys().await;
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	// fork: a session you answered or looked at loses its notification mark.
	for s in &sessions {
		if matches!(s.state, sessions::State::Idle | sessions::State::Working) {
			notify::clear(&notify::Target::Session(s.id.clone()));
		}
	}
	clamp_offset(
		sessions.len(),
		groups.iter().map(Vec::len).max().unwrap_or(0),
	);
	let offset = OFFSET.load(Ordering::Relaxed);
	let hooks = HOOKS_INSTALLED.load(Ordering::Relaxed);
	let selected = {
		let mut sel = SELECTED.lock().unwrap();
		if sel
			.as_ref()
			.is_some_and(|id| !sessions.iter().any(|s| &s.id == id))
		{
			*sel = None;
		}
		sel.clone()
	};
	let mut sent = SENT.lock().await;
	for keys in groups {
		for (i, instance) in keys.iter().enumerate() {
			let image = match sessions.get(offset + i) {
				Some(session) => notify::decorate_for(
					render::session_key(
						session,
						permissions::pending_for(&session.id).as_deref(),
						selected.as_deref() == Some(session.id.as_str()),
					),
					&notify::Target::Session(session.id.clone()),
				),
				None => render::empty_key(hooks || i > 0),
			};
			if sent.get(&instance.instance_id) != Some(&image) {
				if let Err(error) = instance.set_image(Some(image.clone()), None).await {
					log::warn!("set_image failed: {error}");
					continue;
				}
				sent.insert(instance.instance_id.clone(), image);
			}
		}
	}

	// Allow / Deny / Always keys show the oldest waiting prompt.
	let pending = permissions::oldest().map(|(_, session, _, summary, _)| {
		let name = sessions
			.iter()
			.find(|s| s.id == session)
			.map(|s| s.name())
			.unwrap_or_else(|| "Claude".to_owned());
		(name, summary)
	});
	let mut any = false;
	for (uuid, kind) in [
		(ALLOW, render::DecisionKind::Allow),
		(DENY, render::DecisionKind::Deny),
		(ALWAYS, render::DecisionKind::Always),
	] {
		for instance in visible_instances(uuid).await {
			any = true;
			let image = render::decision_key(
				kind,
				pending.as_ref().map(|(n, w)| (n.as_str(), w.as_str())),
			);
			if sent.get(&instance.instance_id) != Some(&image)
				&& instance.set_image(Some(image.clone()), None).await.is_ok()
			{
				sent.insert(instance.instance_id.clone(), image);
			}
		}
	}
	let home_visible = !visible_instances(HOME_ACT_1).await.is_empty()
		|| !visible_instances(HOME_ACT_2).await.is_empty()
		|| !visible_instances(HOME_ACT_3).await.is_empty();
	HOME_VISIBLE.store(home_visible, Ordering::Relaxed);
	permissions::KEYS_VISIBLE.store(any || home_visible, Ordering::Relaxed);
	questions::VISIBLE.store(home_visible, Ordering::Relaxed);

	let waiting = sessions
		.iter()
		.filter(|s| s.state == sessions::State::Waiting)
		.count();
	let done = sessions
		.iter()
		.filter(|s| s.state == sessions::State::Done)
		.count();
	let image = render::needs_key(waiting, done);
	for instance in visible_instances(NEEDS).await {
		if sent.get(&instance.instance_id) != Some(&image)
			&& instance.set_image(Some(image.clone()), None).await.is_ok()
		{
			sent.insert(instance.instance_id.clone(), image.clone());
		}
	}
	// F10: Answer keys show the options of Claude's question.
	let question = match deck::shown(Instant::now()) {
		Some(deck::Shown::Question { options, .. }) => Some(options),
		_ => None,
	};
	let mut any = false;
	for (index, uuid) in [ANSWER_1, ANSWER_2, ANSWER_3].into_iter().enumerate() {
		let option = question.as_ref().map(|o| o.get(index).map(String::as_str));
		let image = render::answer_key(index, option);
		for instance in visible_instances(uuid).await {
			any = true;
			if sent.get(&instance.instance_id) != Some(&image)
				&& instance.set_image(Some(image.clone()), None).await.is_ok()
			{
				sent.insert(instance.instance_id.clone(), image.clone());
			}
		}
	}
	deck::ANSWER_KEYS_VISIBLE.store(any || home_visible, Ordering::Relaxed);
	redraw_title_line(&sessions, &mut sent).await;
	redraw_menu(&sessions, &mut sent).await;
	redraw_home(&sessions, &mut sent).await;
	redraw_launchpad(&mut sent).await;
}

/// Menu item keys per device, in reading order.
async fn menu_keys() -> Vec<Vec<Arc<Instance>>> {
	let mut by_device: HashMap<String, Vec<Arc<Instance>>> = HashMap::new();
	for instance in visible_instances(MENU_ITEM).await {
		by_device
			.entry(instance.device_id.clone())
			.or_default()
			.push(instance);
	}
	by_device
		.into_values()
		.map(|mut keys| {
			keys.sort_by_key(|i| i.coordinates.map(|c| (c.row, c.column)));
			keys
		})
		.collect()
}

/// The current menu page, clamped to what exists.
fn menu_page(items: usize, per_page: usize) -> (usize, usize) {
	let pages = menu::pages(items, per_page);
	let page = MENU_PAGE.load(Ordering::Relaxed).min(pages - 1);
	MENU_PAGE.store(page, Ordering::Relaxed);
	(page, pages)
}

async fn redraw_menu(sessions: &[sessions::Session], sent: &mut HashMap<String, String>) {
	let order = sessions::menu_order(sessions);
	for keys in menu_keys().await {
		let (page, pages) = menu_page(order.len(), keys.len());
		let label = menu::page_label(page, pages);
		for (i, instance) in keys.iter().enumerate() {
			let session = order.get(page * keys.len() + i).copied();
			let pending = session.and_then(|s| permissions::pending_for(&s.id));
			let image = render::menu_key(
				session,
				pending.as_deref(),
				if i == 0 { label.as_deref() } else { None },
			);
			if sent.get(&instance.instance_id) != Some(&image)
				&& instance.set_image(Some(image.clone()), None).await.is_ok()
			{
				sent.insert(instance.instance_id.clone(), image);
			}
		}
	}
}

async fn switch_profile(device: &str, profile: &str) {
	let event = json!({ "event": "switchProfile", "device": device, "profile": profile });
	if let Err(error) = send_arbitrary_json(event).await {
		log::warn!("switch profile failed: {error}");
	}
}

/// Who Needs Me: show the menu page (remembering where to come back to).
async fn open_menu(instance: &Instance) {
	open_overlay(instance, menu::PROFILE).await;
}

/// Switch to a page we come back from (menu, launchpad), remembering where we were.
async fn open_overlay(instance: &Instance, profile: &str) {
	let here = menu::profile_of(&instance.instance_id, &instance.device_id)
		.unwrap_or_else(|| "Default".to_owned());
	if here == profile {
		return;
	}
	// From one overlay to another: still come back to where we started.
	if here != menu::PROFILE && here != home::LAUNCHPAD {
		RETURN_TO
			.lock()
			.unwrap()
			.insert(instance.device_id.clone(), here);
	}
	MENU_PAGE.store(0, Ordering::Relaxed);
	switch_profile(&instance.device_id, profile).await;
}

async fn close_menu(device: &str) {
	let back = RETURN_TO
		.lock()
		.unwrap()
		.remove(device)
		.unwrap_or_else(|| "Default".to_owned());
	switch_profile(device, &back).await;
}

async fn turn_menu_page(delta: i64) {
	let next = (MENU_PAGE.load(Ordering::Relaxed) as i64 + delta).max(0) as usize;
	MENU_PAGE.store(next, Ordering::Relaxed);
	redraw().await;
}

/// F4: the big knob's session (or the first), for the title line and a knob press.
fn selected_session(sessions: &[sessions::Session]) -> Option<sessions::Session> {
	let sel = SELECTED.lock().unwrap().clone();
	sel.and_then(|id| sessions.iter().find(|s| s.id == id).cloned())
		.or_else(|| sessions.first().cloned())
}

async fn redraw_title_line(sessions: &[sessions::Session], sent: &mut HashMap<String, String>) {
	let mut by_device: HashMap<String, Vec<Arc<Instance>>> = HashMap::new();
	for instance in visible_instances(TITLE_LINE).await {
		by_device
			.entry(instance.device_id.clone())
			.or_default()
			.push(instance);
	}
	let session = selected_session(sessions);
	// F10: Claude's question or message takes over the line while it's up.
	let (text, colour) = match deck::shown(Instant::now()) {
		Some(deck::Shown::Question { text, .. }) => (format!("❓ {text}"), "#b45309"),
		Some(deck::Shown::Message(text)) => (text, "#5b21b6"),
		None => match &session {
			Some(s) => (
				format!("{} · {}", s.name(), render::label(s.state)),
				render::colour(s.state),
			),
			None => ("No Claude sessions".to_owned(), "#111113"),
		},
	};
	for (_, mut keys) in by_device {
		keys.sort_by_key(|i| i.coordinates.map(|c| (c.row, c.column)));
		for (instance, image) in keys
			.iter()
			.zip(render::title_line(&text, keys.len(), colour))
		{
			if sent.get(&instance.instance_id) != Some(&image)
				&& instance.set_image(Some(image.clone()), None).await.is_ok()
			{
				sent.insert(instance.instance_id.clone(), image);
			}
		}
	}
}

/// Look up desktop titles for sessions we haven't tried yet (or `retry` all untitled ones).
fn refresh_titles(retry: bool) {
	let todo: Vec<String> = {
		let store = STORE.lock().unwrap();
		let mut tried = TITLES_TRIED.lock().unwrap();
		let ids: Vec<String> = store
			.sessions()
			.iter()
			.filter(|s| s.title.is_none() && (retry || !tried.contains(&s.id)))
			.map(|s| s.id.clone())
			.collect();
		tried.extend(ids.iter().cloned());
		ids
	};
	if todo.is_empty() {
		return;
	}
	std::thread::spawn(move || {
		let mut changed = false;
		for id in todo {
			if let Some(found) = desktop::desktop_session(&id) {
				let mut store = STORE.lock().unwrap();
				changed |= store.set_thread(&id, found.thread_id());
				changed |= store.set_title(&id, found.title);
			}
		}
		changed |= sync_thread_titles();
		if changed {
			spawn_redraw();
		}
	});
}

/// fork: a session run for a project thread (Remote Control) is named after the thread's
/// current title. The app's own title for it is the placeholder or a copy taken once, and
/// the first prompt is the brief, so its key used to show the wrong words. Returns true if
/// any title changed.
pub(crate) fn sync_thread_titles() -> bool {
	let pairs = STORE.lock().unwrap().threads();
	let titles: Vec<(String, String)> = pairs
		.into_iter()
		.filter_map(|(id, thread)| Some((id, thread_keys::title_for_thread(&thread)?)))
		.collect();
	let mut store = STORE.lock().unwrap();
	titles.into_iter().fold(false, |changed, (id, title)| {
		store.set_title(&id, Some(title)) || changed
	})
}

/// A redraw is already queued (see [`spawn_redraw`]).
static REDRAW_QUEUED: AtomicBool = AtomicBool::new(false);
/// Background redraws (hook events, ticks) are coalesced: every `set_image` takes OpenDeck's
/// profile lock and re-renders a key, so a burst of tool calls must not queue a burst of
/// redraws in front of your key presses.
const REDRAW_COALESCE: Duration = Duration::from_millis(150);

fn spawn_redraw() {
	if REDRAW_QUEUED.swap(true, Ordering::AcqRel) {
		return;
	}
	if let Some(rt) = RUNTIME.get() {
		rt.spawn(async {
			tokio::time::sleep(REDRAW_COALESCE).await;
			REDRAW_QUEUED.store(false, Ordering::Release);
			redraw().await;
		});
	} else {
		REDRAW_QUEUED.store(false, Ordering::Release);
	}
}

async fn focus_claude(instance: &Instance) {
	match tokio::task::spawn_blocking(system::focus_claude).await {
		Ok(Ok(())) => {}
		Ok(Err(error)) => {
			log::warn!("{error}");
			let _ = instance.show_alert().await;
		}
		Err(error) => log::error!("focus task failed: {error}"),
	}
}

/// fork: open whoever asked a question: a project thread (`cmsg_…`) or a local session.
async fn open_asker(instance: &Instance, id: String) {
	if id.starts_with("cmsg_") {
		thread_keys::open_thread_id(instance, &id).await;
	} else {
		open_session(instance, id).await;
	}
}

/// Open this exact session in the Claude desktop app if it knows it, else just bring the app forward.
async fn open_session(instance: &Instance, cli_id: String) {
	if !open_session_id(cli_id).await {
		focus_claude(instance).await;
	}
}

/// Open a session by hook id. Returns false if the app doesn't know it (nothing done).
async fn open_session_id(cli_id: String) -> bool {
	// The app's files are searched once per session; after that the id is remembered.
	let cached = LOCAL_IDS.lock().unwrap().get(&cli_id).cloned();
	let local_id = match cached {
		Some(id) => id,
		None => {
			let key = cli_id.clone();
			let found = tokio::task::spawn_blocking(move || desktop::desktop_session(&key))
				.await
				.ok()
				.flatten();
			let Some(found) = found else {
				return false;
			};
			LOCAL_IDS.lock().unwrap().insert(cli_id, found.url());
			found.url()
		}
	};
	// Raise the window first so the press feels instant: the claude:// link goes through
	// OpenDeck and a second Claude process handing it over, which takes a moment, and only
	// switches the app's view once it arrives.
	let started = std::time::Instant::now();
	let _ = tokio::task::spawn_blocking(system::focus_claude).await;
	let focused = started.elapsed();
	if let Err(error) = open_url(local_id).await {
		log::warn!("open_url failed: {error}");
	}
	log::info!(
		"open session: window up in {} ms, link sent at {} ms",
		focused.as_millis(),
		started.elapsed().as_millis()
	);
	true
}

/// Talk: type the transcript into its session (send = press Enter).
async fn deliver_talk(serial: Option<u64>, send: bool) {
	let Some((text, session)) = talk::take_pending(serial) else {
		return;
	};
	// Quick wins: a busy session gets it when it stops, not in the middle of its turn.
	if send
		&& let Some(id) = &session
		&& followup::should_queue(STORE.lock().unwrap().state_of(id))
	{
		followup::queue(id, &text);
		log::info!("talk: queued for a busy session");
		redraw().await;
		return;
	}
	redraw().await;
	let opened = match session {
		Some(id) => open_session_id(id).await,
		None => false,
	};
	if !opened {
		let _ = tokio::task::spawn_blocking(system::focus_claude).await;
	}
	tokio::time::sleep(COMPOSER_DELAY).await;
	match tokio::task::spawn_blocking(move || system::type_text(&text, send)).await {
		Ok(Ok(())) => log::info!("talk: sent to the selected session"),
		Ok(Err(error)) => log::warn!("talk: {error:#}"),
		Err(error) => log::error!("talk task failed: {error}"),
	}
}

/// Quick wins: send a session's queued follow-up now that it stopped. Waits (up to
/// [`followup::MAX_HOLD`]) until you aren't typing, since it takes focus to the Claude app.
async fn deliver_followup(id: String) {
	let started = Instant::now();
	while started.elapsed() < followup::MAX_HOLD
		&& system::idle_time().is_some_and(|idle| idle < followup::QUIET)
	{
		tokio::time::sleep(Duration::from_millis(250)).await;
	}
	// Still finished and still queued (a knob turn may have dropped it meanwhile)?
	if !followup::ready(STORE.lock().unwrap().state_of(&id)) {
		return;
	}
	let Some(text) = followup::take(&id) else {
		return;
	};
	redraw().await;
	if !open_session_id(id).await {
		let _ = tokio::task::spawn_blocking(system::focus_claude).await;
	}
	tokio::time::sleep(COMPOSER_DELAY).await;
	match tokio::task::spawn_blocking(move || system::type_text(&text, true)).await {
		Ok(Ok(())) => log::info!("follow-up: sent"),
		Ok(Err(error)) => log::warn!("follow-up: {error:#}"),
		Err(error) => log::error!("follow-up task failed: {error}"),
	}
}

/// Mission Control polls this about once a second while its window is on screen.
fn on_feed(url: &str) -> String {
	let (since, watch) = feed::parse_query(url);
	let now = Instant::now();
	if watch {
		permissions::screen_seen(now);
	}
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	feed::build(feed::Snapshot {
		sessions: &sessions,
		pending: permissions::snapshot(now),
		usage: usage::read(),
		hooks_installed: HOOKS_INSTALLED.load(Ordering::Relaxed),
		deck_answers: permissions::KEYS_VISIBLE.load(Ordering::Relaxed),
		now,
		now_ms: feed::now_ms(),
		since,
	})
	.to_string()
}

/// Mission Control: answer a prompt, open or dismiss a session, install hooks.
fn on_act(body: &[u8]) -> Result<String, &'static str> {
	let command = feed::parse_act(body, talk::token_ok).inspect_err(|e| log::warn!("act: {e}"))?;
	let ok = match command {
		feed::Command::Decide(id, decision) => permissions::decide(id, decision),
		feed::Command::Seen(id) => {
			let seen = STORE.lock().unwrap().acknowledge(&id);
			spawn_redraw();
			seen
		}
		feed::Command::Open(id) => {
			STORE.lock().unwrap().acknowledge(&id);
			if let Some(rt) = RUNTIME.get() {
				rt.spawn(async move {
					if !open_session_id(id).await {
						let _ = tokio::task::spawn_blocking(system::focus_claude).await;
					}
					redraw().await;
				});
			}
			true
		}
		feed::Command::InstallHooks => {
			let done = hooks::settings_path().map(|p| hooks::install(&p));
			refresh_hooks_installed();
			matches!(done, Some(Ok(_)))
		}
		feed::Command::NotifySet(settings) => {
			notify::set(settings);
			true
		}
		feed::Command::NotifyTest(settings) => {
			notify::play(settings);
			true
		}
		feed::Command::NotifyMode(mode) => {
			notify::set_mode(mode);
			true
		}
	};
	Ok(serde_json::json!({ "ok": ok }).to_string())
}

/// `POST /claude/talk` from push-to-talk (runs on a server thread).
fn on_talk(body: &[u8]) -> String {
	let declined = r#"{"accepted":false}"#.to_owned();
	let Ok(msg) = serde_json::from_slice::<talk::Message>(body) else {
		return declined;
	};
	if !talk::token_ok(&msg.token) {
		log::warn!("talk: bad token");
		return declined;
	}
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	let selected = home_selected(&sessions).map(|s| s.id);
	let home = HOME_VISIBLE.load(Ordering::Relaxed);
	let outcome = talk::update(&msg, home, selected, Instant::now());
	// fork: the live view shows which mic and whether Windows has it muted.
	if msg.state == "listening" && outcome != talk::Outcome::Declined {
		talk::set_mic(&msg.text, system::mic_muted(msg.text.trim()).ok());
	}
	if let Some(rt) = RUNTIME.get() {
		rt.spawn(redraw());
		if outcome == talk::Outcome::SendNow {
			rt.spawn(deliver_talk(None, true));
		}
		if let talk::Outcome::Shown(Some(until)) = outcome {
			rt.spawn(async move {
				tokio::time::sleep_until(until.into()).await;
				if talk::expire(Instant::now()) {
					redraw().await;
				}
			});
		}
		if let talk::Outcome::SendLater(serial) = outcome {
			rt.spawn(async move {
				// Redraw the countdown, then send if nobody cancelled.
				tokio::time::sleep(talk::SEND_DELAY / 2).await;
				redraw().await;
				tokio::time::sleep(talk::SEND_DELAY / 2).await;
				deliver_talk(Some(serial), true).await;
			});
		}
	}
	format!(r#"{{"accepted":{}}}"#, outcome != talk::Outcome::Declined)
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct NoSettings {}

/// F8: control keys. Brings the Claude app forward and presses its shortcut.
struct ShortcutAction<const K: u8>;
impl<const K: u8> ShortcutAction<K> {
	fn shortcut() -> system::Shortcut {
		match K {
			0 => system::Shortcut::Stop,
			1 => system::Shortcut::New,
			2 => system::Shortcut::Mode,
			3 => system::Shortcut::Model,
			_ => system::Shortcut::Effort,
		}
	}
}

#[async_trait]
impl<const K: u8> Action for ShortcutAction<K> {
	const UUID: ActionUuid = match K {
		0 => STOP,
		1 => NEW,
		2 => MODE,
		3 => MODEL,
		_ => EFFORT,
	};
	type Settings = NoSettings;

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		match tokio::task::spawn_blocking(|| system::send_shortcut(Self::shortcut())).await {
			Ok(Ok(())) => {}
			Ok(Err(error)) => {
				log::warn!("shortcut: {error:#}");
				let _ = instance.show_alert().await;
			}
			Err(error) => log::error!("shortcut task failed: {error}"),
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

/// F3: jump to the session that needs you (waiting first, then done); press again for the next.
struct NeedsAction;
#[async_trait]
impl Action for NeedsAction {
	const UUID: ActionUuid = NEEDS;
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

	// On release: the switched-to page must not get this press's key-up.
	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		if STORE.lock().unwrap().sessions().is_empty() {
			focus_claude(instance).await;
		} else {
			open_menu(instance).await;
		}
		Ok(())
	}

	async fn dial_up(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		self.key_up(instance, settings).await
	}
}

/// Menu page: one session per key. Press to open it and go back to the normal page.
struct MenuItemAction;
#[async_trait]
impl Action for MenuItemAction {
	const UUID: ActionUuid = MENU_ITEM;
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

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let id = {
			let groups = menu_keys().await;
			let keys = groups
				.iter()
				.find(|k| k.iter().any(|i| i.instance_id == instance.instance_id));
			let sessions = STORE.lock().unwrap().sessions().to_vec();
			let order = sessions::menu_order(&sessions);
			keys.and_then(|keys| {
				let slot = keys
					.iter()
					.position(|i| i.instance_id == instance.instance_id)?;
				let (page, _) = menu_page(order.len(), keys.len());
				order.get(page * keys.len() + slot).map(|s| s.id.clone())
			})
		};
		let Some(id) = id else {
			return Ok(());
		};
		let seen = STORE.lock().unwrap().acknowledge(&id);
		close_menu(&instance.device_id).await;
		open_session(instance, id).await;
		if seen {
			spawn_redraw();
		}
		Ok(())
	}
}

/// Menu page: Back (0), Previous page (1), Next page (2).
struct MenuNavAction<const K: u8>;
#[async_trait]
impl<const K: u8> Action for MenuNavAction<K> {
	const UUID: ActionUuid = match K {
		0 => MENU_BACK,
		1 => MENU_PREV,
		_ => MENU_NEXT,
	};
	type Settings = NoSettings;

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		match K {
			0 => close_menu(&instance.device_id).await,
			1 => turn_menu_page(-1).await,
			_ => turn_menu_page(1).await,
		}
		Ok(())
	}
}

/// Menu page knob: turn to page, press to go back.
struct MenuKnobAction;
#[async_trait]
impl Action for MenuKnobAction {
	const UUID: ActionUuid = MENU_KNOB;
	type Settings = NoSettings;

	async fn dial_rotate(
		&self,
		_: &Instance,
		_: &Self::Settings,
		ticks: i16,
		_: bool,
	) -> OpenActionResult<()> {
		turn_menu_page(ticks.signum() as i64).await;
		Ok(())
	}

	async fn dial_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		close_menu(&instance.device_id).await;
		Ok(())
	}
}

/// Allow (0) / Deny (1) / Always allow (2) for the oldest waiting permission prompt.
struct DecisionAction<const K: u8>;
impl<const K: u8> DecisionAction<K> {
	fn decision() -> permissions::Decision {
		match K {
			0 => permissions::Decision::Allow,
			1 => permissions::Decision::Deny,
			_ => permissions::Decision::Always,
		}
	}
}

#[async_trait]
impl<const K: u8> Action for DecisionAction<K> {
	const UUID: ActionUuid = match K {
		0 => ALLOW,
		1 => DENY,
		_ => ALWAYS,
	};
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
		redraw().await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		if permissions::decide_oldest(Self::decision()) {
			let _ = instance.show_ok().await;
		} else {
			let _ = instance.show_alert().await;
		}
		Ok(())
	}
}

struct SessionAction;
#[async_trait]
impl Action for SessionAction {
	const UUID: ActionUuid = SESSION;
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
		redraw().await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let groups = session_keys().await;
		let slot = groups
			.iter()
			.find_map(|keys| slot_of(keys, &instance.instance_id));
		let id = slot.and_then(|s| {
			STORE
				.lock()
				.unwrap()
				.sessions()
				.get(s)
				.map(|x| x.id.clone())
		});
		if let Some(id) = id {
			let seen = STORE.lock().unwrap().acknowledge(&id);
			open_session(instance, id).await;
			if seen {
				spawn_redraw();
			}
		} else if !HOOKS_INSTALLED.load(Ordering::Relaxed) {
			let _ = instance.show_alert().await;
		}
		Ok(())
	}

	async fn send_to_plugin(
		&self,
		instance: &Instance,
		_: &Self::Settings,
		payload: &serde_json::Value,
	) -> OpenActionResult<()> {
		let request = payload
			.get("request")
			.and_then(|v| v.as_str())
			.unwrap_or("status");
		let Some(path) = hooks::settings_path() else {
			return instance
				.send_to_property_inspector(
					json!({ "installed": false, "error": "Can't find your home folder." }),
				)
				.await;
		};
		let result = match request {
			"install" => hooks::install(&path).map(Some),
			"uninstall" => hooks::uninstall(&path).map(Some),
			"mcp-install" | "mcp-uninstall" => match hooks::user_config_path() {
				Some(config) if request == "mcp-install" => hooks::install_mcp(&config).map(Some),
				Some(config) => hooks::uninstall_mcp(&config).map(Some),
				None => Err(anyhow::anyhow!("Can't find ~/.claude.json")),
			},
			_ => Ok(None),
		};
		refresh_hooks_installed();
		redraw().await;
		let mut reply = json!({
			"installed": HOOKS_INSTALLED.load(Ordering::Relaxed),
			"path": path.display().to_string(),
			"sessions": STORE.lock().unwrap().sessions().len(),
			"mcpInstalled": hooks::user_config_path().is_some_and(|p| hooks::mcp_installed_at(&p)),
			"mcpPath": hooks::user_config_path().map(|p| p.display().to_string()),
		});
		match result {
			Ok(Some(outcome)) => {
				reply["changed"] = json!(outcome.changed);
				reply["backup"] = json!(outcome.backup.map(|b| b.display().to_string()));
			}
			Ok(None) => {}
			Err(error) => reply["error"] = json!(format!("{error:#}")),
		}
		instance.send_to_property_inspector(reply).await
	}
}

struct ScrollAction;
#[async_trait]
impl Action for ScrollAction {
	const UUID: ActionUuid = SCROLL;
	type Settings = NoSettings;

	async fn dial_rotate(
		&self,
		_: &Instance,
		_: &Self::Settings,
		ticks: i16,
		_: bool,
	) -> OpenActionResult<()> {
		if talk::cancel_pending() {
			redraw().await;
			return Ok(());
		}
		// fork: deck pages: sparkline window / app volume / window selection.
		if pages::SHOWN.load(Ordering::Relaxed) {
			touched();
			let page = pages::visible();
			let _ = tokio::task::spawn_blocking(move || {
				pages::big_turn(page, ticks as i64, Instant::now())
			})
			.await;
			redraw().await;
			redraw_after(pages::media::OVERLAY);
			return Ok(());
		}
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		if HOME_VISIBLE.load(Ordering::Relaxed) && turn_strip_page(ticks.signum() as i64) {
			redraw().await;
			return Ok(());
		}
		if HOME_VISIBLE.load(Ordering::Relaxed) {
			// fork: drill-down. Projects level: scroll the project's sessions on the bottom row.
			// Session level: move between the project's sessions.
			let groups = nav_groups(&sessions);
			let id = NAV.lock().unwrap().turn_items(&groups, ticks as i64);
			if id.is_some() {
				pick(id);
			}
			redraw().await;
			return Ok(());
		}
		// F4: move the selection through sessions; session keys scroll to keep it in view.
		if sessions.is_empty() {
			return Ok(());
		}
		let current = {
			let sel = SELECTED.lock().unwrap();
			sel.as_ref()
				.and_then(|id| sessions.iter().position(|s| &s.id == id))
		};
		let next = match current {
			Some(i) => (i as i64 + ticks as i64).clamp(0, sessions.len() as i64 - 1) as usize,
			None => 0,
		};
		*SELECTED.lock().unwrap() = Some(sessions[next].id.clone());
		let keys = session_keys().await.iter().map(Vec::len).max().unwrap_or(0);
		let offset = OFFSET.load(Ordering::Relaxed);
		if keys > 0 {
			if next < offset {
				OFFSET.store(next, Ordering::Relaxed);
			} else if next >= offset + keys {
				OFFSET.store(next + 1 - keys, Ordering::Relaxed);
			}
		}
		redraw().await;
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// fork: deck pages: Task Manager / play-pause / switch to the framed window.
		if pages::SHOWN.load(Ordering::Relaxed) {
			touched();
			page_press(instance, pages::big_press(pages::visible()), None).await;
			return Ok(());
		}
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		let target = if HOME_VISIBLE.load(Ordering::Relaxed) {
			home_selected(&sessions)
		} else {
			selected_session(&sessions)
		};
		match target {
			Some(s) => {
				let seen = STORE.lock().unwrap().acknowledge(&s.id);
				open_session(instance, s.id).await;
				if seen {
					spawn_redraw();
				}
			}
			None => focus_claude(instance).await,
		}
		Ok(())
	}

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		self.dial_down(instance, settings).await
	}
}

/// F4: a row of keys that reads as one line: the big knob's session title and state.
struct TitleLineAction;
#[async_trait]
impl Action for TitleLineAction {
	const UUID: ActionUuid = TITLE_LINE;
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
		redraw().await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// A press clears Claude's message first; the next one opens the session.
		if deck::dismiss() {
			return Ok(());
		}
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		match selected_session(&sessions) {
			Some(s) => open_session(instance, s.id).await,
			None => focus_claude(instance).await,
		}
		Ok(())
	}
}

/// F10: answer keys for a question Claude asked through the deck's MCP server.
struct AnswerAction<const K: u8>;

#[async_trait]
impl<const K: u8> Action for AnswerAction<K> {
	const UUID: ActionUuid = match K {
		0 => ANSWER_1,
		1 => ANSWER_2,
		_ => ANSWER_3,
	};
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
		redraw().await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		if deck::answer(K as usize) {
			let _ = instance.show_ok().await;
		} else {
			let _ = instance.show_alert().await;
		}
		Ok(())
	}
}

/// F10: run a tool call from Claude. Blocks for deck_ask (on its own server thread).
fn run_deck_call(call: mcp::Call) -> Result<String, String> {
	match call {
		mcp::Call::Notify { message } => {
			if message.trim().is_empty() {
				return Err("message is empty".to_owned());
			}
			// fork: the notification settings decide if (and how long) it shows.
			let settings = notify::get();
			let decision = notify::decide(
				&settings,
				notify::Event::DeckMessage,
				"",
				settings.quiet_when_focused && system::claude_focused(),
			);
			if decision.sound {
				notify::sound();
			}
			if decision.show.is_none() {
				return Ok("The user turned deck messages off in AI Dock's notification settings, so this was not shown. Say it in chat instead.".to_owned());
			}
			deck::notify_for(&message, settings.duration());
			Ok("Shown on the deck.".to_owned())
		}
		mcp::Call::Ask { question, options } => {
			deck::ask(&question, &options, deck::ASK_WAIT).map(|picked| match picked {
				Some(option) => format!("The user picked: {option}"),
				None => "No answer on the deck within 5 minutes.".to_owned(),
			})
		}
	}
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct SendTextSettings {
	text: String,
	/// Press Enter after typing (send). Off: leave it in the composer to edit.
	enter: bool,
}

impl Default for SendTextSettings {
	fn default() -> Self {
		Self {
			text: String::new(),
			enter: true,
		}
	}
}

/// F6: type a saved message into the picked session (big knob) and send it.
struct SendTextAction;
impl SendTextAction {
	async fn show(instance: &Instance, settings: &SendTextSettings) {
		let _ = instance
			.set_image(Some(render::send_key(&settings.text, settings.enter)), None)
			.await;
	}
}

#[async_trait]
impl Action for SendTextAction {
	const UUID: ActionUuid = SEND_TEXT;
	type Settings = SendTextSettings;

	async fn will_appear(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		Self::show(instance, settings).await;
		Ok(())
	}

	async fn did_receive_settings(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		Self::show(instance, settings).await;
		Ok(())
	}

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		if settings.text.trim().is_empty() {
			let _ = instance.show_alert().await;
			return Ok(());
		}
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		match selected_session(&sessions) {
			Some(s) => open_session(instance, s.id).await,
			None => focus_claude(instance).await,
		}
		tokio::time::sleep(COMPOSER_DELAY).await;
		let (text, enter) = (settings.text.clone(), settings.enter);
		match tokio::task::spawn_blocking(move || system::type_text(&text, enter)).await {
			Ok(Ok(())) => {}
			Ok(Err(error)) => {
				log::warn!("send text: {error:#}");
				let _ = instance.show_alert().await;
			}
			Err(error) => log::error!("send text task failed: {error}"),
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

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct LaunchSettings {
	/// Project folder for the new session; empty = the app's default.
	folder: String,
	/// Prompt filled into the new session.
	prompt: String,
	/// Press Enter once the session opens, so the prompt is sent.
	send: bool,
}

/// F5: pinned launch key. Starts a new Code session in a folder, with a prompt.
struct LaunchAction;
impl LaunchAction {
	async fn show(instance: &Instance, settings: &LaunchSettings) {
		let project = if settings.folder.trim().is_empty() {
			"Claude".to_owned()
		} else {
			sessions::project_name(settings.folder.trim())
		};
		let _ = instance
			.set_image(Some(render::launch_key(&project, &settings.prompt)), None)
			.await;
	}
}

#[async_trait]
impl Action for LaunchAction {
	const UUID: ActionUuid = LAUNCH;
	type Settings = LaunchSettings;

	async fn will_appear(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		Self::show(instance, settings).await;
		Ok(())
	}

	async fn did_receive_settings(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		Self::show(instance, settings).await;
		Ok(())
	}

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		let url = desktop::new_session_url(&settings.folder, &settings.prompt);
		if let Err(error) = open_url(url).await {
			log::warn!("open_url failed: {error}");
			let _ = instance.show_alert().await;
			return Ok(());
		}
		let _ = tokio::task::spawn_blocking(system::focus_claude).await;
		if settings.send && !settings.prompt.trim().is_empty() {
			tokio::time::sleep(NEW_SESSION_DELAY).await;
			// Enter on an already-sent (empty) composer does nothing, so this is safe either way.
			match tokio::task::spawn_blocking(|| system::type_text("", true)).await {
				Ok(Ok(())) => {}
				Ok(Err(error)) => {
					log::warn!("launch send: {error:#}");
					let _ = instance.show_alert().await;
				}
				Err(error) => log::error!("launch task failed: {error}"),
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

/// Everything the usage key and `GET /claude/usage` show: live totals from the session logs,
/// plus the plan % the desktop app last saw. Blocking (reads files).
fn usage_snapshot() -> (logusage::Summary, Option<usage::Usage>) {
	let now = usage::now_ms();
	let roots = logusage::roots();
	let mut summary = {
		let mut scanner = LOG_SCANNER.lock().unwrap();
		scanner.scan(&roots, now);
		scanner.summary(now, logusage::utc_offset_min())
	};
	summary.sources = roots.iter().map(|p| p.display().to_string()).collect();
	(summary, usage::read())
}

/// JSON for `GET /claude/usage` (Mission Control, scripts). Times are epoch ms; cost is the
/// API list price in US$.
fn usage_json() -> String {
	let (summary, plan) = usage_snapshot();
	let now = usage::now_ms();
	let mut value = serde_json::to_value(&summary).unwrap_or_default();
	value["plan"] = match plan {
		Some(p) => json!({
			"fiveHourPct": p.five_hour,
			"weekPct": p.week,
			"atMs": p.at_ms,
			"stale": now.saturating_sub(p.at_ms) > usage::STALE_MS,
		}),
		None => serde_json::Value::Null,
	};
	value.to_string()
}

/// F9: draw every Usage key: live totals from Claude Code's logs (+ the app's plan %).
async fn redraw_usage() {
	let instances = visible_instances(USAGE).await;
	if instances.is_empty() {
		return;
	}
	let Ok((summary, plan)) = tokio::task::spawn_blocking(usage_snapshot).await else {
		return;
	};
	let now = usage::now_ms();
	let plan = plan.filter(|u| now.saturating_sub(u.at_ms) <= usage::STALE_MS);
	let image = render::usage_key(
		USAGE_VIEW.load(Ordering::Relaxed) % 3,
		&summary,
		plan.as_ref(),
		now,
	);
	let mut sent = SENT.lock().await;
	for instance in instances {
		if sent.get(&instance.instance_id) != Some(&image)
			&& instance.set_image(Some(image.clone()), None).await.is_ok()
		{
			sent.insert(instance.instance_id.clone(), image.clone());
		}
	}
}

/// F9: live usage. Shows the 5-hour block (cost, tokens, time to reset), today, or the last
/// 7 days; press to switch.
struct UsageAction;
#[async_trait]
impl Action for UsageAction {
	const UUID: ActionUuid = USAGE;
	type Settings = NoSettings;

	async fn will_appear(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		redraw_usage().await;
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

	async fn key_down(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		USAGE_VIEW.fetch_add(1, Ordering::Relaxed);
		redraw_usage().await;
		Ok(())
	}
}

struct FocusAction;
#[async_trait]
impl Action for FocusAction {
	const UUID: ActionUuid = FOCUS;
	type Settings = NoSettings;

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		focus_claude(instance).await;
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		focus_claude(instance).await;
		Ok(())
	}
}

async fn audio<T: Send + 'static>(
	instance: &Instance,
	f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Option<T> {
	match tokio::task::spawn_blocking(f).await {
		Ok(Ok(v)) => Some(v),
		Ok(Err(error)) => {
			log::warn!("audio: {error:#}");
			let _ = instance.show_alert().await;
			None
		}
		Err(error) => {
			log::error!("audio task failed: {error}");
			None
		}
	}
}

struct AudioAction<const MIC_ACTION: bool>;
impl<const M: bool> AudioAction<M> {
	fn endpoint() -> Endpoint {
		if M {
			Endpoint::Microphone
		} else {
			Endpoint::Speakers
		}
	}
	fn hud_title() -> &'static str {
		if M {
			"Mic · ● mute"
		} else {
			"Volume · ● mute"
		}
	}
	async fn show_mute(instance: &Instance) {
		if instance.controller == "Keypad"
			&& let Some(muted) = audio(instance, || system::is_muted(Self::endpoint())).await
		{
			let _ = instance
				.set_image(Some(render::audio_key(M, muted)), None)
				.await;
		}
	}
}

#[async_trait]
impl<const M: bool> Action for AudioAction<M> {
	const UUID: ActionUuid = if M { MIC } else { VOLUME };
	type Settings = NoSettings;

	async fn will_appear(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		Self::show_mute(instance).await;
		Ok(())
	}

	async fn dial_rotate(
		&self,
		instance: &Instance,
		_: &Self::Settings,
		ticks: i16,
		_: bool,
	) -> OpenActionResult<()> {
		if talk::cancel_pending() {
			redraw().await;
			return Ok(());
		}
		// fork: right knob in page mode swaps pages.
		if !M
			&& HOME_VISIBLE.load(Ordering::Relaxed)
			&& pages::turn_mode(ticks as i64, Instant::now())
		{
			touched();
			page_changed().await;
			return Ok(());
		}
		if let Some((level, muted)) = audio(instance, move || {
			let level = system::change_volume(Self::endpoint(), ticks, VOLUME_STEP)?;
			Ok((level, system::is_muted(Self::endpoint()).unwrap_or(false)))
		})
		.await
		{
			show_hud(home::Hud::level(Self::hud_title(), level, muted));
		}
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// fork: right knob press on the AI Dock profile = page mode (speaker mute moved to the
		// Media page: hold the output key). Elsewhere it still mutes.
		if !M && HOME_VISIBLE.load(Ordering::Relaxed) {
			touched();
			pages::press_mode(Instant::now());
			page_changed().await;
			return Ok(());
		}
		if let Some(muted) = audio(instance, || system::toggle_mute(Self::endpoint())).await {
			show_hud(home::Hud::new(
				Self::hud_title(),
				if muted { "Muted" } else { "On" },
			));
		}
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		if audio(instance, || system::toggle_mute(Self::endpoint()))
			.await
			.is_some()
		{
			Self::show_mute(instance).await;
		}
		Ok(())
	}
}

// ---------------------------------------------------------------------------------------------
// Deck UX v2: the "AI Dock" home page (layout Context) and the Launchpad.

/// Instances of `uuid` per device, in reading order.
async fn keys_by_device(uuid: &'static str) -> Vec<Vec<Arc<Instance>>> {
	let mut by_device: HashMap<String, Vec<Arc<Instance>>> = HashMap::new();
	for instance in visible_instances(uuid).await {
		if instance.is_in_multi_action {
			continue;
		}
		by_device
			.entry(instance.device_id.clone())
			.or_default()
			.push(instance);
	}
	by_device
		.into_values()
		.map(|mut keys| {
			keys.sort_by_key(|i| i.coordinates.map(|c| (c.row, c.column)));
			keys
		})
		.collect()
}

fn picked() -> Option<(String, Instant)> {
	let id = SELECTED.lock().unwrap().clone()?;
	let at = SELECTED_AT.lock().unwrap().unwrap_or_else(Instant::now);
	Some((id, at))
}

fn pick(id: Option<String>) {
	*SELECTED.lock().unwrap() = id;
	*SELECTED_AT.lock().unwrap() = Some(Instant::now());
}

/// The home page's selected session (your recent pick, else the most urgent).
fn home_selected(sessions: &[sessions::Session]) -> Option<sessions::Session> {
	// fork: inside a session (drill-down) that session is the selection, however long ago.
	// In the project view the framed session is.
	let inside = {
		let nav = NAV.lock().unwrap();
		match nav.level {
			nav::Level::Session => nav.session.clone(),
			nav::Level::Project => match &nav.framed {
				Some(nav::Item::Session(id)) => Some(id.clone()),
				_ => None,
			},
			nav::Level::Projects => None,
		}
	};
	if let Some(s) = inside.and_then(|id| sessions.iter().find(|s| s.id == id)) {
		return Some(s.clone());
	}
	let p = picked();
	home::effective_selection(
		sessions,
		p.as_ref().map(|(id, at)| (id.as_str(), *at)),
		Instant::now(),
	)
	.cloned()
}

/// fork: drill-down projects: local sessions by repo folder, plus Claude project threads.
fn nav_groups(sessions: &[sessions::Session]) -> Vec<nav::Group> {
	nav::groups(
		sessions,
		&thread_keys::infos(),
		Instant::now(),
		usage::now_ms(),
	)
}

/// How long since the deck was last touched (None = never).
fn deck_idle() -> Option<Duration> {
	LAST_DECK_INPUT
		.lock()
		.unwrap()
		.map(|t| Instant::now().saturating_duration_since(t))
}

/// fork: whose permission prompt / question the page shows: the session you're inside, else,
/// once the deck has sat idle, the oldest one waiting. None = only badges.
fn prompt_target() -> Option<String> {
	// A project thread's decision you asked for by pressing its key shows at once.
	if let Some(id) = questions::external() {
		return Some(id);
	}
	let nav = NAV.lock().unwrap().clone();
	if nav.level == nav::Level::Session
		&& let Some(id) = &nav.session
		&& (permissions::pending_for(id).is_some() || questions::pending_for(id))
	{
		return Some(id.clone());
	}
	let oldest = permissions::oldest_detail_for(None)
		.map(|(session, ..)| session)
		.or_else(|| questions::current_for(None).map(|q| q.session))?;
	nav::prompt_visible(&nav, &oldest, deck_idle()).then_some(oldest)
}

/// What takes over the page right now: a held permission prompt, else Claude's question or message.
fn current_takeover(sessions: &[sessions::Session]) -> (home::Takeover, Option<String>) {
	if let Some(t) = talk::current() {
		let name = t
			.session
			.as_ref()
			.and_then(|id| sessions.iter().find(|s| &s.id == id))
			.map(|s| s.name());
		let view = match &t.phase {
			talk::Phase::Listening => Some((home::TalkView::Listening, String::new())),
			talk::Phase::Transcribing => Some((home::TalkView::Transcribing, String::new())),
			talk::Phase::Pending { text, at } => Some((
				home::TalkView::Sending(talk::seconds_left(*at, Instant::now()).max(1)),
				text.clone(),
			)),
			talk::Phase::Cancelled => None,
			talk::Phase::Typed { text, until } => {
				(Instant::now() < *until).then(|| (home::TalkView::Typed, text.clone()))
			}
		};
		if let Some((phase, text)) = view {
			let (here, level) = (t.here, t.level);
			let queues = !here
				&& t.session.as_ref().is_some_and(|id| {
					followup::should_queue(sessions.iter().find(|s| &s.id == id).map(|s| s.state))
				});
			return (
				home::Takeover::Talk {
					phase,
					text,
					here,
					level,
					queues,
					mic: talk::short_mic(&t.mic.name),
					muted: t.mic.muted == Some(true),
					quiet: talk::quiet(&t, Instant::now()),
				},
				name,
			);
		}
	}
	let target = prompt_target();
	if let Some((session, tool, detail, queued)) = target
		.as_deref()
		.and_then(|t| permissions::oldest_detail_for(Some(t)))
	{
		let name = sessions.iter().find(|s| s.id == session).map(|s| s.name());
		let risk = home::risk(&tool, &detail);
		return (
			home::Takeover::Approval {
				session,
				tool,
				detail,
				risk,
				queued,
			},
			name,
		);
	}
	if let Some(q) = target
		.as_deref()
		.and_then(|t| questions::current_for(Some(t)))
	{
		let name = sessions
			.iter()
			.find(|s| s.id == q.session)
			.map(|s| s.name())
			.or(q.title.clone()); // fork: project thread decisions
		return (
			home::Takeover::Choice {
				header: q.header,
				text: q.text,
				options: q.options,
				more: q.more,
				step: q.step,
				steps: q.steps,
			},
			name,
		);
	}
	let shown = deck::shown(Instant::now());
	if let Some(deck::Shown::Question { text, options }) = shown {
		return (home::Takeover::Question { text, options }, None);
	}
	if let Some(view) = away::view(sessions, Instant::now()) {
		let name = match &view {
			away::View::Visit { session, .. } => {
				sessions.iter().find(|s| &s.id == session).map(|s| {
					let what = match s.state {
						sessions::State::Waiting => "needs you",
						sessions::State::Done => "done",
						sessions::State::Working => "working",
						sessions::State::Idle => "seen",
					};
					format!("{} · {what}", s.name())
				})
			}
			_ => None,
		};
		return (home::Takeover::Welcome(view), name);
	}
	match shown {
		Some(deck::Shown::Message(text)) => (home::Takeover::Message(text), None),
		_ => (home::Takeover::None, None),
	}
}

// fork: strip paging. Long text is paged per key (render_home::strip); the big knob and the
// Next key turn pages. A new takeover starts on page 1; live talk text shows its last page.
static STRIP_PAGE: AtomicUsize = AtomicUsize::new(0);
static STRIP_PAGES: AtomicUsize = AtomicUsize::new(1);
static STRIP_SHOWN: Mutex<String> = Mutex::new(String::new());

fn strip_page(takeover: &home::Takeover) -> usize {
	if matches!(takeover, home::Takeover::Talk { .. }) {
		STRIP_SHOWN.lock().unwrap().clear();
		return usize::MAX;
	}
	let id = format!("{takeover:?}");
	let mut shown = STRIP_SHOWN.lock().unwrap();
	if *shown != id {
		*shown = id;
		STRIP_PAGE.store(0, Ordering::Relaxed);
		STRIP_PAGES.store(1, Ordering::Relaxed);
	}
	STRIP_PAGE.load(Ordering::Relaxed)
}

/// Turn the shown strip by `delta` pages (wrapping). False when it has only one page.
fn turn_strip_page(delta: i64) -> bool {
	let pages = STRIP_PAGES.load(Ordering::Relaxed);
	if pages < 2 || STRIP_SHOWN.lock().unwrap().is_empty() {
		return false;
	}
	let page = STRIP_PAGE.load(Ordering::Relaxed) as i64;
	STRIP_PAGE.store(
		(page + delta).rem_euclid(pages as i64) as usize,
		Ordering::Relaxed,
	);
	true
}

async fn put(instance: &Instance, image: String, sent: &mut HashMap<String, String>) {
	if sent.get(&instance.instance_id) != Some(&image)
		&& instance.set_image(Some(image.clone()), None).await.is_ok()
	{
		sent.insert(instance.instance_id.clone(), image);
	}
}

async fn redraw_home(sessions: &[sessions::Session], sent: &mut HashMap<String, String>) {
	if !HOME_VISIBLE.load(Ordering::Relaxed) && visible_instances(HOME_SLOT).await.is_empty() {
		pages::SHOWN.store(false, Ordering::Relaxed); // fork
		return;
	}
	let dim = BREATH.load(Ordering::Relaxed);
	let (takeover, takeover_name) = current_takeover(sessions);
	// fork: deck pages draw on these six keys; prompts, questions and talk still take over.
	let takes_over = matches!(
		takeover,
		home::Takeover::Approval { .. }
			| home::Takeover::Question { .. }
			| home::Takeover::Choice { .. }
			| home::Takeover::Talk { .. }
	);
	let page_banner = pages::banner(Instant::now())
		.filter(|_| !takes_over)
		.map(pages::banner_images);
	if pages::current() != pages::Page::AiDock && !takes_over {
		redraw_page(page_banner, sent).await;
		return;
	}
	pages::SHOWN.store(false, Ordering::Relaxed);
	if takeover == home::Takeover::None {
		STRIP_SHOWN.lock().unwrap().clear();
	}
	// fork: a prompt shown by itself (deck idle) opens its session's level.
	let groups = nav_groups(sessions);
	let shown_for = match &takeover {
		home::Takeover::Approval { .. } | home::Takeover::Choice { .. } => prompt_target(),
		_ => None,
	};
	let nav = {
		let mut nav = NAV.lock().unwrap();
		if let Some(session) = &shown_for {
			nav.enter(&groups, session);
		}
		nav.resolve(&groups);
		nav.clone()
	};
	match nav.level {
		nav::Level::Session => pick(nav.session.clone()),
		nav::Level::Project => {
			if let Some(nav::Item::Session(id)) = nav.framed_item(&groups) {
				pick(Some(id));
			}
		}
		nav::Level::Projects => {}
	}
	let peek = nav::peeking(*PEEK_UNTIL.lock().unwrap(), Instant::now());
	let selected = home_selected(sessions);
	let hooks = HOOKS_INSTALLED.load(Ordering::Relaxed);
	let mut slot_map = HashMap::new();
	for keys in keys_by_device(HOME_SLOT).await {
		if takeover != home::Takeover::None {
			let page = strip_page(&takeover);
			let (images, pages) =
				render_home::strip(&takeover, takeover_name.as_deref(), keys.len(), false, page);
			STRIP_PAGES.store(pages, Ordering::Relaxed);
			for (instance, image) in keys.iter().zip(images) {
				slot_map.insert(instance.instance_id.clone(), None);
				put(instance, image, sent).await;
			}
			continue;
		}
		for (i, (instance, cell)) in keys
			.iter()
			.zip(nav.top(&groups, keys.len(), peek))
			.enumerate()
		{
			let image = match (&page_banner, &cell) {
				// fork: landing on AI Dock in page mode: its name on the top row.
				(Some(banner), _) => banner[i.min(2)].clone(),
				(None, nav::Cell::Empty) => render_home::empty_tile(hooks || i > 0),
				(None, _) => nav_image(&cell, &groups, sessions, dim),
			};
			slot_map.insert(instance.instance_id.clone(), Some(cell));
			put(instance, image, sent).await;
		}
	}
	*HOME_SLOTS.lock().unwrap() = slot_map;
	let queued = selected
		.as_ref()
		.is_some_and(|s| followup::queued_for(&s.id).is_some());
	let acts = home::actions(&takeover, selected.as_ref(), queued);
	// fork: projects level: the bottom row shows the picked project's sessions instead.
	let bottom = (takeover == home::Takeover::None)
		.then(|| nav.bottom(&groups))
		.flatten();
	// fork: project view: Chat / contextual / Resolve for the framed item.
	let project_row = (takeover == home::Takeover::None && nav.level == nav::Level::Project)
		.then(|| project_row(&nav, &groups, sessions))
		.flatten();
	let acts = match &project_row {
		Some(row) => row.acts.clone(),
		None => acts,
	};
	let hud = current_hud().filter(|_| home::hud_allowed(&takeover));
	let hud_images = hud.as_ref().map(|h| render_home::hud(h, 3));
	for (k, uuid) in [HOME_ACT_1, HOME_ACT_2, HOME_ACT_3].into_iter().enumerate() {
		let image = match (&hud_images, &bottom) {
			(Some(images), _) => images[k].clone(),
			(None, Some(cells)) => match &cells[k] {
				nav::Cell::Empty => render_home::action_key(&home::Act::Blank),
				cell => nav_image(cell, &groups, sessions, dim),
			},
			(None, None) => match (&project_row, &acts[k]) {
				(
					Some(ProjectRow {
						ping: Some((_, image)),
						..
					}),
					home::Act::Ping,
				) => image.clone(),
				_ => render_home::action_key(&acts[k]),
			},
		};
		for instance in visible_instances(uuid).await {
			put(&instance, image.clone(), sent).await;
		}
	}
	*HOME_ACTS.lock().unwrap() = Some(acts);
	*NAV_BOTTOM.lock().unwrap() = bottom;
	*PROJECT_ROW.lock().unwrap() = project_row;
}

/// fork: the project view's bottom row and what it acts on.
#[derive(Clone, Debug)]
struct ProjectRow {
	item: nav::Item,
	cloud: bool,
	/// Repo folder (local) or `chan_…` (cloud).
	open: String,
	acts: [home::Act; 3],
	/// The latest thing waiting in another project, shown instead of Chat: (item, its key image).
	ping: Option<(nav::Item, String)>,
}

fn project_row(
	nav: &nav::Nav,
	groups: &[nav::Group],
	sessions: &[sessions::Session],
) -> Option<ProjectRow> {
	let group = nav.group_of(groups)?;
	let item = nav.framed_item(groups)?;
	let ctx = match &item {
		nav::Item::Session(id) => nav::contextual(
			permissions::pending_for(id).is_some(),
			questions::pending_for(id),
			sessions
				.iter()
				.any(|s| &s.id == id && s.state == sessions::State::Working),
			false,
		),
		nav::Item::Thread(key) => {
			let (decision, working) = thread_keys::context(key);
			nav::contextual(false, decision, working, true)
		}
	};
	let middle = match ctx {
		nav::Ctx::Allow => home::Act::Allow,
		nav::Ctx::Answer => home::Act::Reply,
		nav::Ctx::Stop => home::Act::Stop,
		nav::Ctx::Open => home::Act::Open,
	};
	let waiting = waiting_items(groups, sessions);
	let ping = nav::ping(&waiting, Some(&group.id)).map(|w| {
		let words = match &w.item {
			nav::Item::Session(id) => sessions
				.iter()
				.find(|s| &s.id == id)
				.map(render_home::description)
				.unwrap_or_default(),
			nav::Item::Thread(key) => thread_keys::title(key),
		};
		let icon = item_icon(groups, &w.item).unwrap_or_else(|| icons::auto(&w.group));
		(w.item.clone(), render_home::ping_key(&icon, &words))
	});
	let chat = if ping.is_some() {
		home::Act::Ping
	} else if group.cloud || group.open.is_empty() {
		home::Act::Chat
	} else {
		home::Act::Folder
	};
	Some(ProjectRow {
		item,
		cloud: group.cloud,
		open: group.open.clone(),
		acts: [chat, middle, home::Act::Resolve],
		ping,
	})
}

/// fork: image for a drill-down cell (project, session or project thread).
fn nav_image(
	cell: &nav::Cell,
	groups: &[nav::Group],
	sessions: &[sessions::Session],
	dim: bool,
) -> String {
	match cell {
		nav::Cell::Group { index, framed } => {
			let g = &groups[*index];
			let icon = icons::for_project(&g.id, &g.name);
			let age = thread_keys::age_label(usage::now_ms(), g.at_ms, g.working);
			let image = render_home::group_tile(
				&g.name,
				g.needs,
				g.working,
				g.cloud,
				*framed,
				&icon,
				age.as_deref(),
			);
			// Notification flash / badge of anything inside shows on the project.
			let now = Instant::now();
			let mark = g.items.iter().find_map(|item| {
				notify::mark_for(
					&match item {
						nav::Item::Session(id) => notify::Target::Session(id.clone()),
						nav::Item::Thread(key) => notify::Target::Project(key.clone()),
					},
					now,
				)
			});
			notify::decorate(image, mark)
		}
		nav::Cell::Item {
			item: nav::Item::Session(id),
			framed,
		} => match sessions.iter().find(|s| &s.id == id) {
			Some(s) => notify::decorate_for(
				render_home::session_tile_marked(
					s,
					permissions::pending_for(&s.id)
						.or_else(|| questions::pending_for(&s.id).then(|| "answer".to_owned()))
						.as_deref(),
					*framed,
					dim,
					followup::queued_for(&s.id).as_deref(),
					item_icon(groups, &nav::Item::Session(s.id.clone())).as_ref(),
					thread_keys::age_label(
						usage::now_ms(),
						nav::session_ms(s, Instant::now(), usage::now_ms()),
						s.state == sessions::State::Working,
					)
					.as_deref(),
				),
				&notify::Target::Session(s.id.clone()),
			),
			None => render_home::empty_tile(true),
		},
		nav::Cell::Item {
			item: nav::Item::Thread(key),
			framed,
		} => match item_icon(groups, &nav::Item::Thread(key.clone())) {
			Some(icon) => thread_keys::nav_tile_marked(key, *framed, &icon),
			None => thread_keys::nav_tile(key),
		},
		nav::Cell::Empty => render_home::empty_tile(true),
	}
}

/// fork: the icon of the project an item is in.
fn item_icon(groups: &[nav::Group], item: &nav::Item) -> Option<icons::Icon> {
	groups
		.iter()
		.find(|g| g.items.contains(item))
		.map(|g| icons::for_project(&g.id, &g.name))
}

/// fork: everything waiting for you, for the project view's ping key.
fn waiting_items(groups: &[nav::Group], sessions: &[sessions::Session]) -> Vec<nav::Waiting> {
	let now = Instant::now();
	let now_ms = usage::now_ms();
	let threads = thread_keys::infos();
	let mut out = Vec::new();
	for g in groups {
		for item in &g.items {
			let age = match item {
				nav::Item::Session(id) => sessions
					.iter()
					.find(|s| &s.id == id && s.state == sessions::State::Waiting)
					.map(|s| now.saturating_duration_since(s.since)),
				nav::Item::Thread(key) => threads
					.iter()
					.find(|t| &t.key == key && t.needs)
					.map(|t| Duration::from_millis(now_ms.saturating_sub(t.at_ms))),
			};
			if let Some(age) = age {
				out.push(nav::Waiting {
					group: g.id.clone(),
					item: item.clone(),
					age,
				});
			}
		}
	}
	out
}

/// fork: follow a new pick into its session's level when you're inside one.
fn nav_follow(sessions: &[sessions::Session], id: Option<&str>) {
	let mut nav = NAV.lock().unwrap();
	if nav.level == nav::Level::Session {
		match id {
			Some(id) => nav.enter(&nav_groups(sessions), id),
			None => nav.back(),
		}
	}
}

fn current_hud() -> Option<home::Hud> {
	let mut hud = HUD.lock().unwrap();
	if hud
		.as_ref()
		.is_some_and(|(_, until)| Instant::now() >= *until)
	{
		*hud = None;
	}
	hud.as_ref().map(|(h, _)| h.clone())
}

/// Show knob feedback on the home page's action row for [`home::HUD_TIME`].
fn show_hud(hud: home::Hud) {
	if !HOME_VISIBLE.load(Ordering::Relaxed) {
		return;
	}
	*HUD.lock().unwrap() = Some((hud, Instant::now() + home::HUD_TIME));
	spawn_redraw();
	if let Some(rt) = RUNTIME.get() {
		rt.spawn(async {
			tokio::time::sleep(home::HUD_TIME + Duration::from_millis(30)).await;
			if HUD.lock().unwrap().is_some() && current_hud().is_none() {
				spawn_redraw();
			}
		});
	}
}

/// A press on the action row while knob feedback shows just clears it.
fn dismiss_hud() -> bool {
	let shown = current_hud().is_some();
	*HUD.lock().unwrap() = None;
	shown
}

/// "Needs you" breathing: flip the phase while something waits on the home page.
async fn breathe() {
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	// Only needs-you tiles breathe; a takeover strip stays still.
	let waiting = sessions.iter().any(|s| s.state == sessions::State::Waiting)
		&& current_takeover(&sessions).0 == home::Takeover::None;
	let was_dim = BREATH.load(Ordering::Relaxed);
	if HOME_VISIBLE.load(Ordering::Relaxed) && waiting {
		BREATH.store(!was_dim, Ordering::Relaxed);
		redraw().await;
	} else if was_dim {
		BREATH.store(false, Ordering::Relaxed);
		redraw().await;
	}
}

async fn redraw_launchpad(sent: &mut HashMap<String, String>) {
	let groups = keys_by_device(LAUNCH_ITEM).await;
	if groups.is_empty() {
		return;
	}
	let projects = PROJECTS.lock().unwrap().clone();
	for keys in groups {
		let (page, pages) = menu_page(projects.len(), keys.len());
		let label = menu::page_label(page, pages);
		for (i, instance) in keys.iter().enumerate() {
			let image = match projects.get(page * keys.len() + i) {
				Some(folder) => {
					render_home::launch_tile(folder, if i == 0 { label.as_deref() } else { None })
				}
				None => render_home::launch_empty(i == 0 && projects.is_empty()),
			};
			put(instance, image, sent).await;
		}
	}
}

/// Open the recent-projects page.
async fn open_launchpad(instance: &Instance) {
	let mut projects = tokio::task::spawn_blocking(desktop::recent_projects)
		.await
		.unwrap_or_default();
	// Folders of live sessions count too (newest app files may lag).
	for s in STORE.lock().unwrap().sessions().iter().rev() {
		if !s.cwd.is_empty() && !projects.iter().any(|p| p.eq_ignore_ascii_case(&s.cwd)) {
			projects.insert(0, s.cwd.clone());
		}
	}
	projects.truncate(desktop::MAX_PROJECTS);
	*PROJECTS.lock().unwrap() = projects;
	open_overlay(instance, home::LAUNCHPAD).await;
}

/// Open the selected session, then press a shortcut in it.
async fn in_selected(instance: &Instance, shortcut: system::Shortcut) {
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	if let Some(s) = home_selected(&sessions) {
		open_session(instance, s.id).await;
		tokio::time::sleep(COMPOSER_DELAY).await;
	}
	match tokio::task::spawn_blocking(move || system::send_shortcut(shortcut)).await {
		Ok(Ok(())) => {}
		Ok(Err(error)) => {
			log::warn!("shortcut: {error:#}");
			let _ = instance.show_alert().await;
		}
		Err(error) => log::error!("shortcut task failed: {error}"),
	}
}

/// fork: go into a session: the deck shows its level, the app opens it with the cursor in the
/// prompt box (so push-to-talk or typing goes straight in).
async fn go_into(instance: &Instance, id: String) {
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	NAV.lock().unwrap().enter(&nav_groups(&sessions), &id);
	pick(Some(id.clone()));
	let seen = STORE.lock().unwrap().acknowledge(&id);
	redraw().await;
	open_session_focused(instance, id).await;
	if seen {
		spawn_redraw();
	}
}

/// Open a session in the app and put the cursor in its prompt box.
async fn open_session_focused(instance: &Instance, id: String) {
	if !open_session_id(id).await {
		focus_claude(instance).await;
		return;
	}
	tokio::time::sleep(COMPOSER_DELAY).await;
	if let Err(error) = tokio::task::spawn_blocking(system::focus_prompt)
		.await
		.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")))
	{
		log::warn!("focus prompt: {error:#}");
	}
}

/// fork: a press on the project view's bottom row.
async fn run_project_act(instance: &Instance, act: home::Act, row: ProjectRow) {
	use home::Act;
	touched();
	let ok = |b: bool| async move {
		if b {
			let _ = instance.show_ok().await;
		} else {
			let _ = instance.show_alert().await;
		}
	};
	match (act, row.item) {
		(Act::Chat, _) if row.cloud && !row.open.is_empty() => {
			let _ = tokio::task::spawn_blocking(system::focus_claude).await;
			if let Err(error) = open_url(threads::project_url(&row.open)).await {
				log::warn!("open_url failed: {error}");
				let _ = instance.show_alert().await;
			}
		}
		(Act::Chat, _) => focus_claude(instance).await,
		// Jump to the latest ping: its project's view, it framed and open, cursor in the prompt.
		(Act::Ping, _) => match row.ping.map(|(item, _)| item) {
			Some(nav::Item::Session(id)) => {
				let sessions = STORE.lock().unwrap().sessions().to_vec();
				NAV.lock()
					.unwrap()
					.frame(&nav_groups(&sessions), &nav::Item::Session(id.clone()));
				pick(Some(id.clone()));
				redraw().await;
				open_session_focused(instance, id).await;
			}
			Some(nav::Item::Thread(key)) => {
				let sessions = STORE.lock().unwrap().sessions().to_vec();
				NAV.lock()
					.unwrap()
					.frame(&nav_groups(&sessions), &nav::Item::Thread(key.clone()));
				redraw().await;
				thread_keys::open_key(instance, &key).await;
			}
			None => {}
		},
		(Act::Folder, _) => ok(system::open_folder(&row.open)).await,
		(Act::Allow, nav::Item::Session(id)) => {
			ok(permissions::decide_oldest_for(
				Some(&id),
				permissions::Decision::Allow,
			))
			.await
		}
		// A question shows on the deck once you're inside its session.
		(Act::Reply, nav::Item::Session(id)) => {
			let sessions = STORE.lock().unwrap().sessions().to_vec();
			NAV.lock().unwrap().enter(&nav_groups(&sessions), &id);
			redraw().await;
		}
		(Act::Stop, nav::Item::Session(id)) => {
			pick(Some(id));
			in_selected(instance, system::Shortcut::Stop).await;
		}
		(Act::Open, nav::Item::Session(id)) => {
			let seen = STORE.lock().unwrap().acknowledge(&id);
			open_session_focused(instance, id).await;
			if seen {
				spawn_redraw();
			}
		}
		(Act::Reply | Act::Open, nav::Item::Thread(key)) => {
			thread_keys::open_key(instance, &key).await
		}
		(Act::Resolve, nav::Item::Session(id)) => {
			let resolved = {
				let mut store = STORE.lock().unwrap();
				store.resolve(&id);
				store.resolved()
			};
			permissions::release_session(&id);
			questions::release_session(&id);
			notify::clear(&notify::Target::Session(id.clone()));
			tokio::task::spawn_blocking(move || resolved::save(&resolved));
			let _ = instance.show_ok().await;
			redraw().await;
		}
		(Act::Resolve, nav::Item::Thread(key)) => {
			// fork: its Remote Control session on this PC goes too (back when prompted again).
			let thread_id = thread_keys::thread_id(&key);
			ok(thread_keys::resolve(&key)).await;
			if let Some(thread_id) = thread_id {
				let resolved = {
					let mut store = STORE.lock().unwrap();
					let ids: Vec<String> = store
						.threads()
						.into_iter()
						.filter(|(_, t)| *t == thread_id)
						.map(|(id, _)| id)
						.collect();
					for id in &ids {
						store.resolve(id);
						notify::clear(&notify::Target::Session(id.clone()));
					}
					(!ids.is_empty()).then(|| store.resolved())
				};
				if let Some(resolved) = resolved {
					tokio::task::spawn_blocking(move || resolved::save(&resolved));
				}
			}
			redraw().await;
		}
		_ => {}
	}
}

async fn run_act(instance: &Instance, act: home::Act) {
	use home::Act;
	touched();
	let sessions = STORE.lock().unwrap().sessions().to_vec();
	let selected = home_selected(&sessions);
	let ok = |b: bool| async move {
		if b {
			let _ = instance.show_ok().await;
		} else {
			let _ = instance.show_alert().await;
		}
	};
	match act {
		Act::Open => match selected {
			Some(s) => open_session(instance, s.id).await,
			None => focus_claude(instance).await,
		},
		Act::Review => {
			if let Some(s) = selected {
				STORE.lock().unwrap().acknowledge(&s.id);
				open_session(instance, s.id).await;
				spawn_redraw();
			}
		}
		Act::Ack => {
			if let Some(s) = selected {
				STORE.lock().unwrap().acknowledge(&s.id);
				let next = home::next_after(&sessions, Some(&s.id)).filter(|n| n != &s.id);
				nav_follow(&sessions, next.as_deref());
				pick(next);
				redraw().await;
			}
		}
		Act::Next if turn_strip_page(1) => redraw().await,
		Act::Next => {
			let next = home::next_after(&sessions, selected.as_ref().map(|s| s.id.as_str()));
			nav_follow(&sessions, next.as_deref());
			pick(next);
			redraw().await;
		}
		Act::Stop => in_selected(instance, system::Shortcut::Stop).await,
		Act::GoAhead => {
			match selected {
				Some(s) => open_session(instance, s.id).await,
				None => focus_claude(instance).await,
			}
			tokio::time::sleep(COMPOSER_DELAY).await;
			if let Err(error) =
				tokio::task::spawn_blocking(|| system::type_text(home::GO_AHEAD, true))
					.await
					.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")))
			{
				log::warn!("go ahead: {error:#}");
				let _ = instance.show_alert().await;
			}
		}
		Act::Launchpad => open_launchpad(instance).await,
		Act::OpenApp => focus_claude(instance).await,
		// fork: answer the prompt the page shows (the session you're inside).
		Act::Allow | Act::Always | Act::Deny => {
			let decision = match act {
				Act::Allow => permissions::Decision::Allow,
				Act::Always => permissions::Decision::Always,
				_ => permissions::Decision::Deny,
			};
			ok(permissions::decide_oldest_for(
				prompt_target().as_deref(),
				decision,
			))
			.await
		}
		Act::Answer(i, _) => ok(deck::answer(i)).await,
		Act::Dismiss => {
			deck::dismiss();
		}
		Act::SendNow => deliver_talk(None, true).await,
		Act::Edit => deliver_talk(None, false).await,
		Act::Cancel => {
			talk::cancel();
			redraw().await;
		}
		Act::Choose(i, _) => ok(questions::choose_for(prompt_target().as_deref(), i)).await,
		Act::More => {
			questions::more_for(prompt_target().as_deref());
		}
		Act::InApp => match questions::pass_for(prompt_target().as_deref()) {
			Some(id) => open_asker(instance, id).await,
			None => focus_claude(instance).await,
		},
		Act::Unqueue => {
			if let Some(s) = selected {
				ok(followup::cancel(&s.id)).await;
				redraw().await;
			}
		}
		Act::TourGo(_) => tour_next(instance, &sessions).await,
		Act::TourEnd => {
			away::end();
			redraw().await;
		}
		// fork: project view keys run through run_project_act.
		Act::Chat | Act::Folder | Act::Reply | Act::Resolve | Act::Ping | Act::Blank => {}
	}
}

/// Welcome back: open the next session on the tour (marking a finished one seen).
async fn tour_next(instance: &Instance, sessions: &[sessions::Session]) {
	match away::advance(sessions, Instant::now()) {
		Some(id) => {
			nav_follow(sessions, Some(&id));
			pick(Some(id.clone()));
			STORE.lock().unwrap().acknowledge(&id);
			open_session(instance, id).await;
			spawn_redraw();
		}
		None => redraw().await,
	}
}

/// Home page top row: the most urgent sessions (or a takeover strip). Press = pick and open it.
struct HomeSlotAction;
#[async_trait]
impl Action for HomeSlotAction {
	const UUID: ActionUuid = HOME_SLOT;
	type Settings = NoSettings;

	async fn will_appear(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// Forget what we last drew: after a profile switch the key may show its default icon.
		SENT.lock().await.remove(&instance.instance_id);
		redraw().await;
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		SENT.lock().await.remove(&instance.instance_id);
		redraw().await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		touched();
		// fork: a deck page shows: its top-row key.
		if pages::SHOWN.load(Ordering::Relaxed) {
			let index = keys_by_device(HOME_SLOT)
				.await
				.iter()
				.find_map(|keys| {
					keys.iter()
						.position(|k| k.instance_id == instance.instance_id)
				})
				.unwrap_or(0);
			page_press(instance, pages::key_up(index, Instant::now()), Some(index)).await;
			return Ok(());
		}
		let shown = HOME_SLOTS
			.lock()
			.unwrap()
			.get(&instance.instance_id)
			.cloned();
		match shown {
			// fork: drill-down. A project: pick it. The framed session: back up. Another session: pick it.
			Some(Some(cell)) => {
				let sessions = STORE.lock().unwrap().sessions().to_vec();
				let groups = nav_groups(&sessions);
				match cell {
					nav::Cell::Group { index, .. } => {
						NAV.lock().unwrap().pick_group(&groups, index)
					}
					// Inside a session, its own key goes back to the project view.
					nav::Cell::Item {
						item: nav::Item::Session(_),
						framed: true,
					} if NAV.lock().unwrap().level == nav::Level::Session => NAV.lock().unwrap().back(),
					// Any other session: go into it, in the app too (cursor in the prompt box).
					nav::Cell::Item {
						item: nav::Item::Session(id),
						..
					} => {
						go_into(instance, id).await;
						return Ok(());
					}
					nav::Cell::Item {
						item: nav::Item::Thread(key),
						..
					} => {
						NAV.lock()
							.unwrap()
							.frame(&groups, &nav::Item::Thread(key.clone()));
						redraw().await;
						thread_keys::open_key(instance, &key).await;
					}
					nav::Cell::Empty => {
						if !HOOKS_INSTALLED.load(Ordering::Relaxed) {
							let _ = instance.show_alert().await;
						}
						return Ok(());
					}
				}
				redraw().await;
			}
			// The strip: a message clears; a prompt or question opens its session.
			Some(None) => {
				if deck::dismiss() {
					return Ok(());
				}
				let sessions = STORE.lock().unwrap().sessions().to_vec();
				match current_takeover(&sessions).0 {
					home::Takeover::Approval { session, .. } => {
						open_session(instance, session).await
					}
					// Quick wins: Claude's question → answer it in the app instead.
					home::Takeover::Choice { .. } => {
						match questions::pass_for(prompt_target().as_deref()) {
							Some(id) => open_asker(instance, id).await,
							None => focus_claude(instance).await,
						}
					}
					home::Takeover::Welcome(_) => tour_next(instance, &sessions).await,
					_ => focus_claude(instance).await,
				}
			}
			None => {
				if !HOOKS_INSTALLED.load(Ordering::Relaxed) {
					let _ = instance.show_alert().await;
				}
			}
		}
		Ok(())
	}
}

/// Home page action row, key K: the right thing to do next for the selected session.
struct HomeActAction<const K: u8>;
#[async_trait]
impl<const K: u8> Action for HomeActAction<K> {
	const UUID: ActionUuid = match K {
		0 => HOME_ACT_1,
		1 => HOME_ACT_2,
		_ => HOME_ACT_3,
	};
	type Settings = NoSettings;

	async fn will_appear(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// Forget what we last drew: after a profile switch the key may show its default icon.
		SENT.lock().await.remove(&instance.instance_id);
		redraw().await;
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		SENT.lock().await.remove(&instance.instance_id);
		redraw().await;
		Ok(())
	}

	async fn key_down(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// fork: deck pages time holds (Media: hold the output key = mute speakers).
		if pages::SHOWN.load(Ordering::Relaxed) {
			pages::key_down(3 + K as usize, Instant::now());
		}
		Ok(())
	}

	// On release, like Who Needs Me: a page switch mustn't hand this press's key-up to a new key.
	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		// fork: a deck page shows: its bottom-row key.
		if pages::SHOWN.load(Ordering::Relaxed) {
			touched();
			page_press(
				instance,
				pages::key_up(3 + K as usize, Instant::now()),
				Some(3 + K as usize),
			)
			.await;
			return Ok(());
		}
		if dismiss_hud() {
			redraw().await;
			return Ok(());
		}
		touched();
		// fork: projects level: the bottom row holds the picked project's sessions; press = drill in.
		let cell = NAV_BOTTOM
			.lock()
			.unwrap()
			.as_ref()
			.and_then(|cells| cells.get(K as usize).cloned());
		if let Some(cell) = cell {
			match cell {
				nav::Cell::Item {
					item: nav::Item::Session(id),
					..
				} => go_into(instance, id).await,
				nav::Cell::Item {
					item: nav::Item::Thread(key),
					..
				} => thread_keys::open_key(instance, &key).await,
				_ => {}
			}
			return Ok(());
		}
		// fork: project view: Chat / contextual / Resolve act on the framed item.
		let row = PROJECT_ROW.lock().unwrap().clone();
		if let Some(row) = row {
			let act = row.acts[K as usize].clone();
			run_project_act(instance, act, row).await;
			return Ok(());
		}
		let act = HOME_ACTS
			.lock()
			.unwrap()
			.as_ref()
			.map(|a| a[K as usize].clone());
		if let Some(act) = act {
			run_act(instance, act).await;
		}
		Ok(())
	}
}

/// Round button Home: back to the "AI Dock" page; on it, let go of your pick and clear messages.
struct HomeButtonAction;
#[async_trait]
impl Action for HomeButtonAction {
	const UUID: ActionUuid = HOME_BUTTON;
	type Settings = NoSettings;

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		touched();
		let here = menu::profile_of(&instance.instance_id, &instance.device_id);
		if here.as_deref() == Some(home::PROFILE) {
			*SELECTED.lock().unwrap() = None;
			*NAV.lock().unwrap() = nav::Nav::default();
			deck::dismiss();
			redraw().await;
		} else {
			RETURN_TO.lock().unwrap().remove(&instance.device_id);
			switch_profile(&instance.device_id, home::PROFILE).await;
		}
		Ok(())
	}

	async fn dial_up(&self, instance: &Instance, s: &Self::Settings) -> OpenActionResult<()> {
		self.key_up(instance, s).await
	}
}

/// Round button Next: select the next session that needs you.
struct NextButtonAction;
#[async_trait]
impl Action for NextButtonAction {
	const UUID: ActionUuid = NEXT_BUTTON;
	type Settings = NoSettings;

	async fn key_down(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		touched();
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		let current = home_selected(&sessions).map(|s| s.id);
		let next = home::next_after(&sessions, current.as_deref());
		nav_follow(&sessions, next.as_deref());
		pick(next);
		redraw().await;
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, s: &Self::Settings) -> OpenActionResult<()> {
		self.key_down(instance, s).await
	}
}

/// Round button Stop: interrupt the selected session (opens it and presses Esc), from any page.
struct StopSelectedAction;
#[async_trait]
impl Action for StopSelectedAction {
	const UUID: ActionUuid = STOP_SELECTED;
	type Settings = NoSettings;

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		let name = home_selected(&sessions).map(|s| s.name());
		in_selected(instance, system::Shortcut::Stop).await;
		show_hud(home::Hud::new(
			"Stop",
			name.unwrap_or_else(|| "Claude".to_owned()),
		));
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, s: &Self::Settings) -> OpenActionResult<()> {
		self.key_down(instance, s).await
	}
}

/// fork: left knob (was Steer, permission mode). Turn = next/previous project on the home page's
/// drill-down; press = back up one level.
struct SteerAction;
#[async_trait]
impl Action for SteerAction {
	const UUID: ActionUuid = STEER;
	type Settings = NoSettings;

	async fn dial_rotate(
		&self,
		_: &Instance,
		_: &Self::Settings,
		ticks: i16,
		_: bool,
	) -> OpenActionResult<()> {
		touched();
		if talk::cancel_pending() {
			redraw().await;
			return Ok(());
		}
		// fork: on a deck page the left knob only goes home (press).
		if pages::SHOWN.load(Ordering::Relaxed) {
			return Ok(());
		}
		let sessions = STORE.lock().unwrap().sessions().to_vec();
		let groups = nav_groups(&sessions);
		NAV.lock().unwrap().turn_groups(&groups, ticks as i64);
		// fork: the projects row shows a moment (framed, with badges), then the project view.
		let until = Instant::now() + nav::PEEK;
		*PEEK_UNTIL.lock().unwrap() = Some(until);
		if let Some(rt) = RUNTIME.get() {
			rt.spawn(async move {
				tokio::time::sleep(nav::PEEK + Duration::from_millis(30)).await;
				if *PEEK_UNTIL.lock().unwrap() == Some(until) {
					redraw().await;
				}
			});
		}
		redraw().await;
		Ok(())
	}

	async fn dial_down(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		touched();
		*PEEK_UNTIL.lock().unwrap() = None;
		// fork: left knob press = back to AI Dock from a deck page.
		if pages::go_home() {
			redraw().await;
			return Ok(());
		}
		NAV.lock().unwrap().back();
		redraw().await;
		Ok(())
	}
}

/// Launchpad: one recent project per key. Press = new session there, back to home.
struct LaunchItemAction;
#[async_trait]
impl Action for LaunchItemAction {
	const UUID: ActionUuid = LAUNCH_ITEM;
	type Settings = NoSettings;

	async fn will_appear(&self, _: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		if PROJECTS.lock().unwrap().is_empty() {
			let projects = tokio::task::spawn_blocking(desktop::recent_projects)
				.await
				.unwrap_or_default();
			*PROJECTS.lock().unwrap() = projects;
		}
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

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let folder = {
			let groups = keys_by_device(LAUNCH_ITEM).await;
			let projects = PROJECTS.lock().unwrap().clone();
			groups.iter().find_map(|keys| {
				let slot = keys
					.iter()
					.position(|i| i.instance_id == instance.instance_id)?;
				let (page, _) = menu_page(projects.len(), keys.len());
				projects.get(page * keys.len() + slot).cloned()
			})
		};
		let Some(folder) = folder else {
			return Ok(());
		};
		close_menu(&instance.device_id).await;
		if let Err(error) = open_url(desktop::new_session_url(&folder, "")).await {
			log::warn!("open_url failed: {error}");
		}
		let _ = tokio::task::spawn_blocking(system::focus_claude).await;
		Ok(())
	}
}

/// fork: global events: the plugin's global settings carry project icon overrides.
struct GlobalHandler;
#[async_trait]
impl global_events::GlobalEventHandler for GlobalHandler {
	async fn plugin_ready(&self) -> OpenActionResult<()> {
		get_global_settings().await
	}

	async fn did_receive_global_settings(
		&self,
		event: global_events::DidReceiveGlobalSettingsEvent,
	) -> OpenActionResult<()> {
		icons::set_overrides(&event.payload.settings);
		pages::set_off(&event.payload.settings); // fork
		spawn_redraw();
		Ok(())
	}
}

/// Quick wins tick: how often presence and working-tile timers are checked.
const QUICK_TICK: Duration = Duration::from_secs(5);

/// A turn ended: count its tokens for the tile, and send a queued follow-up.
fn on_turn_end(event: &sessions::HookEvent, after: Option<sessions::State>) {
	if !matches!(event.hook_event_name.as_str(), "Stop" | "StopFailure") {
		return;
	}
	if let Some(path) = event.transcript_path.clone().filter(|p| !p.is_empty()) {
		let id = event.session_id.clone();
		std::thread::spawn(move || {
			// Let Claude finish writing the transcript.
			std::thread::sleep(Duration::from_millis(1500));
			let Some(tail) = turns::read_tail(&path) else {
				return;
			};
			let tokens = turns::last_turn_tokens(&tail);
			let reply = turns::last_reply(&tail);
			let mut store = STORE.lock().unwrap();
			store.set_reply(&id, reply);
			if tokens.is_some() && store.set_turn_tokens(&id, tokens) {
				drop(store);
				spawn_redraw();
			}
		});
	}
	if followup::ready(after)
		&& followup::queued_for(&event.session_id).is_some()
		&& let Some(rt) = RUNTIME.get()
	{
		rt.spawn(deliver_followup(event.session_id.clone()));
	}
}

async fn quick_tick() {
	let now = Instant::now();
	let working = {
		let mut store = STORE.lock().unwrap();
		store.tick(now);
		store
			.sessions()
			.iter()
			.any(|s| s.state == sessions::State::Working)
	};
	// fork: a waiting prompt shows by itself once the deck sits idle (nav::JUMP_IDLE).
	let mut redraw_now = working
		|| permissions::oldest_detail_for(None).is_some()
		|| questions::current_for(None).is_some();
	// Away = no keyboard/mouse and no deck input. Off where idle time isn't known.
	if let Some(pc_idle) = system::idle_time() {
		let deck_idle = LAST_DECK_INPUT
			.lock()
			.unwrap()
			.map_or(Duration::MAX, |t| now.saturating_duration_since(t));
		let idle = pc_idle.min(deck_idle);
		let back = PRESENCE.lock().unwrap().observe(idle, now);
		if let Some(away_for) = back
			&& HOME_VISIBLE.load(Ordering::Relaxed)
		{
			let sessions = STORE.lock().unwrap().sessions().to_vec();
			let attention = sessions::needing_attention(&sessions);
			if away::start(&attention, away_for, now) {
				log::info!("welcome back after {} min", away_for.as_secs() / 60);
				redraw_now = true;
			}
		}
	}
	if redraw_now {
		redraw().await;
	}
}

/// Hook event arrived: notify if a session just started needing you or finished, as the
/// notification settings say (sound, key flash / badge / strip).
fn notify_session(
	event: &sessions::HookEvent,
	before: Option<sessions::State>,
	after: Option<sessions::State>,
) {
	use notify::{Event, Style, Target};
	let target = Target::Session(event.session_id.clone());
	if before == after {
		return;
	}
	// It moved on: its old mark goes.
	notify::clear(&target);
	let kind = if home::should_chime(before, after, None, Instant::now(), Duration::ZERO) {
		Event::SessionWaiting
	} else if after == Some(sessions::State::Done) {
		Event::SessionDone
	} else {
		return;
	};
	let settings = notify::get();
	let project = sessions::project_name(&event.cwd);
	let focused = settings.quiet_when_focused && system::claude_focused();
	let decision = notify::decide(&settings, kind, &project, focused);
	match decision.show {
		Some(Style::Strip) => {
			let name = STORE
				.lock()
				.unwrap()
				.sessions()
				.iter()
				.find(|s| s.id == event.session_id)
				.map(sessions::Session::name)
				.unwrap_or(project);
			let what = if kind == Event::SessionWaiting {
				"needs you"
			} else {
				"finished"
			};
			deck::notify_for(&format!("{name} {what}"), settings.duration());
		}
		Some(style) => notify::raise(target, style),
		None => {}
	}
	if decision.sound {
		notify::sound();
	}
}

/// Notification marks or mode changed: redraw everything that can carry them.
fn notify_changed() {
	spawn_redraw();
	if let Some(rt) = RUNTIME.get() {
		rt.spawn(async {
			thread_keys::redraw().await;
			notify_key::redraw().await;
		});
	}
}

/// `GET /claude/notify`: the settings and the project names seen (sessions and replies).
fn on_notify() -> String {
	let mut projects: Vec<String> = STORE
		.lock()
		.unwrap()
		.sessions()
		.iter()
		.map(|s| sessions::project_name(&s.cwd))
		.chain(thread_keys::project_names())
		.chain(notify::get().muted_projects)
		.collect();
	projects.sort_by_key(|p| p.to_lowercase());
	projects.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
	notify::json(projects)
}

/// `aideck-claude.exe install-hooks | uninstall-hooks | hooks-status`: same installer as the
/// Session key's buttons, for scripts and debugging. Returns None when not a CLI call.
fn cli(args: &[String]) -> Option<i32> {
	let command = args.get(1)?.as_str();
	if command == "usage" {
		// Same JSON as GET /claude/usage, straight from the logs.
		let started = Instant::now();
		println!("{}", usage_json());
		eprintln!("read in {} ms", started.elapsed().as_millis());
		return Some(0);
	}
	// fork: deck pages: poll each page once and print (and optionally draw) what it shows.
	if command == "pages" {
		// `pages press <playpause|next|output|speakers|mic|taskmgr|window N>`: run one page press.
		if args.get(2).map(String::as_str) == Some("press") {
			let Some(press) =
				pages::parse_press(args.get(3).map_or("", String::as_str), args.get(4))
			else {
				eprintln!(
					"usage: pages press <playpause|next|output|speakers|mic|taskmgr|window N>"
				);
				return Some(2);
			};
			return Some(match pages::run(press) {
				Ok(()) => {
					println!("{press:?}: ok");
					0
				}
				Err(error) => {
					eprintln!("{press:?}: {error}");
					1
				}
			});
		}
		return Some(pages::cli(args.get(2).map(String::as_str)));
	}
	// fork: put the cursor in the Claude app's prompt box (what a session key press does).
	if command == "focus-prompt" {
		return Some(match system::focus_prompt() {
			Ok(()) => 0,
			Err(error) => {
				eprintln!("{error:#}");
				1
			}
		});
	}
	if !matches!(
		command,
		"install-hooks" | "uninstall-hooks" | "hooks-status" | "install-mcp" | "uninstall-mcp"
	) {
		return None;
	}
	if let Some(install) = match command {
		"install-mcp" => Some(true),
		"uninstall-mcp" => Some(false),
		_ => None,
	} {
		let Some(path) = hooks::user_config_path() else {
			eprintln!("can't find ~/.claude.json");
			return Some(1);
		};
		let result = if install {
			hooks::install_mcp(&path)
		} else {
			hooks::uninstall_mcp(&path)
		};
		return Some(match result {
			Ok(o) => {
				println!(
					"{}: changed: {}, mcp installed: {}",
					path.display(),
					o.changed,
					hooks::mcp_installed_at(&path)
				);
				0
			}
			Err(error) => {
				eprintln!("{error:#}");
				1
			}
		});
	}
	let Some(path) = hooks::settings_path() else {
		eprintln!("can't find your home folder");
		return Some(1);
	};
	let result = match command {
		"install-hooks" => hooks::install(&path).map(Some),
		"uninstall-hooks" => hooks::uninstall(&path).map(Some),
		_ => Ok(None),
	};
	match result {
		Ok(outcome) => {
			if let Some(o) = outcome {
				println!("changed: {}", o.changed);
				if let Some(b) = o.backup {
					println!("backup: {}", b.display());
				}
			}
			println!(
				"{}: hooks installed: {}",
				path.display(),
				hooks::installed_at(&path)
			);
			Some(0)
		}
		Err(error) => {
			eprintln!("{error:#}");
			Some(1)
		}
	}
}

#[tokio::main]
async fn main() -> OpenActionResult<()> {
	let args: Vec<String> = std::env::args().collect();
	if args.get(1).is_some_and(|a| a == "threads") {
		std::process::exit(thread_keys::cli_dump());
	}
	if let Some(code) = cli(&args) {
		std::process::exit(code);
	}
	{
		use simplelog::*;
		if let Err(error) = TermLogger::init(
			LevelFilter::Info,
			Config::default(),
			TerminalMode::Stdout,
			ColorChoice::Never,
		) {
			eprintln!("Logger initialization failed: {}", error);
		}
	}
	let _ = RUNTIME.set(tokio::runtime::Handle::current());
	talk::init_token();
	// Hooks from an older plugin version (missing newer events): bring them up to date.
	if let Some(path) = hooks::settings_path()
		&& hooks::partly_installed_at(&path)
		&& let Err(error) = hooks::install(&path)
	{
		log::warn!("updating hooks failed: {error:#}");
	}
	refresh_hooks_installed();
	// fork: sessions resolved from the deck stay off it (until prompted again).
	STORE.lock().unwrap().set_resolved(resolved::load());
	// Sessions that were live before this start: back on the board from their transcripts.
	std::thread::spawn(|| {
		let restored = restore::scan();
		let now = Instant::now();
		let changed = {
			let mut store = STORE.lock().unwrap();
			restored
				.into_iter()
				.fold(false, |any, r| store.restore(r, now) | any)
		};
		if changed {
			spawn_redraw();
		}
	});

	server::spawn(server::Handlers {
		on_event: Box::new(|event| {
			if permissions::releases(&event.hook_event_name) {
				permissions::release_session(&event.session_id);
				questions::release_session(&event.session_id);
			}
			let (changed, before, after) = {
				let mut store = STORE.lock().unwrap();
				let before = store.state_of(&event.session_id);
				let changed = store.apply(&event, Instant::now());
				let after = store.state_of(&event.session_id);
				let session = store.sessions().iter().find(|s| s.id == event.session_id);
				feed::record_event(&event, before, after, session);
				(changed, before, after)
			};
			notify_session(&event, before, after);
			on_turn_end(&event, after);
			if changed {
				refresh_titles(false);
				spawn_redraw();
			}
			// Runs on its own server thread, so holding it doesn't block other hooks.
			if event.hook_event_name == "PermissionRequest" {
				permissions::wait(&event)
			} else {
				"{}".to_owned()
			}
		}),
		status: Box::new(|| {
			serde_json::to_string(STORE.lock().unwrap().sessions()).unwrap_or_default()
		}),
		mcp: Box::new(|body| mcp::handle(body, &run_deck_call)),
		talk: Box::new(on_talk),
		feed: Box::new(on_feed),
		act: Box::new(on_act),
		notify: Box::new(on_notify),
		usage: Box::new(usage_json),
		// Runs on its own server thread, held while the deck shows the question.
		ask: Box::new(|event| questions::wait(&event, questions::WAIT)),
	});

	tokio::spawn(async {
		let mut tick = tokio::time::interval(Duration::from_secs(60));
		loop {
			tick.tick().await;
			STORE.lock().unwrap().expire(Instant::now());
			{
				let store = STORE.lock().unwrap();
				followup::retain(&|id| store.state_of(id).is_some());
			}
			refresh_titles(true);
			refresh_hooks_installed();
			redraw().await;
		}
	});

	tokio::spawn(async {
		// Live usage: only new log bytes are read each time, so this is cheap.
		let mut tick = tokio::time::interval(Duration::from_secs(20));
		loop {
			tick.tick().await;
			redraw_usage().await;
		}
	});

	tokio::spawn(async {
		let mut tick = tokio::time::interval(Duration::from_millis(1200));
		loop {
			tick.tick().await;
			breathe().await;
		}
	});

	// fork: deck pages: poll the page that shows (only that one), about once a second.
	tokio::spawn(async {
		let mut tick = tokio::time::interval(Duration::from_secs(1));
		loop {
			tick.tick().await;
			page_tick().await;
		}
	});

	// fork: project icon overrides live in the plugin's global settings.
	global_events::set_global_event_handler(&GlobalHandler);
	let _ = permissions::ON_CHANGE.set(spawn_redraw);
	let _ = deck::ON_CHANGE.set(spawn_redraw);
	let _ = notify::ON_CHANGE.set(notify_changed);
	thread_keys::spawn();
	let _ = questions::ON_CHANGE.set(spawn_redraw);

	// Quick wins: presence (welcome back) and the time on working tiles.
	tokio::spawn(async {
		let mut tick = tokio::time::interval(QUICK_TICK);
		loop {
			tick.tick().await;
			quick_tick().await;
		}
	});
	register_action(SessionAction).await;
	register_action(notify_key::NotifyKeyAction).await;
	register_action(NeedsAction).await;
	register_action(ShortcutAction::<0>).await;
	register_action(ShortcutAction::<1>).await;
	register_action(ShortcutAction::<2>).await;
	register_action(ShortcutAction::<3>).await;
	register_action(ShortcutAction::<4>).await;
	register_action(DecisionAction::<0>).await;
	register_action(DecisionAction::<1>).await;
	register_action(DecisionAction::<2>).await;
	register_action(ScrollAction).await;
	register_action(TitleLineAction).await;
	register_action(SendTextAction).await;
	register_action(LaunchAction).await;
	register_action(UsageAction).await;
	register_action(MenuItemAction).await;
	register_action(MenuNavAction::<0>).await;
	register_action(MenuNavAction::<1>).await;
	register_action(MenuNavAction::<2>).await;
	register_action(MenuKnobAction).await;
	register_action(AnswerAction::<0>).await;
	register_action(AnswerAction::<1>).await;
	register_action(AnswerAction::<2>).await;
	register_action(HomeSlotAction).await;
	register_action(HomeActAction::<0>).await;
	register_action(HomeActAction::<1>).await;
	register_action(HomeActAction::<2>).await;
	register_action(HomeButtonAction).await;
	register_action(NextButtonAction).await;
	register_action(StopSelectedAction).await;
	register_action(SteerAction).await;
	register_action(LaunchItemAction).await;
	register_action(FocusAction).await;
	register_action(AudioAction::<false>).await;
	register_action(AudioAction::<true>).await;
	register_action(thread_keys::ThreadAction).await;
	register_action(thread_keys::ThreadsAction).await;

	run(args).await
}

// ---------------------------------------------------------------------------------------------
// fork: deck pages (PC stats, Media, Windows) and the right-knob switcher. See pages/mod.rs.

/// Draw the current page on the AI Dock keys (top row = `banner` while it shows).
async fn redraw_page(banner: Option<Vec<String>>, sent: &mut HashMap<String, String>) {
	pages::SHOWN.store(true, Ordering::Relaxed);
	let hud = current_hud().map(|h| render_home::hud(&h, 3));
	let mut images = pages::images(pages::current(), Instant::now(), hud);
	if let Some(banner) = banner {
		images.splice(0..3, banner);
	}
	let mut slot_map = HashMap::new();
	for keys in keys_by_device(HOME_SLOT).await {
		for (instance, image) in keys.iter().zip(&images[..3]) {
			slot_map.insert(instance.instance_id.clone(), None);
			put(instance, image.clone(), sent).await;
		}
	}
	*HOME_SLOTS.lock().unwrap() = slot_map;
	for (k, uuid) in [HOME_ACT_1, HOME_ACT_2, HOME_ACT_3].into_iter().enumerate() {
		for instance in visible_instances(uuid).await {
			put(&instance, images[3 + k].clone(), sent).await;
		}
	}
}

/// A key or big-knob press on a page.
/// `index`: the key pressed (0..6), where a failure note shows; None (big knob) = the middle
/// bottom key.
async fn page_press(instance: &Instance, press: pages::Press, index: Option<usize>) {
	if press == pages::Press::Nothing {
		return;
	}
	// fork: every page press is logged, so "the key does nothing" can be told apart from "the
	// press never arrived".
	log::info!("pages: {:?} {press:?}", pages::visible());
	match tokio::task::spawn_blocking(move || pages::run(press)).await {
		Ok(Err(error)) => {
			log::warn!("pages: {press:?}: {error}");
			let _ = instance.show_alert().await;
			pages::fail_note(
				index.unwrap_or(4),
				&pages::short_error(press, &error),
				Instant::now(),
			);
			redraw_after(pages::NOTE);
		}
		Err(error) => log::error!("pages: task failed: {error}"),
		Ok(Ok(())) => {}
	}
	redraw().await;
}

/// Redraw once more after `delay` (an overlay, banner or page mode ends).
fn redraw_after(delay: Duration) {
	if let Some(rt) = RUNTIME.get() {
		rt.spawn(async move {
			tokio::time::sleep(delay + Duration::from_millis(40)).await;
			pages::expire(Instant::now());
			redraw().await;
		});
	}
}

/// Right knob changed the page or page mode: show it now, fetch its data, and redraw when the
/// banner and page mode end.
async fn page_changed() {
	redraw().await;
	let page = pages::current();
	let _ = tokio::task::spawn_blocking(move || pages::poll(page)).await;
	redraw().await;
	redraw_after(pages::BANNER);
	redraw_after(pages::MODE_TIMEOUT);
}

/// Once a second: end page mode on time out, poll the page that shows.
async fn page_tick() {
	if pages::expire(Instant::now()) {
		redraw().await;
	}
	let page = if HOME_VISIBLE.load(Ordering::Relaxed) {
		pages::visible()
	} else {
		pages::Page::AiDock
	};
	let _ = tokio::task::spawn_blocking(move || pages::poll(page)).await;
	if page != pages::Page::AiDock {
		redraw().await;
	}
}
