//! fork: deck pages besides AI Dock (PC stats, Media, Windows) and the right-knob switcher
//! (Guy's design, 2026-12-02).
//!
//! The pages draw on the AI Dock profile's own six keys (Home: Session ×3 + Home: Action ×3),
//! so switching is instant: no OpenDeck profile reload. Press the right knob = page mode; while
//! in it, turning the right knob swaps pages (AI Dock → PC stats → Media → Windows, wraps) with
//! the page's name on the top row for [`BANNER`]. Press again, or [`MODE_TIMEOUT`] without
//! input, = leave; the knob is volume again. Left knob press = back to AI Dock.
//!
//! Each page's data comes from its own module ([`stats`], [`media`], [`winlist`]), polled only
//! while that page shows. Pages can be switched off with the plugin global setting
//! `pagesOff: ["stats", "media", "windows"]`. No network calls.

pub mod draw;
pub mod media;
pub mod stats;
pub mod winlist;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Page mode ends by itself after this long without right-knob input.
pub const MODE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the page name shows on the top row after you land on a page.
pub const BANNER: Duration = Duration::from_millis(1100);
/// A press held this long on a key is a hold (Media: output key = speaker mute).
pub const HOLD: Duration = Duration::from_millis(550);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Page {
	#[default]
	AiDock,
	Stats,
	Media,
	Windows,
}

/// Right-knob order (wraps).
pub const ORDER: [Page; 4] = [Page::AiDock, Page::Stats, Page::Media, Page::Windows];

impl Page {
	pub fn name(self) -> &'static str {
		match self {
			Page::AiDock => "AI Dock",
			Page::Stats => "PC stats",
			Page::Media => "Media",
			Page::Windows => "Windows",
		}
	}

	/// Key in the `pagesOff` global setting.
	pub fn key(self) -> &'static str {
		match self {
			Page::AiDock => "aidock",
			Page::Stats => "stats",
			Page::Media => "media",
			Page::Windows => "windows",
		}
	}
}

/// Page mode state machine. Pure; times are passed in.
#[derive(Clone, Debug, Default)]
pub struct Switcher {
	page: Page,
	/// In page mode: when the right knob was last used.
	mode_since: Option<Instant>,
	banner_until: Option<Instant>,
	off: Vec<Page>,
}

impl Switcher {
	pub fn page(&self) -> Page {
		self.page
	}

	pub fn in_mode(&self, now: Instant) -> bool {
		self.mode_since
			.is_some_and(|t| now.saturating_duration_since(t) < MODE_TIMEOUT)
	}

	/// Right knob press: enter page mode (banner shows where you are) or leave it.
	/// Returns whether page mode is now on.
	pub fn press(&mut self, now: Instant) -> bool {
		if self.in_mode(now) {
			self.mode_since = None;
			self.banner_until = None;
			false
		} else {
			self.mode_since = Some(now);
			self.banner_until = Some(now + BANNER);
			true
		}
	}

	/// Right knob turn. In page mode: next/previous page (skipping pages switched off), and
	/// true. Outside page mode: false (the knob does its normal job).
	pub fn turn(&mut self, ticks: i64, now: Instant) -> bool {
		if !self.in_mode(now) {
			self.mode_since = None;
			return false;
		}
		let on: Vec<Page> = ORDER
			.iter()
			.copied()
			.filter(|p| !self.off.contains(p))
			.collect();
		let at = on.iter().position(|p| *p == self.page).unwrap_or(0) as i64;
		let n = on.len() as i64;
		self.page = on[(at + ticks).rem_euclid(n) as usize];
		self.mode_since = Some(now);
		self.banner_until = Some(now + BANNER);
		true
	}

	/// Leave page mode once it timed out. True if that changed what shows.
	pub fn expire(&mut self, now: Instant) -> bool {
		let mut changed = false;
		if self.mode_since.is_some() && !self.in_mode(now) {
			self.mode_since = None;
			changed = true;
		}
		if self.banner_until.is_some_and(|t| now >= t) {
			self.banner_until = None;
			changed = true;
		}
		changed
	}

