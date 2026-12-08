//! AI Dock push-to-talk: hold a key (or knob) to talk, release to type what you said into the
//! focused window. Speech-to-text runs locally with whisper.cpp; the model is only downloaded
//! when you press Download in the key's settings.

mod audio;
mod deck;
mod model;
mod send;
mod speech;
mod transcribe;
mod typing;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use openaction::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

const PTT: &str = "com.guybnd.aideck.whisper.ptt";
const SEND: &str = "com.guybnd.aideck.whisper.send";

/// Extra recording after the key is released.
const TAIL: std::time::Duration = std::time::Duration::from_millis(300);

static RECORDER: OnceLock<audio::Recorder> = OnceLock::new();
/// Instance currently recording, if any (one microphone, one recording).
static RECORDING: Mutex<Option<String>> = Mutex::new(None);
/// The Claude plugin took this recording (deck UX v2 talk); it gets the text instead of us typing.
static TO_CLAUDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// This recording types into the focused window; the deck shows its progress (recording,
/// transcribing, the text) on the home page.
static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// What the last push-to-talk did (for the Send / Redo button).
static LAST: Mutex<Option<send::Last<Settings>>> = Mutex::new(None);
/// Bumped on every Send / Redo press, so a hold timer knows it's still the same press.
/// Settings of the recording a held Send / Redo started (its release finishes it).
static LAST_REDO_SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
static PRESS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Idle unload timeout in minutes (0 = never). Keys can differ: the key last pressed (or whose
/// settings were last edited) wins, since that's the setting the user is acting on right now.
static IDLE_MINUTES: std::sync::atomic::AtomicU32 =
	std::sync::atomic::AtomicU32::new(transcribe::DEFAULT_IDLE_MINUTES);
/// How often the idle unload checks.
const IDLE_CHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// Background: free the model once it has been idle past the timeout. Never during a recording
/// (RECORDING) or a load/transcription (they hold the model's lock). The next press loads it
/// again while you talk (start() -> preload), so the reload is hidden behind speech.
fn spawn_idle_unload() {
	tokio::spawn(async {
		loop {
			tokio::time::sleep(IDLE_CHECK).await;
			let minutes = IDLE_MINUTES.load(std::sync::atomic::Ordering::Relaxed);
			let recording = RECORDING.lock().unwrap().is_some();
			let unloaded = tokio::task::spawn_blocking(move || {
				transcribe::unload_if_idle(transcribe::idle_timeout(minutes), recording)
			})
			.await;
			if let Ok(Some((id, idle))) = unloaded {
				log::info!(
					"push-to-talk: unloaded {id} after {} min idle",
					idle.as_secs() / 60
				);
			}
		}
	});
}
static DOWNLOADS: LazyLock<Mutex<HashMap<&'static str, Download>>> =
	LazyLock::new(Default::default);

#[derive(Clone, Default, Serialize)]
struct Download {
	running: bool,
	done: u64,
	total: Option<u64>,
	error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
	model: String,
	/// Press Enter after typing (sends the prompt straight away).
	enter: bool,
	/// Extra words to recognise (names, project terms), comma or line separated.
	words: String,
	/// The user chose the model in the settings panel. Until then, keys follow the default
	/// (so a better default reaches existing keys without setup).
	picked: bool,
	/// Microphone name; empty = the Windows default input.
	mic: String,
	/// "auto": send to the selected Claude session while the AI Dock home page is showing, else
	/// type into the focused window. "focused": always type into the focused window.
	target: String,
	/// Keep the mic open between presses: the key reacts instantly and the half second before
	/// the press is kept, so the first word isn't lost while the mic wakes up. Windows shows its
	/// microphone-in-use icon while it's open. Audio stays in memory and is only kept on a press.
	keep_mic: bool,
	/// Free the model's GPU memory after this many idle minutes; 0 = never.
	idle_unload: u32,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			model: model::DEFAULT.to_owned(),
			enter: false,
			words: String::new(),
			picked: false,
			mic: String::new(),
			target: "auto".to_owned(),
			keep_mic: true,
			idle_unload: transcribe::DEFAULT_IDLE_MINUTES,
		}
	}
}

