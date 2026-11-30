//! fork: tray companion (redesign C). Left-click the tray icon for a small panel (sessions, usage,
//! shortcuts). While the main window isn't in front, a held permission prompt pops an always-on-top
//! approval window in the corner of the screen; it hides itself once the prompt is answered or gone.
//! Both windows are SvelteKit routes (`src/routes/popup`, `src/routes/tray`) fed by the same session
//! feed as Mission Control (fork/feed.rs).

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, command};

pub const POPUP: &str = "popup";
pub const PANEL: &str = "tray";
const POPUP_SIZE: (f64, f64) = (440.0, 170.0);
const PANEL_SIZE: (f64, f64) = (360.0, 520.0);
/// Gap from the screen edge / tray icon, logical px.
const MARGIN: f64 = 12.0;

static POPUP_ON: AtomicBool = AtomicBool::new(true);
/// Prompt ids the popup already showed (a dismissed prompt doesn't pop again).
static SEEN: Mutex<Option<HashSet<u64>>> = Mutex::new(None);

fn settings_path() -> std::path::PathBuf {
	crate::shared::config_dir().join("fork-companion.json")
}

/// Read the saved popup setting (default on).
pub fn load() {
	let on = std::fs::read_to_string(settings_path())
		.ok()
		.and_then(|t| serde_json::from_str::<Value>(&t).ok())
		.and_then(|v| v.get("popup").and_then(Value::as_bool))
		.unwrap_or(true);
	POPUP_ON.store(on, Ordering::Relaxed);
}

#[command]
pub fn fork_companion_get() -> Value {
	json!({ "popup": POPUP_ON.load(Ordering::Relaxed) })
}

#[command]
pub fn fork_companion_set(app: AppHandle, popup: bool) -> Result<(), String> {
	POPUP_ON.store(popup, Ordering::Relaxed);
	if !popup && let Some(w) = app.get_webview_window(POPUP) {
		let _ = w.hide();
	}
	std::fs::write(settings_path(), json!({ "popup": popup }).to_string()).map_err(|e| e.to_string())
}

/// "Later" on the popup: hide it; the prompts it showed won't pop again.
#[command]
pub fn fork_popup_hide(app: AppHandle) {
	if let Some(w) = app.get_webview_window(POPUP) {
		let _ = w.hide();
	}
}

