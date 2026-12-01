//! Deck notifications: which events notify at all, the sound and its volume, and how they show
//! on the deck (flash the key, the message strip, or a quiet badge) and for how long.
//!
//! Settings live in `%LOCALAPPDATA%\aideck\notify.json`. Mission Control reads them from
//! `GET /claude/notify` and changes them through `POST /claude/act` (`notify_set`, `notify_test`,
//! `notify_mode`). The deck's Notifications key toggles mute (tap) or cycles the mode (hold).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const PATH: &str = "/claude/notify";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
	Chime,
	Tick,
	Bell,
	/// Windows' own notification sound (its volume is Windows').
	System,
	/// A .wav of your own (`custom_path`).
	Custom,
	Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
	/// The key it's about pulses amber.
	Flash,
	/// Claude's message strip across the home row (with Dismiss / Open / Next).
	Strip,
	/// A small dot on the key until you look.
	Badge,
}

/// The deck's quick toggle, on top of the per-event choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
	/// As set per event.
	On,
	/// Only the events that need you.
	NeedsYou,
	/// Nothing.
	Muted,
}

impl Mode {
	/// Hold on the Notifications key: On -> Needs you -> Muted -> On.
	pub fn next(self) -> Mode {
		match self {
			Mode::On => Mode::NeedsYou,
			Mode::NeedsYou => Mode::Muted,
			Mode::Muted => Mode::On,
		}
	}
	pub fn label(self) -> &'static str {
		match self {
			Mode::On => "On",
			Mode::NeedsYou => "Needs you",
			Mode::Muted => "Muted",
		}
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
	/// Show it on the deck (in the chosen style).
	pub show: bool,
	/// Play the sound.
	pub sound: bool,
}

const fn rule(show: bool, sound: bool) -> Rule {
	Rule { show, sound }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
	/// A Claude Code session started waiting for you (permission, question, end of turn).
	SessionWaiting,
	/// A session finished its turn.
	SessionDone,
	/// A Claude project reply asks something of you.
	ProjectNeedsYou,
	/// A project reply reports finished work.
	ProjectDone,
	/// Any other project reply.
	ProjectOther,
	/// Claude put a message on the deck (deck_notify).
	DeckMessage,
}