/// Open the mic ahead of the first press (when the key keeps it open).
fn warm(settings: &Settings) {
	if settings.keep_mic {
		recorder().warm(&settings.mic);
	}
}

fn recorder() -> &'static audio::Recorder {
	RECORDER.get_or_init(audio::Recorder::spawn)
}

fn data_url(svg: &str) -> String {
	let mut out = String::from("data:image/svg+xml,");
	for b in svg.bytes() {
		match b {
			b'A'..=b'Z'
			| b'a'..=b'z'
			| b'0'..=b'9'
			| b'-'
			| b'_'
			| b'.'
			| b' '
			| b'='
			| b':'
			| b'/'
			| b',' => out.push(b as char),
			_ => out.push_str(&format!("%{b:02X}")),
		}
	}
	out
}

enum Look {
	Idle,
	NoModel,
	Recording,
	Thinking,
}

const PLANE: &str = r##"<path d="M 40 74 L 106 46 L 84 98 L 70 80 Z" fill="#2fcf7f"/><path d="M 70 80 L 106 46" stroke="#0b0d10" stroke-width="4"/>"##;

/// Which key is drawn: the two Talk targets look different so two Talk keys side by side
/// (one typing where you are, one talking to Claude) can be told apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
	/// Talk, types into the focused window.
	Type,
	/// Talk, goes to the selected Claude session.
	Claude,
	/// Send / Redo.
	Send,
}

fn kind(instance: &Instance, settings: &Settings) -> Kind {
	if instance.action_uuid == SEND {
		Kind::Send
	} else if settings.target == "focused" {
		Kind::Type
	} else {
		Kind::Claude
	}
}

/// Key image. Round-safe: everything sits inside the centre circle, because these keys often go
/// on the N3's round buttons, which the editor draws as circles. A redo records through the
/// Talk path, so the Send key keeps its own look when idle.
fn image(look: Look, kind: Kind) -> String {
	let mic = |c: &str| {
		format!(
			r##"<rect x="58" y="26" width="28" height="40" rx="14" fill="{c}"/><path d="M46 54 Q46 80 72 80 Q98 80 98 54 M72 80 V90" stroke="{c}" stroke-width="7" fill="none" stroke-linecap="round"/>"##
		)
	};
	let (bg, glyph, label, label_colour) = match (look, kind) {
		(Look::Idle, Kind::Send) => ("#0b0d10", PLANE.to_owned(), "Send", "#eef0f4"),
		(Look::Idle, Kind::Type) => ("#0b0d10", mic("#eef0f4"), "Type", "#eef0f4"),
		(Look::Idle, Kind::Claude) => ("#0b0d10", mic("#d97757"), "Claude", "#eef0f4"),
		(Look::NoModel, _) => ("#0b0d10", mic("#eef0f4"), "No model", "#ffb02e"),
		(Look::Recording, _) => ("#dc2626", mic("#ffffff"), "REC", "#ffffff"),
		(Look::Thinking, _) => ("#2563eb", mic("#ffffff"), "…", "#ffffff"),
	};
	data_url(&format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="{bg}"/>{glyph}<text x="72" y="120" font-size="22" font-weight="700" fill="{label_colour}" text-anchor="middle" font-family="Segoe UI, sans-serif">{label}</text></svg>"##
	))
}

async fn show(instance: &Instance, settings: &Settings, look: Look) {
	let _ = instance
		.set_image(Some(image(look, kind(instance, settings))), None)
		.await;
}

async fn show_idle(instance: &Instance, settings: &Settings) {
	let present = model::path(model::find(&settings.model)).exists();
	show(
		instance,
		settings,
		if present { Look::Idle } else { Look::NoModel },
	)
	.await;
}