	/// Back to AI Dock (left knob press). True if you weren't there (or were in page mode).
	pub fn home(&mut self) -> bool {
		let moved = self.page != Page::AiDock || self.mode_since.is_some();
		self.page = Page::AiDock;
		self.mode_since = None;
		self.banner_until = None;
		moved
	}

	/// The page whose name shows on the top row right now.
	pub fn banner(&self, now: Instant) -> Option<Page> {
		self.banner_until.filter(|t| now < *t).map(|_| self.page)
	}

	/// Switch pages off (global setting). The current one going off = back to AI Dock.
	pub fn set_off(&mut self, off: Vec<Page>) {
		self.off = off.into_iter().filter(|p| *p != Page::AiDock).collect();
		if self.off.contains(&self.page) {
			self.page = Page::AiDock;
		}
	}
}

/// Pages switched off in the plugin's global settings (`pagesOff`).
pub fn parse_off(settings: &serde_json::Value) -> Vec<Page> {
	let Some(list) = settings.get("pagesOff").and_then(|v| v.as_array()) else {
		return Vec::new();
	};
	list.iter()
		.filter_map(|v| v.as_str())
		.filter_map(|k| {
			ORDER
				.iter()
				.copied()
				.find(|p| p.key().eq_ignore_ascii_case(k))
		})
		.filter(|p| *p != Page::AiDock)
		.collect()
}

static SWITCHER: Mutex<Option<Switcher>> = Mutex::new(None);
/// Set by the home redraw: a page (not AI Dock) is what the six keys show right now.
pub static SHOWN: AtomicBool = AtomicBool::new(false);
/// When each key (0..6) went down while a page showed (for holds).
static DOWN_AT: Mutex<[Option<Instant>; 6]> = Mutex::new([None; 6]);

fn with<T>(f: impl FnOnce(&mut Switcher) -> T) -> T {
	let mut guard = SWITCHER.lock().unwrap();
	f(guard.get_or_insert_with(Switcher::default))
}

pub fn current() -> Page {
	with(|s| s.page())
}

pub fn press_mode(now: Instant) -> bool {
	with(|s| s.press(now))
}

pub fn turn_mode(ticks: i64, now: Instant) -> bool {
	with(|s| s.turn(ticks, now))
}

pub fn go_home() -> bool {
	with(|s| s.home())
}

pub fn expire(now: Instant) -> bool {
	with(|s| s.expire(now))
}

pub fn banner(now: Instant) -> Option<Page> {
	with(|s| s.banner(now))
}

pub fn set_off(settings: &serde_json::Value) {
	let off = parse_off(settings);
	with(|s| s.set_off(off));
}

/// The page on the keys right now (AI Dock while a prompt takes over).
pub fn visible() -> Page {
	if SHOWN.load(Ordering::Relaxed) {
		current()
	} else {
		Page::AiDock
	}
}

/// How long a failed press's note stays on its key.
pub const NOTE: Duration = Duration::from_millis(2500);
/// A failed press: (key 0..6, what went wrong, until when).
static FAILED: Mutex<Option<(usize, String, Instant)>> = Mutex::new(None);

/// Show `words` on key `index` for [`NOTE`].
pub fn fail_note(index: usize, words: &str, now: Instant) {
	*FAILED.lock().unwrap() = Some((index.min(5), words.to_owned(), now + NOTE));
}

/// The short note for a failed press (the error text is for the log).
pub fn short_error(press: Press, error: &str) -> String {
	let e = error.to_ascii_lowercase();
	if e.contains("nothing is playing") {
		"Nothing playing".into()
	} else if e.contains("only one output") {
		"Only one output".into()
	} else if e.contains("no window") {
		"No window".into()
	} else {
		match press {
			Press::PlayPause | Press::Next => "Player didn't answer".into(),
			Press::FlipOutput | Press::MuteSpeakers => "Sound device failed".into(),
			Press::ToggleMic => "Mic failed".into(),
			Press::TaskManager => "Couldn't open".into(),
			Press::Window(_) => "Couldn't switch".into(),
			Press::Nothing => String::new(),
		}
	}
}