impl Event {
	pub fn needs_you(self) -> bool {
		matches!(self, Event::SessionWaiting | Event::ProjectNeedsYou)
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Events {
	pub session_waiting: Rule,
	pub session_done: Rule,
	pub project_needs_you: Rule,
	pub project_done: Rule,
	pub project_other: Rule,
	pub deck_message: Rule,
}

impl Default for Events {
	/// Guy's pick: only what needs you notifies.
	fn default() -> Self {
		Events {
			session_waiting: rule(true, true),
			session_done: rule(false, false),
			project_needs_you: rule(true, true),
			project_done: rule(false, false),
			project_other: rule(false, false),
			deck_message: rule(false, false),
		}
	}
}

impl Events {
	pub fn get(&self, event: Event) -> Rule {
		match event {
			Event::SessionWaiting => self.session_waiting,
			Event::SessionDone => self.session_done,
			Event::ProjectNeedsYou => self.project_needs_you,
			Event::ProjectDone => self.project_done,
			Event::ProjectOther => self.project_other,
			Event::DeckMessage => self.deck_message,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
	pub mode: Mode,
	pub sound: Sound,
	/// For [`Sound::Custom`]: a .wav file.
	pub custom_path: String,
	/// 0..=100.
	pub volume: u8,
	pub events: Events,
	/// Project names (as on the keys) that never notify.
	pub muted_projects: Vec<String>,
	pub style: Style,
	/// How long a flash or a strip lasts; 0 = until you look.
	pub duration_secs: u32,
	/// No sound while the Claude app is the window in front (you're already looking).
	pub quiet_when_focused: bool,
}

impl Default for Settings {
	fn default() -> Self {
		Settings {
			mode: Mode::On,
			sound: Sound::Tick,
			custom_path: String::new(),
			volume: 40,
			events: Events::default(),
			muted_projects: Vec::new(),
			style: Style::Flash,
			duration_secs: 30,
			quiet_when_focused: true,
		}
	}
}

impl Settings {
	/// Clamp what came from a file or the app.
	pub fn sanitized(mut self) -> Self {
		self.volume = self.volume.min(100);
		self.duration_secs = self.duration_secs.min(24 * 3600);
		self.custom_path = self.custom_path.trim().to_owned();
		self.muted_projects = self
			.muted_projects
			.iter()
			.map(|p| p.trim().to_owned())
			.filter(|p| !p.is_empty())
			.collect();
		self.muted_projects.sort_by_key(|p| p.to_lowercase());
		self.muted_projects
			.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
		self
	}

	pub fn duration(&self) -> Option<Duration> {
		(self.duration_secs > 0).then(|| Duration::from_secs(self.duration_secs as u64))
	}

	pub fn project_muted(&self, project: &str) -> bool {
		self.muted_projects
			.iter()
			.any(|p| p.eq_ignore_ascii_case(project.trim()))
	}
}

/// What to do for one event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
	pub show: Option<Style>,
	pub sound: bool,
}

const NOTHING: Decision = Decision {
	show: None,
	sound: false,
};

/// Decide what an event does. `claude_focused`: the Claude app is the window in front.
pub fn decide(s: &Settings, event: Event, project: &str, claude_focused: bool) -> Decision {
	if s.mode == Mode::Muted || (s.mode == Mode::NeedsYou && !event.needs_you()) {
		return NOTHING;
	}
	if s.project_muted(project) {
		return NOTHING;
	}
	let r = s.events.get(event);
	// Claude's deck messages are text: they only make sense on the strip.
	let style = if event == Event::DeckMessage {
		Style::Strip
	} else {
		s.style
	};
	Decision {
		show: r.show.then_some(style),
		sound: r.sound
			&& s.sound != Sound::Off
			&& s.volume > 0
			&& !(s.quiet_when_focused && claude_focused),
	}
}

// ---- settings store ----

static SETTINGS: LazyLock<RwLock<Settings>> = LazyLock::new(|| RwLock::new(load()));

fn path() -> Option<PathBuf> {
	let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
	Some(PathBuf::from(base).join("aideck").join("notify.json"))
}

fn load() -> Settings {
	path()
		.and_then(|p| std::fs::read_to_string(p).ok())
		.and_then(|t| serde_json::from_str::<Settings>(&t).ok())
		.unwrap_or_default()
		.sanitized()
}

pub fn get() -> Settings {
	SETTINGS.read().unwrap().clone()
}

/// Replace the settings and save them. Redraws the keys (mode / badges may change).
pub fn set(settings: Settings) {
	let settings = settings.sanitized();
	if let Some(p) = path() {
		if let Some(dir) = p.parent() {
			let _ = std::fs::create_dir_all(dir);
		}
		match serde_json::to_string_pretty(&settings) {
			Ok(text) => {
				let temp = p.with_extension("json.temp");
				if let Err(error) =
					std::fs::write(&temp, text).and_then(|_| std::fs::rename(&temp, &p))
				{
					log::warn!("saving notification settings failed: {error}");
				}
			}
			Err(error) => log::warn!("notification settings: {error}"),
		}
	}
	if settings.mode == Mode::Muted {
		ALERTS.lock().unwrap().clear();
	}
	*SETTINGS.write().unwrap() = settings;
	changed();
}

pub fn set_mode(mode: Mode) {
	let mut s = get();
	s.mode = mode;
	set(s);
}

// ---- sound ----

static LAST_SOUND: Mutex<Option<Instant>> = Mutex::new(None);
/// Two events in a row (a permission prompt, then the turn ending) chime once.
const SOUND_GAP: Duration = Duration::from_secs(3);

/// Play the notification sound (on its own thread), at most once per [`SOUND_GAP`].
pub fn sound() {
	let now = Instant::now();
	{
		let mut last = LAST_SOUND.lock().unwrap();
		if last.is_some_and(|l| now.saturating_duration_since(l) < SOUND_GAP) {
			return;
		}
		*last = Some(now);
	}
	play(get());
}

/// Play these settings' sound now, ignoring mode and rate limit (Mission Control's Test).
pub fn play(s: Settings) {
	std::thread::spawn(move || {
		let path = s.custom_path.clone();
		let choice = crate::sound::pick(s.sound, s.volume, || {
			let bytes = std::fs::read(&path).ok();
			if bytes.is_none() {
				log::warn!("notification sound {path:?} unreadable; playing the chime");
			}
			bytes
		});
		crate::system::play(choice);
	});
}

// ---- what's on the keys ----

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
	/// A Claude Code session, by id.
	Session(String),
	/// A Claude project's replies, by thread key (`chan_<id>`).
	Project(String),
}

#[derive(Clone, Debug)]
struct Alert {
	target: Target,
	style: Style,
	at: Instant,
	until: Option<Instant>,
}

static ALERTS: Mutex<Vec<Alert>> = Mutex::new(Vec::new());
/// Redraws the keys (set from main: the session keys and the project keys).
pub static ON_CHANGE: OnceLock<fn()> = OnceLock::new();
static TICKING: AtomicBool = AtomicBool::new(false);
/// One pulse of a flash.
const PULSE: Duration = Duration::from_millis(700);

fn changed() {
	if let Some(f) = ON_CHANGE.get() {
		f();
	}
}

/// Mark `target` on the deck in `style` (Flash / Badge) for the settings' duration.
pub fn raise(target: Target, style: Style) {
	if style == Style::Strip {
		return;
	}
	let now = Instant::now();
	// A badge stays until you look; a flash for the set time.
	let until = match style {
		Style::Badge => None,
		_ => get().duration().map(|d| now + d),
	};
	{
		let mut alerts = ALERTS.lock().unwrap();
		alerts.retain(|a| a.target != target);
		alerts.push(Alert {
			target,
			style,
			at: now,
			until,
		});
	}
	changed();
	if style == Style::Flash {
		tick();
	}
}

/// You looked (or it moved on): drop its mark.
pub fn clear(target: &Target) {
	let had = {
		let mut alerts = ALERTS.lock().unwrap();
		let before = alerts.len();
		alerts.retain(|a| &a.target != target);
		alerts.len() != before
	};
	if had {
		changed();
	}
}

/// Redraw while something flashes, so it pulses; stop when nothing does.
fn tick() {
	if TICKING.swap(true, Ordering::SeqCst) {
		return;
	}
	std::thread::spawn(|| {
		loop {
			std::thread::sleep(PULSE);
			let now = Instant::now();
			let flashing = {
				let mut alerts = ALERTS.lock().unwrap();
				let before = alerts.len();
				alerts.retain(|a| a.until.is_none_or(|u| now < u));
				let expired = alerts.len() != before;
				let any = alerts.iter().any(|a| a.style == Style::Flash);
				(any, expired)
			};
			changed();
			if !flashing.0 {
				TICKING.store(false, Ordering::SeqCst);
				// Raised again between the check and the store: keep going.
				let again = ALERTS
					.lock()
					.unwrap()
					.iter()
					.any(|a| a.style == Style::Flash);
				if !again || TICKING.swap(true, Ordering::SeqCst) {
					return;
				}
			}
		}
	});
}

/// How a key should be marked right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
	/// Flash, bright or dim phase.
	Flash(bool),
	Badge,
}

fn mark_of(alert: &Alert, now: Instant) -> Option<Mark> {
	if alert.until.is_some_and(|u| now >= u) {
		return None;
	}
	Some(match alert.style {
		Style::Badge => Mark::Badge,
		_ => {
			let n = now.saturating_duration_since(alert.at).as_millis() / PULSE.as_millis();
			Mark::Flash(n.is_multiple_of(2))
		}
	})
}

pub fn mark_for(target: &Target, now: Instant) -> Option<Mark> {
	ALERTS
		.lock()
		.unwrap()
		.iter()
		.find(|a| &a.target == target)
		.and_then(|a| mark_of(a, now))
}

/// The strongest mark on any project (for the Project Replies summary key).
pub fn any_project_mark(now: Instant) -> Option<Mark> {
	let alerts = ALERTS.lock().unwrap();
	let marks: Vec<Mark> = alerts
		.iter()
		.filter(|a| matches!(a.target, Target::Project(_)))
		.filter_map(|a| mark_of(a, now))
		.collect();
	marks
		.iter()
		.find(|m| matches!(m, Mark::Flash(_)))
		.or(marks.first())
		.copied()
}

const AMBER: &str = "#f59e0b";

/// SVG drawn over a 144×144 key for this mark.
fn overlay_svg(mark: Mark) -> String {
	match mark {
		Mark::Flash(bright) => {
			let (width, opacity) = if bright { (12, "1") } else { (6, "0.55") };
			format!(
				r##"<rect x="{h}" y="{h}" width="{s}" height="{s}" rx="16" fill="none" stroke="{AMBER}" stroke-width="{width}" opacity="{opacity}"/><circle cx="124" cy="20" r="13" fill="{AMBER}"/><text x="124" y="27" font-size="20" font-weight="700" fill="#1c1917" text-anchor="middle" font-family="Segoe UI, sans-serif">!</text>"##,
				h = width / 2,
				s = 144 - width,
			)
		}
		Mark::Badge => format!(
			r##"<circle cx="126" cy="18" r="11" fill="{AMBER}" stroke="#111113" stroke-width="3"/>"##
		),
	}
}

/// Draw `mark` on top of a key image (an SVG data URL from [`crate::render::data_url`]).
pub fn decorate(image: String, mark: Option<Mark>) -> String {
	let Some(mark) = mark else {
		return image;
	};
	let close = crate::render::data_url("</svg>");
	let close = close.trim_start_matches("data:image/svg+xml,");
	let Some(at) = image.rfind(close) else {
		return image;
	};
	let extra = crate::render::data_url(&overlay_svg(mark));
	let extra = extra.trim_start_matches("data:image/svg+xml,");
	let mut out = String::with_capacity(image.len() + extra.len());
	out.push_str(&image[..at]);
	out.push_str(extra);
	out.push_str(&image[at..]);
	out
}

/// Shorthand for the key loops.
pub fn decorate_for(image: String, target: &Target) -> String {
	decorate(image, mark_for(target, Instant::now()))
}

// ---- Mission Control ----

/// `GET /claude/notify`: the settings, plus the project names it has seen (for per-project mutes).
pub fn json(projects: Vec<String>) -> String {
	serde_json::json!({
		"settings": get(),
		"projects": projects,
	})
	.to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn defaults_notify_only_what_needs_you() {
		let s = Settings::default();
		let d = decide(&s, Event::SessionWaiting, "aideck", false);
		assert_eq!(d.show, Some(Style::Flash));
		assert!(d.sound);
		assert_eq!(
			decide(&s, Event::ProjectNeedsYou, "x", false).show,
			Some(Style::Flash)
		);
		for e in [
			Event::SessionDone,
			Event::ProjectDone,
			Event::ProjectOther,
			Event::DeckMessage,
		] {
			assert_eq!(decide(&s, e, "x", false), NOTHING, "{e:?}");
		}
		// Already looking at the Claude app: shown, but quiet.
		let d = decide(&s, Event::SessionWaiting, "aideck", true);
		assert_eq!((d.show.is_some(), d.sound), (true, false));
	}

	#[test]
	fn modes_projects_and_strip() {
		let mut s = Settings::default();
		s.events.session_done = rule(true, true);
		s.events.deck_message = rule(true, false);
		s.mode = Mode::NeedsYou;
		assert_eq!(decide(&s, Event::SessionDone, "x", false), NOTHING);
		assert!(decide(&s, Event::SessionWaiting, "x", false).sound);
		s.mode = Mode::Muted;
		assert_eq!(decide(&s, Event::SessionWaiting, "x", false), NOTHING);
		s.mode = Mode::On;
		assert!(decide(&s, Event::SessionDone, "x", false).sound);
		// Deck messages always use the strip.
		assert_eq!(
			decide(&s, Event::DeckMessage, "x", false).show,
			Some(Style::Strip)
		);
		s.muted_projects = vec!["Woke".into()];
		assert_eq!(decide(&s, Event::SessionWaiting, " woke ", false), NOTHING);
		s.sound = Sound::Off;
		assert!(!decide(&s, Event::SessionWaiting, "x", false).sound);
		s.sound = Sound::Bell;
		s.volume = 0;
		assert!(!decide(&s, Event::SessionWaiting, "x", false).sound);
		assert_eq!(Mode::On.next().next().next(), Mode::On);
	}

	#[test]
	fn settings_parse_partial_and_clamp() {
		let s: Settings = serde_json::from_str(
			r#"{"volume":250,"sound":"bell","events":{"session_done":{"show":true}}}"#,
		)
		.unwrap();
		let s = s.sanitized();
		assert_eq!(s.volume, 100);
		assert_eq!(s.sound, Sound::Bell);
		assert_eq!(s.events.session_done, rule(true, false));
		assert_eq!(
			s.events.session_waiting,
			rule(true, true),
			"unlisted keep defaults"
		);
		assert_eq!(s.style, Style::Flash);
		let s = Settings {
			muted_projects: vec![" b ".into(), "".into(), "A".into(), "a".into()],
			..Settings::default()
		}
		.sanitized();
		assert_eq!(s.muted_projects, ["A", "b"]);
		assert_eq!(
			Settings {
				duration_secs: 0,
				..s
			}
			.duration(),
			None
		);
	}

	#[test]
	fn marks_and_overlay() {
		let now = Instant::now();
		let flash = Alert {
			target: Target::Session("s".into()),
			style: Style::Flash,
			at: now,
			until: Some(now + Duration::from_secs(30)),
		};
		assert_eq!(mark_of(&flash, now), Some(Mark::Flash(true)));
		assert_eq!(mark_of(&flash, now + PULSE), Some(Mark::Flash(false)));
		assert_eq!(mark_of(&flash, now + Duration::from_secs(31)), None);
		let badge = Alert {
			style: Style::Badge,
			until: None,
			..flash
		};
		assert_eq!(
			mark_of(&badge, now + Duration::from_secs(3600)),
			Some(Mark::Badge)
		);

		let key = crate::render::data_url(
			r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144"><rect width="144" height="144"/></svg>"##,
		);
		assert_eq!(decorate(key.clone(), None), key);
		let marked = decorate(key.clone(), Some(Mark::Flash(true)));
		assert!(marked.len() > key.len());
		assert!(marked.starts_with("data:image/svg+xml,"));
		assert!(marked.ends_with(key.rsplit("%3C").next().unwrap()));
		assert!(!marked.contains('<') && !marked.contains('#'));
	}
}
