//! fork: "Needs you" menu page for the AI Dock Claude plugin. When that plugin asks to switch to
//! [`PROFILE`], we make sure the profile exists and is filled with its menu actions, so Guy never
//! builds it by hand. A profile he has edited (any key set) is left as it is.

use crate::shared::{ActionContext, ActionInstance, CATEGORIES, DEVICES};
use crate::store::profiles::acquire_locks_mut;

pub const PLUGIN: &str = "com.guybnd.aideck.claude.sdPlugin";
pub const PROFILE: &str = "AI Dock Menu";

const ITEM: &str = "com.guybnd.aideck.claude.menuitem";
pub(crate) const BACK: &str = "com.guybnd.aideck.claude.menuback";
pub(crate) const PREV: &str = "com.guybnd.aideck.claude.menuprev";
pub(crate) const NEXT: &str = "com.guybnd.aideck.claude.menunext";
pub(crate) const KNOB: &str = "com.guybnd.aideck.claude.menuknob";

/// Action for key `position`: the bottom row is Back, Previous page, Next page (on the Mirabox N3
/// that's the three round buttons); every other key shows a session. One-row decks get a Back key
/// last and no page keys (the knob pages).
pub fn key_action(position: u8, rows: u8, columns: u8) -> &'static str {
	let keys = rows as u16 * columns as u16;
	let position = position as u16;
	if rows <= 1 {
		return if position + 1 == keys { BACK } else { ITEM };
	}
	let bottom = (rows as u16 - 1) * columns as u16;
	match position.checked_sub(bottom) {
		Some(0) => BACK,
		Some(1) => PREV,
		Some(2) => NEXT,
		_ => ITEM,
	}
}

/// Called before a plugin's profile switch is passed to the UI.
pub async fn prepare(device: &str, profile: &str) {
	let result = match profile {
		PROFILE => ensure(device).await,
		super::deck_home::HOME | super::deck_home::LAUNCHPAD => super::deck_home::ensure(device, profile).await.map(|_| ()),
		_ => return,
	};
	if let Err(error) = result {
		log::warn!("{profile} profile: {error:#}");
	}
}

async fn ensure(device_id: &str) -> anyhow::Result<()> {
	fill(device_id, PROFILE, &|p, rows, columns| Some(key_action(p, rows, columns)), &|_, _| Some(KNOB), &|_, _, _| None)
		.await
		.map(|_| ())
}

/// Fill an empty profile: `key(position, rows, columns)` and `slider(index, count)` name the
/// action for each slot (None = leave empty). An action that isn't installed (e.g. the optional
/// push-to-talk plugin) leaves its slot empty. A profile with anything set is left alone.
/// Returns true if this call filled it.
pub(crate) async fn fill(
	device_id: &str,
	profile_id: &str,
	key: &(dyn Fn(u8, u8, u8) -> Option<&'static str> + Sync),
	slider: &(dyn Fn(u8, usize) -> Option<&'static str> + Sync),
	settings: &(dyn Fn(u8, u8, u8) -> Option<serde_json::Value> + Sync),
) -> anyhow::Result<bool> {
	let device = DEVICES.get(device_id).ok_or_else(|| anyhow::anyhow!("device {device_id} not found"))?.clone();
	let actions: Vec<crate::shared::Action> = CATEGORIES.read().await.values().flat_map(|c| c.actions.iter().cloned()).collect();
	let find = |uuid: &str| actions.iter().find(|a| a.uuid == uuid).cloned();
	// Our own plugin's actions must be loaded, or we'd build a half-empty page.
	if (0..device.rows as u16 * device.columns as u16)
		.filter_map(|p| key(p as u8, device.rows, device.columns))
		.any(|uuid| uuid.starts_with("com.guybnd.aideck.claude.") && find(uuid).is_none())
	{
		anyhow::bail!("AI Dock actions not registered yet");
	}

	let mut locks = acquire_locks_mut().await;
	let store = locks.profile_stores.get_profile_store_mut(&device, profile_id).await?;
	let profile = &mut store.value;
	if profile.keys.iter().chain(profile.sliders.iter()).any(Option::is_some) {
		return Ok(false);
	}
	let instance = |action, controller: &str, position: u8| new_instance(&device.id, profile_id, action, controller, position, None);
	let key_count = device.rows as usize * device.columns as usize;
	for (position, slot) in profile.keys.iter_mut().enumerate().take(key_count) {
		match key(position as u8, device.rows, device.columns).map(|uuid| (uuid, find(uuid))) {
			Some((_, Some(action))) => {
				let extra = settings(position as u8, device.rows, device.columns);
				*slot = Some(new_instance(&device.id, profile_id, action, "Keypad", position as u8, extra));
			}
			Some((uuid, None)) => log::info!("{profile_id}: {uuid} not installed, key {position} left empty"),
			None => {}
		}
	}
	let count = profile.sliders.len();
	for (position, slot) in profile.sliders.iter_mut().enumerate() {
		if let Some(action) = slider(position as u8, count).and_then(find) {
			*slot = Some(instance(action, "Encoder", position as u8));
		}
	}
	store.save()?;
	log::info!("built the {profile_id} profile for {device_id}");
	Ok(true)
}

/// An action instance for a page we build, with `settings` (default: none).
pub(crate) fn new_instance(device: &str, profile: &str, mut action: crate::shared::Action, controller: &str, position: u8, settings: Option<serde_json::Value>) -> ActionInstance {
	if controller == "Encoder" {
		let _ = crate::shared::initialise_encoder_layout(&mut action, None);
	}
	ActionInstance {
		states: action.states.clone(),
		action,
		context: ActionContext {
			device: device.to_owned(),
			profile: profile.to_owned(),
			controller: controller.to_owned(),
			position,
			index: 0,
		},
		current_state: 0,
		settings: settings.unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
		children: None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn n3_layout_puts_navigation_on_the_round_buttons() {
		// Mirabox N3: 3x3, row 3 = the round buttons.
		let roles: Vec<_> = (0..9).map(|p| key_action(p, 3, 3)).collect();
		assert_eq!(roles, [ITEM, ITEM, ITEM, ITEM, ITEM, ITEM, BACK, PREV, NEXT]);
	}

	#[test]
	fn other_shapes() {
		// 5x3 Stream Deck: last row Back, Prev, Next, then two more session keys.
		assert_eq!(key_action(10, 3, 5), BACK);
		assert_eq!(key_action(13, 3, 5), ITEM);
		assert_eq!(key_action(4, 3, 5), ITEM);
		// One row: Back is the last key.
		assert_eq!(key_action(3, 1, 4), BACK);
		assert_eq!(key_action(0, 1, 4), ITEM);
	}
}