/// The six key images for `page` (top row, then bottom row). `hud`: right-knob feedback images
/// for the bottom row.
pub fn images(page: Page, now: Instant, hud: Option<Vec<String>>) -> Vec<String> {
	let mut keys = page_images(page, now, hud);
	let mut failed = FAILED.lock().unwrap();
	match failed.as_ref() {
		Some((i, words, until)) if now < *until => keys[*i] = draw::note(words),
		Some(_) => *failed = None,
		None => {}
	}
	keys
}

fn page_images(page: Page, now: Instant, hud: Option<Vec<String>>) -> Vec<String> {
	let mut keys = match page {
		Page::AiDock => vec![draw::blank(); 6],
		Page::Stats => draw::stats_keys(&stats::snapshot(), now),
		Page::Media => draw::media_keys(&media::snapshot(), now),
		Page::Windows => draw::window_keys(&winlist::snapshot()),
	};
	if let Some(hud) = hud {
		for (k, image) in hud.into_iter().take(3).enumerate() {
			keys[3 + k] = image;
		}
	}
	keys
}

/// The top row while the page name shows.
pub fn banner_images(page: Page) -> Vec<String> {
	let on: Vec<Page> = {
		let guard = SWITCHER.lock().unwrap();
		let off = guard.as_ref().map(|s| s.off.clone()).unwrap_or_default();
		ORDER.iter().copied().filter(|p| !off.contains(p)).collect()
	};
	draw::banner(page, &on)
}

/// Fetch fresh data for the page that shows (blocking; call off the async runtime). Pages that
/// don't show stop their own polling (the nvidia-smi loop).
pub fn poll(page: Page) {
	if page != Page::Stats {
		stats::stop();
	}
	match page {
		Page::Stats => stats::poll(),
		Page::Media => media::poll(),
		Page::Windows => winlist::poll(),
		Page::AiDock => {}
	}
}

/// What a press on a page key does (index 0..6 in reading order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
	TaskManager,
	PlayPause,
	Next,
	FlipOutput,
	MuteSpeakers,
	ToggleMic,
	Window(usize),
	Nothing,
}

pub fn key_down(index: usize, now: Instant) {
	if let Some(slot) = DOWN_AT.lock().unwrap().get_mut(index) {
		*slot = Some(now);
	}
}

/// What a key release on `page` means. `held`: how long the key was down (None = unknown).
pub fn press_of(page: Page, index: usize, held: Option<Duration>) -> Press {
	match page {
		Page::AiDock => Press::Nothing,
		Page::Stats => Press::TaskManager,
		Page::Media => match index {
			0..=2 => Press::PlayPause,
			3 => Press::Next,
			4 if held.is_some_and(|h| h >= HOLD) => Press::MuteSpeakers,
			4 => Press::FlipOutput,
			_ => Press::ToggleMic,
		},
		Page::Windows => Press::Window(index),
	}
}

/// A key on a page was released (or pressed, for keys that act on press).
pub fn key_up(index: usize, now: Instant) -> Press {
	let down = DOWN_AT
		.lock()
		.unwrap()
		.get_mut(index)
		.and_then(Option::take);
	press_of(
		visible(),
		index,
		down.map(|d| now.saturating_duration_since(d)),
	)
}

/// Run a press (blocking: Windows calls). Returns a short note on failure.
pub fn run(press: Press) -> Result<(), String> {
	let r = match press {
		Press::TaskManager => stats::open_task_manager(),
		Press::PlayPause => media::play_pause(),
		Press::Next => media::next(),
		Press::FlipOutput => media::flip_output(),
		Press::MuteSpeakers => media::toggle_speaker_mute(),
		Press::ToggleMic => media::toggle_mic(),
		Press::Window(i) => winlist::activate_slot(i),
		Press::Nothing => Ok(()),
	};
	r.map_err(|e| format!("{e:#}"))
}