async fn start(instance: &Instance, settings: &Settings) {
	IDLE_MINUTES.store(settings.idle_unload, std::sync::atomic::Ordering::Relaxed);
	transcribe::touch();
	let m = model::find(&settings.model);
	if !model::path(m).exists() {
		log::warn!("push-to-talk: model {} not downloaded", m.id);
		let _ = instance.show_alert().await;
		show(instance, settings, Look::NoModel).await;
		return;
	}
	// Show it's listening straight away, before the mic is (re)opened.
	show(instance, settings, Look::Recording).await;
	let mic = settings.mic.clone();
	match tokio::task::spawn_blocking(move || recorder().start(&mic)).await {
		Ok(Ok(())) => {
			*RECORDING.lock().unwrap() = Some(instance.instance_id.clone());
			let auto = settings.target != "focused";
			// The open mic's name rides along so the deck's live view can say which mic it is.
			let mic = audio::open_mic();
			let took = auto
				&& tokio::task::spawn_blocking({
					let mic = mic.clone();
					move || deck::report("listening", &mic)
				})
				.await
				.unwrap_or(false);
			TO_CLAUDE.store(took, std::sync::atomic::Ordering::Relaxed);
			if !took {
				let _ = tokio::task::spawn_blocking(move || deck::show("listening", &mic)).await;
			}
			SHOWN.store(!took, std::sync::atomic::Ordering::Relaxed);
			spawn_meter(instance.instance_id.clone(), !took);
			// Load the model while you talk, so release is quick.
			if !transcribe::is_loaded(m) {
				tokio::task::spawn_blocking(move || {
					if let Err(error) = transcribe::preload(m) {
						log::error!("push-to-talk: loading model: {error:#}");
					}
				});
			}
		}
		Ok(Err(error)) => {
			log::error!("push-to-talk: can't record: {error:#}");
			let _ = instance.show_alert().await;
			show_idle(instance, settings).await;
		}
		Err(error) => {
			log::error!("push-to-talk: {error}");
			show_idle(instance, settings).await;
		}
	}
}

/// While `id` records, send the mic level to the deck's strip about 8 times a second.
fn spawn_meter(id: String, here: bool) {
	let _ = audio::take_peak();
	tokio::spawn(async move {
		loop {
			tokio::time::sleep(std::time::Duration::from_millis(125)).await;
			if RECORDING.lock().unwrap().as_deref() != Some(id.as_str()) {
				break;
			}
			let level = format!("{:.2}", audio::meter(audio::take_peak()));
			let _ = tokio::task::spawn_blocking(move || deck::level(&level, here)).await;
		}
	});
}

async fn finish(instance: &Instance, settings: &Settings) {
	{
		let mut rec = RECORDING.lock().unwrap();
		if rec.as_deref() != Some(&instance.instance_id) {
			return;
		}
		*rec = None;
	}
	show(instance, settings, Look::Thinking).await;
	let m = model::find(&settings.model);
	let enter = settings.enter;
	let tuning = transcribe::Tuning::with_words(&settings.words);
	let to_claude = TO_CLAUDE.swap(false, std::sync::atomic::Ordering::Relaxed);
	let shown = SHOWN.swap(false, std::sync::atomic::Ordering::Relaxed);
	let kept = settings.clone();
	let keep_mic = settings.keep_mic;
	let result = tokio::task::spawn_blocking(move || -> anyhow::Result<String> {
		// Keep listening briefly after release: the last word often ends right at key-up.
		std::thread::sleep(TAIL);
		let samples = recorder().stop(keep_mic);
		if to_claude {
			deck::report("transcribing", "");
		} else if shown {
			deck::show("transcribing", "");
		}
		let text = match transcribe::transcribe(m, &samples, &tuning) {
			Ok(text) => text,
			Err(error) => {
				if to_claude {
					deck::report("cancel", "");
				} else if shown {
					deck::show("cancel", "");
				}
				return Err(error);
			}
		};
		// The Claude plugin shows it, waits 2 s for a cancel, then sends it to the session.
		let delivered = to_claude && deck::report("text", &text);
		let typed = !text.is_empty() && !delivered;
		if typed {
			let result = typing::type_text(&text, enter);
			if shown {
				deck::show(if result.is_ok() { "text" } else { "cancel" }, &text);
			}
			result?;
		} else if shown {
			deck::show("cancel", "");
		}
		*LAST.lock().unwrap() = Some(send::Last {
			settings: kept,
			typed: if typed && !enter {
				typing::units(&text).len()
			} else {
				0
			},
			to_claude: delivered,
			at: std::time::Instant::now(),
		});
		Ok(text)
	})
	.await;
	match result {
		Ok(Ok(text)) => log::info!("push-to-talk: typed {} chars", text.chars().count()),
		Ok(Err(error)) => {
			// fork: nothing heard is normal (a press with only noise): note it, alert, type nothing.
			if error.downcast_ref::<speech::NoSpeech>().is_some() {
				log::info!("push-to-talk: {error:#}");
			} else {
				log::error!("push-to-talk: {error:#}");
			}
			let _ = instance.show_alert().await;
		}
		Err(error) => log::error!("push-to-talk: {error}"),
	}
	show_idle(instance, settings).await;
}