/// Bring the main window up on a tab ("sessions" or "deck"), closing the tray panel.
#[command]
pub fn fork_show_main(app: AppHandle, tab: Option<String>) -> Result<(), String> {
	if let Some(w) = app.get_webview_window(PANEL) {
		let _ = w.hide();
	}
	let main = app.get_webview_window("main").ok_or("no main window")?;
	main.show().and_then(|_| main.unminimize()).and_then(|_| main.set_focus()).map_err(|e| e.to_string())?;
	if let Some(tab) = tab {
		let _ = app.emit_to("main", "fork://tab", tab);
	}
	Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum PopupStep {
	Show,
	Hide,
	Keep,
}

/// What the popup should do for the prompts now held.
pub fn popup_step(pending: &[u64], seen: &HashSet<u64>, visible: bool, main_in_front: bool) -> PopupStep {
	if pending.is_empty() {
		return if visible { PopupStep::Hide } else { PopupStep::Keep };
	}
	if main_in_front {
		// Mission Control shows them; a popup over it would only cover the board.
		return if visible { PopupStep::Hide } else { PopupStep::Keep };
	}
	if !visible && pending.iter().any(|id| !seen.contains(id)) {
		PopupStep::Show
	} else {
		PopupStep::Keep
	}
}

fn build(app: &AppHandle, label: &str, (w, h): (f64, f64)) -> tauri::Result<WebviewWindow> {
	if let Some(window) = app.get_webview_window(label) {
		return Ok(window);
	}
	WebviewWindowBuilder::new(app, label, WebviewUrl::App(label.into()))
		.title("AI Dock")
		.inner_size(w, h)
		.resizable(false)
		.decorations(false)
		.always_on_top(true)
		.skip_taskbar(true)
		.visible(false)
		.focused(false)
		.build()
}

/// Top-left corner for a window of `size` (physical) placed in the bottom-right of the work area.
pub fn corner(area_pos: (i32, i32), area_size: (u32, u32), size: (u32, u32), margin: i32) -> (i32, i32) {
	(area_pos.0 + area_size.0 as i32 - size.0 as i32 - margin, area_pos.1 + area_size.1 as i32 - size.1 as i32 - margin)
}

/// Top-left corner for the tray panel: centred over the icon, above it (or below if the taskbar is on top),
/// kept inside the work area.
pub fn above_icon(icon: (i32, i32, u32, u32), area_pos: (i32, i32), area_size: (u32, u32), size: (u32, u32), margin: i32) -> (i32, i32) {
	let (ix, iy, iw, ih) = icon;
	let x = ix + iw as i32 / 2 - size.0 as i32 / 2;
	let mut y = iy - size.1 as i32 - margin;
	if y < area_pos.1 {
		y = iy + ih as i32 + margin;
	}
	let max_x = area_pos.0 + area_size.0 as i32 - size.0 as i32 - margin;
	let max_y = area_pos.1 + area_size.1 as i32 - size.1 as i32 - margin;
	(
		x.clamp(area_pos.0 + margin, max_x.max(area_pos.0 + margin)),
		y.clamp(area_pos.1 + margin, max_y.max(area_pos.1 + margin)),
	)
}

/// The primary monitor's work area (physical px) and scale.
struct Area {
	pos: (i32, i32),
	size: (u32, u32),
	scale: f64,
}

fn work_area(app: &AppHandle) -> Option<Area> {
	let monitor = app.primary_monitor().ok().flatten()?;
	let area = monitor.work_area();
	Some(Area {
		pos: (area.position.x, area.position.y),
		size: (area.size.width, area.size.height),
		scale: monitor.scale_factor(),
	})
}

fn show_popup(app: &AppHandle) -> tauri::Result<()> {
	let window = build(app, POPUP, POPUP_SIZE)?;
	if let Some(Area { pos, size, scale }) = work_area(app) {
		let w = (POPUP_SIZE.0 * scale) as u32;
		let h = (POPUP_SIZE.1 * scale) as u32;
		let (x, y) = corner(pos, size, (w, h), (MARGIN * scale) as i32);
		window.set_size(PhysicalSize::new(w, h))?;
		window.set_position(PhysicalPosition::new(x, y))?;
	}
	window.show()?;
	window.set_always_on_top(true)
}

/// Left click on the tray icon: open or close the panel next to it.
pub fn toggle_panel(app: &AppHandle, rect: tauri::Rect) {
	let shown = app.get_webview_window(PANEL).is_some_and(|w| w.is_visible().unwrap_or(false));
	let just_closed = BLUR_HIDDEN.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(400));
	if shown || just_closed {
		if let Some(w) = app.get_webview_window(PANEL) {
			let _ = w.hide();
		}
		return;
	}
	let Ok(window) = build(app, PANEL, PANEL_SIZE) else {
		log::warn!("tray panel window failed");
		return;
	};
	if let Some(Area { pos, size, scale }) = work_area(app) {
		let icon_pos = rect.position.to_physical::<i32>(scale);
		let icon_size = rect.size.to_physical::<u32>(scale);
		let w = (PANEL_SIZE.0 * scale) as u32;
		let h = (PANEL_SIZE.1 * scale) as u32;
		let (x, y) = above_icon((icon_pos.x, icon_pos.y, icon_size.width, icon_size.height), pos, size, (w, h), (MARGIN * scale) as i32);
		let _ = window.set_size(PhysicalSize::new(w, h));
		let _ = window.set_position(PhysicalPosition::new(x, y));
	}
	let _ = window.show();
	let _ = window.set_focus();
}