/// A press by name (the `pages press` CLI).
pub fn parse_press(name: &str, arg: Option<&String>) -> Option<Press> {
	Some(match name {
		"playpause" => Press::PlayPause,
		"next" => Press::Next,
		"output" => Press::FlipOutput,
		"speakers" => Press::MuteSpeakers,
		"mic" => Press::ToggleMic,
		"taskmgr" => Press::TaskManager,
		"window" => {
			winlist::poll();
			Press::Window(arg?.parse().ok()?)
		}
		_ => return None,
	})
}

/// Big knob turn on a page. True if the page used it.
pub fn big_turn(page: Page, ticks: i64, now: Instant) -> bool {
	match page {
		Page::Stats => {
			stats::cycle_window(ticks);
			true
		}
		Page::Media => {
			media::change_app_volume(ticks, now);
			true
		}
		Page::Windows => {
			winlist::move_selection(ticks);
			true
		}
		Page::AiDock => false,
	}
}

/// Big knob press on a page.
pub fn big_press(page: Page) -> Press {
	match page {
		Page::Stats => Press::TaskManager,
		Page::Media => Press::PlayPause,
		Page::Windows => winlist::selected_slot().map_or(Press::Nothing, Press::Window),
		Page::AiDock => Press::Nothing,
	}
}

/// `aideck-claude pages [dir]`: poll every page once (twice for CPU) and print what it shows;
/// with a dir, write the live key images there as SVG files. Checks the providers on this PC.
pub fn cli(dir: Option<&str>) -> i32 {
	stats::poll();
	std::thread::sleep(Duration::from_millis(1500));
	stats::poll();
	let s = stats::snapshot();
	stats::stop();
	println!(
		"stats: gpu {:?} no_gpu {} cpu {:?} ram {:?}",
		s.gpu, s.no_gpu, s.cpu_pct, s.ram
	);
	media::poll();
	let m = media::snapshot();
	match &m.track {
		Some(t) => println!(
			"media: {:?} by {:?} playing {} at {:?} app {:?} cover {} bytes",
			t.title,
			t.artist,
			t.playing,
			t.position,
			t.app,
			t.cover.as_ref().map_or(0, String::len)
		),
		None => println!("media: nothing playing"),
	}
	println!("media: output {:?} mic muted {:?}", m.output, m.mic_muted);
	let started = Instant::now();
	winlist::poll();
	let w = winlist::snapshot();
	println!("windows ({} ms):", started.elapsed().as_millis());
	for win in &w.shown {
		println!(
			"  {} | {} | thumb {} bytes{}",
			win.app,
			win.title,
			win.thumb.as_ref().map_or(0, String::len),
			if win.icon_only { " (icon)" } else { "" }
		);
	}
	if let Some(dir) = dir {
		let dir = std::path::Path::new(dir);
		if let Err(e) = std::fs::create_dir_all(dir) {
			eprintln!("{e}");
			return 1;
		}
		let now = Instant::now();
		for (page, keys) in [
			("stats", draw::stats_keys(&s, now)),
			("media", draw::media_keys(&m, now)),
			("windows", draw::window_keys(&w)),
		] {
			for (i, url) in keys.iter().enumerate() {
				let svg = url.strip_prefix("data:image/svg+xml,").unwrap_or(url);
				let _ = std::fs::write(
					dir.join(format!("live-{page}-{i}.svg")),
					percent_decode(svg),
				);
			}
		}
	}
	0
}

fn percent_decode(s: &str) -> Vec<u8> {
	let b = s.as_bytes();
	let mut out = Vec::with_capacity(b.len());
	let mut i = 0;
	while i < b.len() {
		if b[i] == b'%'
			&& let Some(v) = s
				.get(i + 1..i + 3)
				.and_then(|h| u8::from_str_radix(h, 16).ok())
		{
			out.push(v);
			i += 3;
			continue;
		}
		out.push(b[i]);
		i += 1;
	}
	out
}