/// Send / Redo, tap: send the last push-to-talk text.
async fn send_last() {
	let delivered = tokio::task::spawn_blocking(|| deck::report("send", ""))
		.await
		.unwrap_or(false);
	if delivered {
		return;
	}
	if let Some(last) = LAST.lock().unwrap().as_mut() {
		last.typed = 0;
	}
	match tokio::task::spawn_blocking(|| typing::press(true, 1)).await {
		Ok(Err(error)) => log::warn!("send: {error:#}"),
		Err(error) => log::error!("send: {error}"),
		Ok(Ok(())) => {}
	}
}

/// Send / Redo, held: take back the last text and record again with the same settings.
async fn redo(instance: &Instance) {
	let last = LAST.lock().unwrap().take();
	let settings = last
		.as_ref()
		.map(|l| l.settings.clone())
		.unwrap_or_default();
	if let Some(last) = last {
		let erase = last.erase(std::time::Instant::now());
		let to_claude = last.to_claude;
		let _ = tokio::task::spawn_blocking(move || {
			if to_claude {
				deck::report("cancel", "");
			}
			if erase > 0
				&& let Err(error) = typing::press(false, erase)
			{
				log::warn!("redo: {error:#}");
			}
		})
		.await;
	}
	*LAST_REDO_SETTINGS.lock().unwrap() = Some(settings.clone());
	start(instance, &settings).await;
}

struct SendRedo;
#[async_trait]
impl Action for SendRedo {
	const UUID: ActionUuid = SEND;
	type Settings = serde_json::Value;

	async fn will_appear(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		show(instance, &Settings::default(), Look::Idle).await;
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let press = PRESS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
		let id = instance.instance_id.clone();
		tokio::spawn(async move {
			tokio::time::sleep(send::HOLD).await;
			if PRESS.load(std::sync::atomic::Ordering::SeqCst) == press
				&& let Some(instance) = get_instance(id).await
			{
				// Still held: redo. Bump so the release finishes the recording instead of sending.
				PRESS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
				redo(&instance).await;
			}
		});
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		if RECORDING.lock().unwrap().as_deref() == Some(&instance.instance_id) {
			let settings = LAST_REDO_SETTINGS
				.lock()
				.unwrap()
				.clone()
				.unwrap_or_default();
			finish(instance, &settings).await;
			return Ok(());
		}
		// Released before the hold: a tap. Stop the hold timer and send.
		PRESS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
		send_last().await;
		Ok(())
	}

	async fn dial_down(&self, instance: &Instance, s: &Self::Settings) -> OpenActionResult<()> {
		self.key_down(instance, s).await
	}