/// When the panel last closed because it lost focus. Clicking the tray icon to close it also takes its
/// focus first, so a click right after that must not open it again.
static BLUR_HIDDEN: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// The tray panel closes when you click elsewhere.
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
	if window.label() == PANEL && matches!(event, WindowEvent::Focused(false)) && window.is_visible().unwrap_or(false) {
		let _ = window.hide();
		*BLUR_HIDDEN.lock().unwrap() = Some(std::time::Instant::now());
	}
}

fn main_in_front(app: &AppHandle) -> bool {
	app.get_webview_window("main")
		.is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

/// Watch the feed in the background and pop the approval window when a prompt is held.
/// While the main window isn't in front this also tells the plugin someone can answer (watch=1),
/// so prompts are held for the popup like they are for the deck keys.
pub fn spawn(app: AppHandle) {
	load();
	tauri::async_runtime::spawn(async move {
		let mut tick = tokio::time::interval(Duration::from_millis(1000));
		loop {
			tick.tick().await;
			if !POPUP_ON.load(Ordering::Relaxed) {
				continue;
			}
			let front = main_in_front(&app);
			let Ok(feed) = crate::fork::feed::fork_feed(u64::MAX, !front).await else {
				continue;
			};
			let pending: Vec<u64> = feed["pending"].as_array().map(|a| a.iter().filter_map(|p| p["id"].as_u64()).collect()).unwrap_or_default();
			let visible = app.get_webview_window(POPUP).is_some_and(|w| w.is_visible().unwrap_or(false));
			let step = {
				let mut seen = SEEN.lock().unwrap();
				let seen = seen.get_or_insert_with(HashSet::new);
				let step = popup_step(&pending, seen, visible, front);
				if step == PopupStep::Show {
					seen.extend(pending.iter().copied());
				}
				// Ids only grow; forget the answered ones.
				seen.retain(|id| pending.contains(id));
				step
			};
			match step {
				PopupStep::Show => {
					if let Err(error) = show_popup(&app) {
						log::warn!("approval popup: {error}");
					}
				}
				PopupStep::Hide => fork_popup_hide(app.clone()),
				PopupStep::Keep => {}
			}
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn popup_shows_new_prompts_once() {
		let mut seen = HashSet::new();
		assert_eq!(popup_step(&[], &seen, false, false), PopupStep::Keep);
		assert_eq!(popup_step(&[], &seen, true, false), PopupStep::Hide, "answered: hide");
		assert_eq!(popup_step(&[1], &seen, false, false), PopupStep::Show);
		assert_eq!(popup_step(&[1], &seen, false, true), PopupStep::Keep, "Mission Control in front");
		assert_eq!(popup_step(&[1], &seen, true, true), PopupStep::Hide);
		seen.insert(1);
		assert_eq!(popup_step(&[1], &seen, false, false), PopupStep::Keep, "dismissed: stay hidden");
		assert_eq!(popup_step(&[1, 2], &seen, false, false), PopupStep::Show, "a new prompt pops again");
		assert_eq!(popup_step(&[1, 2], &seen, true, false), PopupStep::Keep);
	}

	#[test]
	fn placement() {
		// 1920x1040 work area (taskbar at the bottom), 440x210 popup, 12px margin.
		assert_eq!(corner((0, 0), (1920, 1040), (440, 210), 12), (1468, 818));
		// Tray icon near the bottom-right: panel sits above it, clamped inside the screen.
		assert_eq!(above_icon((1880, 1045, 24, 24), (0, 0), (1920, 1040), (360, 520), 12), (1548, 508));
		// Taskbar on top: panel goes below the icon.
		assert_eq!(above_icon((900, 4, 24, 24), (0, 40), (1920, 1040), (360, 520), 12), (732, 52));
	}
}
