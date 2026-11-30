//! fork: Deck UX v2 pages for the AI Dock Claude plugin, built for you like the menu page
//! (deck_menu.rs): the "AI Dock" home page (layout Context: urgent sessions on top, actions for
//! the selected one below, round buttons Home / Talk / Next, knobs Steer / Browse / Volume) and
//! the "AI Dock Launchpad" (recent projects). The first time a deck connects, it is switched to
//! the home page once; after that your choice of profile sticks.

use super::deck_menu::{BACK, KNOB, NEXT, PREV, fill};

pub const HOME: &str = "AI Dock";
pub const LAUNCHPAD: &str = "AI Dock Launchpad";

const SLOT: &str = "com.guybnd.aideck.claude.homeslot";
const ACTS: [&str; 3] = ["com.guybnd.aideck.claude.homeaction1", "com.guybnd.aideck.claude.homeaction2", "com.guybnd.aideck.claude.homeaction3"];
const HOME_BUTTON: &str = "com.guybnd.aideck.claude.home";
const NEXT_BUTTON: &str = "com.guybnd.aideck.claude.next";
/// Optional plugin (needs CMake to build); its key is left empty when it isn't there.
const TALK: &str = "com.guybnd.aideck.whisper.ptt";
const STEER: &str = "com.guybnd.aideck.claude.steer";
const BROWSE: &str = "com.guybnd.aideck.claude.scroll";
const VOLUME: &str = "com.guybnd.aideck.claude.volume";
const LAUNCH_ITEM: &str = "com.guybnd.aideck.claude.launchitem";

/// Home page key `position`: top row = sessions, second row = three actions, bottom row (the
/// N3's round buttons) = Home, Talk, Next. Decks narrower than 3 keys get sessions only.
pub fn home_key(position: u8, rows: u8, columns: u8) -> Option<&'static str> {
	let (row, column) = (position / columns.max(1), position % columns.max(1));
	if row == 0 || columns < 3 {
		return Some(SLOT);
	}
	if row == 1 {
		return ACTS.get(column as usize).copied();
	}
	if row + 1 == rows {
		return [HOME_BUTTON, TALK, NEXT_BUTTON].get(column as usize).copied();
	}
	None
}

/// Home page knob `index` of `count`: on the N3 (3 knobs, big one in the middle) Steer / Browse /
/// Volume; otherwise Browse first.
pub fn home_slider(index: u8, count: usize) -> Option<&'static str> {
	let order: &[&'static str] = if count == 3 { &[STEER, BROWSE, VOLUME] } else { &[BROWSE, STEER, VOLUME] };
	order.get(index as usize).copied()
}

/// Launchpad: like the menu page, with project keys.
pub fn launchpad_key(position: u8, rows: u8, columns: u8) -> Option<&'static str> {
	Some(match super::deck_menu::key_action(position, rows, columns) {
		BACK => BACK,
		PREV => PREV,
		NEXT => NEXT,
		_ => LAUNCH_ITEM,
	})
}

/// Build `profile` (home or launchpad) if it's empty. Ok(true) = built now.
pub async fn ensure(device: &str, profile: &str) -> anyhow::Result<bool> {
	if profile == HOME {
		fill(device, HOME, &home_key, &home_slider).await
	} else {
		fill(device, LAUNCHPAD, &launchpad_key, &|_, _| Some(KNOB)).await
	}
}

fn marker_path() -> std::path::PathBuf {
	crate::shared::config_dir().join("fork-home-applied.json")
}