	async fn dial_up(&self, instance: &Instance, s: &Self::Settings) -> OpenActionResult<()> {
		self.key_up(instance, s).await
	}
}

/// `mics`: also list the microphones (asked once when the panel opens, not on every poll).
fn status(settings: &Settings, mics: bool) -> serde_json::Value {
	let downloads = DOWNLOADS.lock().unwrap();
	let mut out = json!({
		"model": model::find(&settings.model).id,
		"mic": settings.mic,
		"dir": model::dir().display().to_string(),
		"models": model::MODELS.iter().map(|m| json!({
			"id": m.id,
			"label": m.label,
			"mb": m.mb,
			"present": model::path(m).exists(),
			"download": downloads.get(m.id),
		})).collect::<Vec<_>>(),
	});
	if mics {
		let (names, default) = audio::microphones();
		out["mics"] = json!(names);
		out["defaultMic"] = json!(default);
	}
	out
}

fn start_download(m: &'static model::Model) {
	{
		let mut d = DOWNLOADS.lock().unwrap();
		if d.get(m.id).is_some_and(|x| x.running) {
			return;
		}
		d.insert(
			m.id,
			Download {
				running: true,
				..Default::default()
			},
		);
	}
	std::thread::spawn(move || {
		log::info!("downloading whisper model {} from {}", m.id, model::url(m));
		let result = model::download(m, &|done, total| {
			if let Some(d) = DOWNLOADS.lock().unwrap().get_mut(m.id) {
				d.done = done;
				d.total = total;
			}
		});
		let mut d = DOWNLOADS.lock().unwrap();
		let entry = d.entry(m.id).or_default();
		entry.running = false;
		if let Err(error) = result {
			log::error!("model download failed: {error:#}");
			entry.error = Some(format!("{error:#}"));
		}
	});
}

/// Model and mic are shared by every push-to-talk key (one model is loaded, one mic is open), kept
/// in `<model dir>/shared.json`. A key's own `model`/`mic`/`picked` only seed it the first time.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
struct Shared {
	model: String,
	mic: String,
	picked: bool,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn shared_path() -> std::path::PathBuf {
	model::dir().join("shared.json")
}

/// The shared choice, seeded from `seed` (a key's settings) if none is saved yet. Moves to the
/// default model when it's downloaded and the model wasn't picked by hand.
fn shared(seed: &Settings) -> Shared {
	let mut guard = SHARED.lock().unwrap();
	let current = guard.get_or_insert_with(|| {
		std::fs::read(model::shared_file("shared.json"))
			.ok()
			.and_then(|b| serde_json::from_slice(&b).ok())
			.unwrap_or_else(|| Shared {
				model: seed.model.clone(),
				mic: seed.mic.clone(),
				picked: seed.picked,
			})
	});
	if let Some(moved) = follow_default(current, model::path(model::find(model::DEFAULT)).exists())
	{
		log::info!("push-to-talk: moved to default model {}", moved.model);
		*current = moved;
		save_shared(current);
	}
	current.clone()
}

fn save_shared(shared: &Shared) {
	if let Ok(bytes) = serde_json::to_vec_pretty(shared) {
		let _ = std::fs::create_dir_all(model::dir());
		if let Err(error) = std::fs::write(shared_path(), bytes) {
			log::warn!("push-to-talk: can't save shared settings: {error}");
		}
	}
}

/// A key's settings panel changed model/mic: that becomes the shared choice for all keys.
fn update_shared(from: &Settings) {
	let next = Shared {
		model: from.model.clone(),
		mic: from.mic.clone(),
		picked: from.picked,
	};
	let mut guard = SHARED.lock().unwrap();
	if guard.as_ref() != Some(&next) {
		save_shared(&next);
		*guard = Some(next);
	}
}

/// A key's settings with the shared model/mic.
fn effective(settings: &Settings) -> Settings {
	let shared = shared(settings);
	Settings {
		model: shared.model,
		mic: shared.mic,
		picked: shared.picked,
		..settings.clone()
	}
}

/// A choice whose model wasn't picked by hand moves to the current default once that's downloaded.
fn follow_default(shared: &Shared, default_downloaded: bool) -> Option<Shared> {
	(!shared.picked && shared.model != model::DEFAULT && default_downloaded).then(|| Shared {
		model: model::DEFAULT.to_owned(),
		..shared.clone()
	})
}

struct PushToTalk;
#[async_trait]
impl Action for PushToTalk {
	const UUID: ActionUuid = PTT;
	type Settings = Settings;