/// Standard base64 (for images embedded in key SVGs).
pub fn base64(bytes: &[u8]) -> String {
	const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let b = [
			chunk[0],
			*chunk.get(1).unwrap_or(&0),
			*chunk.get(2).unwrap_or(&0),
		];
		let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
		out.push(T[(n >> 18) as usize & 63] as char);
		out.push(T[(n >> 12) as usize & 63] as char);
		out.push(if chunk.len() > 1 {
			T[(n >> 6) as usize & 63] as char
		} else {
			'='
		});
		out.push(if chunk.len() > 2 {
			T[n as usize & 63] as char
		} else {
			'='
		});
	}
	out
}

/// A 24-bit BMP from top-down BGRA pixels (thumbnails; the webview decodes BMP).
pub fn bmp(width: usize, height: usize, bgra: &[u8]) -> Vec<u8> {
	let row = (width * 3).div_ceil(4) * 4;
	let size = 54 + row * height;
	let mut out = Vec::with_capacity(size);
	out.extend_from_slice(b"BM");
	out.extend_from_slice(&(size as u32).to_le_bytes());
	out.extend_from_slice(&[0; 4]);
	out.extend_from_slice(&54u32.to_le_bytes());
	out.extend_from_slice(&40u32.to_le_bytes());
	out.extend_from_slice(&(width as i32).to_le_bytes());
	// Negative height = top-down rows.
	out.extend_from_slice(&(-(height as i32)).to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes());
	out.extend_from_slice(&24u16.to_le_bytes());
	out.extend_from_slice(&[0; 24]);
	for y in 0..height {
		let start = out.len();
		for x in 0..width {
			let p = (y * width + x) * 4;
			out.extend_from_slice(bgra.get(p..p + 3).unwrap_or(&[0, 0, 0]));
		}
		out.resize(start + row, 0);
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn t0() -> Instant {
		Instant::now()
	}

	#[test]
	fn turning_outside_page_mode_is_the_knobs_normal_job() {
		let now = t0();
		let mut s = Switcher::default();
		assert!(!s.turn(1, now), "volume, not a page change");
		assert_eq!(s.page(), Page::AiDock);
	}

	#[test]
	fn page_mode_cycles_in_order_and_wraps() {
		let now = t0();
		let mut s = Switcher::default();
		assert!(s.press(now));
		assert_eq!(
			s.banner(now),
			Some(Page::AiDock),
			"entering shows where you are"
		);
		let mut seen = Vec::new();
		for i in 1..=5 {
			assert!(s.turn(1, now + Duration::from_millis(i * 100)));
			seen.push(s.page());
		}
		assert_eq!(
			seen,
			[
				Page::Stats,
				Page::Media,
				Page::Windows,
				Page::AiDock,
				Page::Stats
			]
		);
		assert!(s.turn(-2, now + Duration::from_secs(1)));
		assert_eq!(s.page(), Page::Windows, "backwards wraps too");
	}

	#[test]
	fn second_press_leaves_page_mode_and_keeps_the_page() {
		let now = t0();
		let mut s = Switcher::default();
		s.press(now);
		s.turn(2, now);
		assert!(!s.press(now + Duration::from_millis(500)));
		assert!(!s.in_mode(now + Duration::from_millis(500)));
		assert_eq!(s.page(), Page::Media);
		assert_eq!(s.banner(now + Duration::from_millis(600)), None);
		assert!(!s.turn(1, now + Duration::from_millis(700)));
		assert_eq!(s.page(), Page::Media, "the turn went to volume");
	}

	#[test]
	fn page_mode_times_out_after_five_idle_seconds() {
		let now = t0();
		let mut s = Switcher::default();
		s.press(now);
		s.turn(1, now + Duration::from_secs(3));
		assert!(
			s.in_mode(now + Duration::from_secs(7)),
			"each turn restarts the clock"
		);
		assert!(!s.expire(now + Duration::from_secs(7)) || s.banner(now).is_none());
		assert!(!s.in_mode(now + Duration::from_secs(8)));
		assert!(s.expire(now + Duration::from_secs(8)));
		assert!(!s.expire(now + Duration::from_secs(9)), "once");
		assert_eq!(s.page(), Page::Stats, "the page stays");
		assert!(!s.turn(1, now + Duration::from_secs(9)));
		assert!(
			s.press(now + Duration::from_secs(10)),
			"a press after the timeout enters again"
		);
	}

	#[test]
	fn banner_lasts_about_a_second() {
		let now = t0();
		let mut s = Switcher::default();
		s.press(now);
		s.turn(1, now);
		assert_eq!(
			s.banner(now + Duration::from_millis(900)),
			Some(Page::Stats)
		);
		assert_eq!(s.banner(now + BANNER), None);
		assert!(s.expire(now + BANNER));
	}

	#[test]
	fn left_knob_goes_home() {
		let now = t0();
		let mut s = Switcher::default();
		assert!(!s.home(), "already home");
		s.press(now);
		s.turn(1, now);
		assert!(s.home());
		assert_eq!(s.page(), Page::AiDock);
		assert!(!s.in_mode(now));
	}

	#[test]
	fn pages_switched_off_are_skipped() {
		let now = t0();
		let mut s = Switcher::default();
		s.set_off(parse_off(
			&serde_json::json!({"pagesOff": ["media", "aidock", "nope"]}),
		));
		s.press(now);
		s.turn(1, now);
		s.turn(1, now);
		assert_eq!(s.page(), Page::Windows);
		s.set_off(vec![Page::Windows]);
		assert_eq!(s.page(), Page::AiDock, "current page switched off");
	}

	#[test]
	fn presses_per_page() {
		assert_eq!(press_of(Page::Stats, 5, None), Press::TaskManager);
		assert_eq!(press_of(Page::Media, 2, None), Press::PlayPause);
		assert_eq!(press_of(Page::Media, 3, None), Press::Next);
		assert_eq!(press_of(Page::Media, 4, None), Press::FlipOutput);
		assert_eq!(
			press_of(Page::Media, 4, Some(Duration::from_millis(800))),
			Press::MuteSpeakers
		);
		assert_eq!(press_of(Page::Media, 5, None), Press::ToggleMic);
		assert_eq!(press_of(Page::Windows, 4, None), Press::Window(4));
		assert_eq!(press_of(Page::AiDock, 0, None), Press::Nothing);
	}

	#[test]
	fn failed_press_shows_a_short_note() {
		assert_eq!(
			short_error(Press::PlayPause, "nothing is playing"),
			"Nothing playing"
		);
		assert_eq!(
			short_error(Press::FlipOutput, "only one output device"),
			"Only one output"
		);
		assert_eq!(
			short_error(Press::Next, "0x8000FFFF"),
			"Player didn't answer"
		);
		let now = t0();
		fail_note(9, "Nothing playing", now);
		let keys = images(Page::Stats, now, None);
		assert_eq!(
			keys[5],
			draw::note("Nothing playing"),
			"index clamps to the last key"
		);
		let later = images(Page::Stats, now + NOTE, None);
		assert_ne!(later[5], draw::note("Nothing playing"), "gone after NOTE");
	}

	#[test]
	fn base64_matches_rfc4648() {
		assert_eq!(base64(b""), "");
		assert_eq!(base64(b"f"), "Zg==");
		assert_eq!(base64(b"fo"), "Zm8=");
		assert_eq!(base64(b"foo"), "Zm9v");
		assert_eq!(base64(b"foobar"), "Zm9vYmFy");
	}

	#[test]
	fn bmp_rows_are_padded() {
		let px = vec![255u8; 3 * 2 * 4];
		let b = bmp(3, 2, &px);
		assert_eq!(&b[..2], b"BM");
		assert_eq!(b.len(), 54 + 12 * 2, "9 bytes per row padded to 12");
	}
}