fn applied() -> Vec<String> {
	std::fs::read_to_string(marker_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Called when a deck registers (before its profile is loaded): the first time we see it, build
/// the home page and make it the selected profile.
pub async fn first_run(device: &str) {
	let mut done = applied();
	if done.iter().any(|d| d == device) {
		return;
	}
	if let Err(error) = ensure(device, HOME).await {
		// Plugin not loaded yet, …: try again next time the deck connects.
		log::warn!("AI Dock home page not set up yet: {error:#}");
		return;
	}
	let switched = crate::store::profiles::acquire_locks_mut().await.device_stores.set_selected_profile(device, HOME.to_owned());
	if let Err(error) = switched {
		log::warn!("couldn't select the AI Dock page: {error:#}");
		return;
	}
	done.push(device.to_owned());
	if let Err(error) = serde_json::to_string(&done)
		.map_err(anyhow::Error::from)
		.and_then(|t| std::fs::write(marker_path(), t).map_err(Into::into))
	{
		log::warn!("couldn't save the AI Dock first-run marker: {error:#}");
	}
	log::info!("switched {device} to the AI Dock home page (first run)");
	tokio::spawn(tell_editor(device.to_owned()));
}

/// The editor reads a new deck's selected profile and writes it back as soon as the deck is in
/// DEVICES, which can land after (and undo) the switch above. Send it the same `switch_profile`
/// event the application watcher uses, now and once more after it has settled.
async fn tell_editor(device: String) {
	use tauri::{Emitter, Manager};
	let emit = || {
		if let Some(window) = crate::APP_HANDLE.get().and_then(|app| app.get_webview_window("main")) {
			let _ = window.emit("switch_profile", serde_json::json!({ "device": device, "profile": HOME }));
		}
	};
	emit();
	tokio::time::sleep(std::time::Duration::from_secs(8)).await;
	if crate::store::profiles::DEVICE_STORES.write().await.get_selected_profile(&device).ok().as_deref() != Some(HOME) {
		log::info!("editor reset {device}'s page; switching it to the AI Dock home page again");
		emit();
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn n3_home_layout() {
		// Mirabox N3: 3x3, row 3 = the round buttons.
		let keys: Vec<_> = (0..9).map(|p| home_key(p, 3, 3)).collect();
		assert_eq!(
			keys,
			[
				Some(SLOT),
				Some(SLOT),
				Some(SLOT),
				Some(ACTS[0]),
				Some(ACTS[1]),
				Some(ACTS[2]),
				Some(HOME_BUTTON),
				Some(TALK),
				Some(NEXT_BUTTON)
			]
		);
		let knobs: Vec<_> = (0..3).map(|i| home_slider(i, 3)).collect();
		assert_eq!(knobs, [Some(STEER), Some(BROWSE), Some(VOLUME)], "big knob (middle) browses");
	}

	#[test]
	fn other_shapes() {
		// 5x3 Stream Deck: 5 sessions, 3 actions + 2 empty, Home/Talk/Next + 2 empty.
		assert_eq!(home_key(4, 3, 5), Some(SLOT));
		assert_eq!(home_key(7, 3, 5), Some(ACTS[2]));
		assert_eq!(home_key(8, 3, 5), None);
		assert_eq!(home_key(10, 3, 5), Some(HOME_BUTTON));
		assert_eq!(home_key(14, 3, 5), None);
		// 4x8 XL: rows 2-3 empty except actions and the bottom row.
		assert_eq!(home_key(16, 4, 8), None);
		assert_eq!(home_key(24, 4, 8), Some(HOME_BUTTON));
		// One row, or narrow decks: sessions only.
		assert_eq!(home_key(3, 1, 4), Some(SLOT));
		assert_eq!(home_key(3, 2, 2), Some(SLOT));
		assert_eq!(home_slider(0, 4), Some(BROWSE));
		assert_eq!(home_slider(3, 4), None);
	}

	#[test]
	fn launchpad_layout() {
		let keys: Vec<_> = (0..9).map(|p| launchpad_key(p, 3, 3).unwrap()).collect();
		assert_eq!(keys, [LAUNCH_ITEM, LAUNCH_ITEM, LAUNCH_ITEM, LAUNCH_ITEM, LAUNCH_ITEM, LAUNCH_ITEM, BACK, PREV, NEXT]);
	}
}