	async fn will_appear(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		let settings = &effective(settings);
		show_idle(instance, settings).await;
		warm(settings);
		Ok(())
	}

	async fn did_receive_settings(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		// Only the settings panel sends settings: its model/mic become everyone's.
		update_shared(settings);
		IDLE_MINUTES.store(settings.idle_unload, std::sync::atomic::Ordering::Relaxed);
		let settings = &effective(settings);
		show_idle(instance, settings).await;
		warm(settings);
		Ok(())
	}

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		start(instance, &effective(settings)).await;
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, settings: &Self::Settings) -> OpenActionResult<()> {
		finish(instance, &effective(settings)).await;
		Ok(())
	}

	async fn dial_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		start(instance, &effective(settings)).await;
		Ok(())
	}

	async fn dial_up(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		finish(instance, &effective(settings)).await;
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		// Profile switch mid-recording: don't leave the mic open.
		if RECORDING.lock().unwrap().as_deref() == Some(&instance.instance_id) {
			*RECORDING.lock().unwrap() = None;
			let keep = settings.keep_mic;
			let _ = tokio::task::spawn_blocking(move || recorder().stop(keep)).await;
		}
		Ok(())
	}

	async fn send_to_plugin(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
		payload: &serde_json::Value,
	) -> OpenActionResult<()> {
		let settings = &effective(settings);
		let request = payload.get("request").and_then(|v| v.as_str());
		if request == Some("download") {
			let id = payload
				.get("model")
				.and_then(|v| v.as_str())
				.unwrap_or(&settings.model);
			start_download(model::find(id));
		}
		show_idle(instance, settings).await;
		let mics = request == Some("mics");
		let status = tokio::task::spawn_blocking({
			let settings = settings.clone();
			move || status(&settings, mics)
		})
		.await
		.unwrap_or_default();
		instance.send_to_property_inspector(status).await
	}
}

