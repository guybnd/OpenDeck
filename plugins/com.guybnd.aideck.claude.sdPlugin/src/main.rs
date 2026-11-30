//! AI Dock: Claude Code on the deck. Session status keys fed by Claude Code hooks, a knob to
//! scroll sessions, speaker/mic knobs, and a key to bring the Claude desktop app forward.

mod desktop;
mod hooks;
mod permissions;
mod render;
mod server;
mod sessions;
mod system;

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

/// Volume change per knob tick.
const VOLUME_STEP: f32 = 0.02;

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);
/// How many sessions the session keys are scrolled by (big knob).
static OFFSET: AtomicUsize = AtomicUsize::new(0);
static HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
/// Last image sent per instance, so we only send changes.
static SENT: LazyLock<tokio::sync::Mutex<HashMap<String, String>>> =
	LazyLock::new(Default::default);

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
	clamp_offset(
		sessions.len(),
		groups.iter().map(Vec::len).max().unwrap_or(0),
	);
	let offset = OFFSET.load(Ordering::Relaxed);
	let hooks = HOOKS_INSTALLED.load(Ordering::Relaxed);
	let mut sent = SENT.lock().await;
	for keys in groups {
		for (i, instance) in keys.iter().enumerate() {
			let image = match sessions.get(offset + i) {
				Some(session) => {
					render::session_key(session, permissions::pending_for(&session.id).as_deref())
				}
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
	permissions::KEYS_VISIBLE.store(any, Ordering::Relaxed);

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
}

/// Successive "who needs me" presses walk through everyone who's waiting.
static NEEDS_CURSOR: AtomicUsize = AtomicUsize::new(0);

fn spawn_redraw() {
	if let Some(rt) = RUNTIME.get() {
		rt.spawn(redraw());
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

/// Open this exact session in the Claude desktop app if it knows it, else just bring the app forward.
async fn open_session(instance: &Instance, cli_id: String) {
	let local = tokio::task::spawn_blocking(move || desktop::desktop_session(&cli_id))
		.await
		.ok()
		.flatten();
	match local {
		Some(local) => {
			if let Err(error) = open_url(desktop::continue_url(&local)).await {
				log::warn!("open_url failed: {error}");
			}
			// The link only switches the app's view; still raise the window.
			let _ = tokio::task::spawn_blocking(system::focus_claude).await;
		}
		None => focus_claude(instance).await,
	}
}

#[derive(Serialize, Deserialize, Default)]
struct NoSettings {}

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

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let target = {
			let store = STORE.lock().unwrap();
			let list = sessions::needing_attention(store.sessions());
			if list.is_empty() {
				None
			} else {
				let i = NEEDS_CURSOR.fetch_add(1, Ordering::Relaxed) % list.len();
				Some(list[i].id.clone())
			}
		};
		match target {
			Some(id) => {
				if STORE.lock().unwrap().acknowledge(&id) {
					redraw().await;
				}
				open_session(instance, id).await;
			}
			None => focus_claude(instance).await,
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
			if STORE.lock().unwrap().acknowledge(&id) {
				redraw().await;
			}
			open_session(instance, id).await;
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
			_ => Ok(None),
		};
		refresh_hooks_installed();
		redraw().await;
		let mut reply = json!({
			"installed": HOOKS_INSTALLED.load(Ordering::Relaxed),
			"path": path.display().to_string(),
			"sessions": STORE.lock().unwrap().sessions().len(),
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
		let current = OFFSET.load(Ordering::Relaxed) as i64;
		OFFSET.store((current + ticks as i64).max(0) as usize, Ordering::Relaxed);
		redraw().await;
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		focus_claude(instance).await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		focus_claude(instance).await;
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
		audio(instance, move || {
			system::change_volume(Self::endpoint(), ticks, VOLUME_STEP)
		})
		.await;
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		audio(instance, || system::toggle_mute(Self::endpoint())).await;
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

/// `aideck-claude.exe install-hooks | uninstall-hooks | hooks-status`: same installer as the
/// Session key's buttons, for scripts and debugging. Returns None when not a CLI call.
fn cli(args: &[String]) -> Option<i32> {
	let command = args.get(1)?.as_str();
	if !matches!(
		command,
		"install-hooks" | "uninstall-hooks" | "hooks-status"
	) {
		return None;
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
	// Hooks from an older plugin version (missing newer events): bring them up to date.
	if let Some(path) = hooks::settings_path()
		&& hooks::partly_installed_at(&path)
		&& let Err(error) = hooks::install(&path)
	{
		log::warn!("updating hooks failed: {error:#}");
	}
	refresh_hooks_installed();

	server::spawn(
		|event| {
			if permissions::releases(&event.hook_event_name) {
				permissions::release_session(&event.session_id);
			}
			let changed = STORE.lock().unwrap().apply(&event, Instant::now());
			if changed {
				spawn_redraw();
			}
			// Runs on its own server thread, so holding it doesn't block other hooks.
			if event.hook_event_name == "PermissionRequest" {
				permissions::wait(&event)
			} else {
				"{}".to_owned()
			}
		},
		|| serde_json::to_string(STORE.lock().unwrap().sessions()).unwrap_or_default(),
	);

	tokio::spawn(async {
		let mut tick = tokio::time::interval(Duration::from_secs(60));
		loop {
			tick.tick().await;
			STORE.lock().unwrap().expire(Instant::now());
			refresh_hooks_installed();
			redraw().await;
		}
	});

	let _ = permissions::ON_CHANGE.set(spawn_redraw);
	register_action(SessionAction).await;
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
	register_action(FocusAction).await;
	register_action(AudioAction::<false>).await;
	register_action(AudioAction::<true>).await;

	run(args).await
}