/// Self-test CLI: `aideck-whisper.exe download [model]` and
/// `aideck-whisper.exe transcribe-wav <file.wav> [model] [--legacy] [--beam] [--raw] [--vocab]
/// [--words "a, b"]` (`--legacy`: the original greedy, no-prompt, no-cleanup, unfiltered-resample
/// setup; `--beam`: beam search 5; `--raw`: skip audio::prepare; `--vocab`: old coding-words
/// prompt). Returns None when not a CLI call.
fn cli(args: &[String]) -> Option<i32> {
	let legacy = args.iter().any(|a| a == "--legacy");
	let beam = args.iter().any(|a| a == "--beam");
	let raw = args.iter().any(|a| a == "--raw");
	let vocab = args.iter().any(|a| a == "--vocab");
	let words = args
		.iter()
		.position(|a| a == "--words")
		.and_then(|i| args.get(i + 1))
		.cloned()
		.unwrap_or_default();
	let args: Vec<String> = {
		let mut out = Vec::new();
		let mut skip = false;
		for a in args {
			if skip {
				skip = false;
			} else if a == "--words" {
				skip = true;
			} else if !["--legacy", "--beam", "--raw", "--vocab"].contains(&a.as_str()) {
				out.push(a.clone());
			}
		}
		out
	};
	let command = args.get(1)?.as_str();
	let model = model::find(
		args.get(if command == "download" { 2 } else { 3 })
			.map(String::as_str)
			.unwrap_or(model::DEFAULT),
	);
	let result = match command {
		"download" => {
			let last = std::sync::atomic::AtomicU64::new(0);
			model::download(model, &|done, total| {
				let mb = done / (1 << 20);
				if mb != last.swap(mb, std::sync::atomic::Ordering::Relaxed) && mb % 20 == 0 {
					println!(
						"{mb} / {} MB",
						total.map(|t| t / (1 << 20)).unwrap_or(model.mb as u64)
					);
				}
			})
			.map(|()| format!("saved {}", model::path(model).display()))
		}
		"transcribe-wav" => (|| {
			let file = args
				.get(2)
				.ok_or_else(|| anyhow::anyhow!("usage: transcribe-wav <file.wav> [model]"))?;
			let (mono, rate) = audio::read_wav_raw(&std::fs::read(file)?)?;
			let (samples, tuning) = if legacy {
				(
					audio::linear(&mono, rate, audio::WHISPER_RATE),
					transcribe::Tuning::legacy(),
				)
			} else {
				(audio::resample(&mono, rate, audio::WHISPER_RATE), {
					let base = transcribe::Tuning::with_words(&words);
					transcribe::Tuning {
						beam,
						prepare: !raw,
						prompt: if vocab {
							Some(format!(
								"{} {}",
								transcribe::VOCAB,
								base.prompt.clone().unwrap_or_default()
							))
						} else {
							base.prompt
						},
					}
				})
			};
			let started = std::time::Instant::now();
			let text = transcribe::transcribe(model, &samples, &tuning)?;
			Ok(format!(
				"{text}\n({:.1}s audio, {:.1}s to transcribe)",
				samples.len() as f32 / 16_000.0,
				started.elapsed().as_secs_f32()
			))
		})(),
		_ => return None,
	};
	match result {
		Ok(out) => {
			println!("{out}");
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
	register_action(PushToTalk).await;
	register_action(SendRedo).await;
	spawn_idle_unload();
	run(args).await
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn images_are_data_urls_without_raw_specials() {
		for (look, kind) in [
			(Look::Idle, Kind::Type),
			(Look::Idle, Kind::Claude),
			(Look::Idle, Kind::Send),
			(Look::NoModel, Kind::Type),
			(Look::Recording, Kind::Send),
			(Look::Thinking, Kind::Claude),
		] {
			let url = image(look, kind);
			let body = url.strip_prefix("data:image/svg+xml,").unwrap();
			assert!(!body.contains('#') && !body.contains('<') && !body.contains('"'));
		}
	}

	#[test]
	fn talk_and_send_keys_look_different() {
		let decode = |u: String| u.replace("%3E", ">").replace("%3C", "<");
		assert!(decode(image(Look::Idle, Kind::Send)).contains(">Send<"));
		let typing = decode(image(Look::Idle, Kind::Type));
		let claude = decode(image(Look::Idle, Kind::Claude));
		assert!(typing.contains(">Type<") && claude.contains(">Claude<"));
		assert_ne!(typing, claude, "two Talk keys must look different");
	}

	#[test]
	fn settings_default_to_the_default_model() {
		let s: Settings = serde_json::from_str("{}").unwrap();
		assert_eq!(s.model, model::DEFAULT);
		assert!(!s.enter);
		assert_eq!(s.idle_unload, 10, "existing keys get the 10 min default");
	}

	#[test]
	fn unpicked_choice_follows_the_default() {
		let old = Shared {
			model: "base.en".into(),
			mic: "Mic A".into(),
			picked: false,
		};
		let moved = follow_default(&old, true).unwrap();
		assert_eq!(moved.model, model::DEFAULT);
		assert_eq!(moved.mic, "Mic A");
		assert!(
			follow_default(&old, false).is_none(),
			"default not downloaded yet"
		);
		let picked = Shared {
			picked: true,
			..old.clone()
		};
		assert!(
			follow_default(&picked, true).is_none(),
			"user's choice stays"
		);
	}
}
