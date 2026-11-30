//! fork: "Needs you" menu page for the AI Dock Claude plugin. When that plugin asks to switch to
//! [`PROFILE`], we make sure the profile exists and is filled with its menu actions, so Guy never
//! builds it by hand. A profile he has edited (any key set) is left as it is.

use crate::shared::{ActionContext, ActionInstance, CATEGORIES, DEVICES};
use crate::store::profiles::acquire_locks_mut;

pub const PLUGIN: &str = "com.guybnd.aideck.claude.sdPlugin";
pub const PROFILE: &str = "AI Dock Menu";

const ITEM: &str = "com.guybnd.aideck.claude.menuitem";
const BACK: &str = "com.guybnd.aideck.claude.menuback";
const PREV: &str = "com.guybnd.aideck.claude.menuprev";
const NEXT: &str = "com.guybnd.aideck.claude.menunext";
const KNOB: &str = "com.guybnd.aideck.claude.menuknob";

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
	if profile != PROFILE {
		return;
	}
	if let Err(error) = ensure(device).await {
		log::warn!("AI Dock menu profile: {error:#}");
	}
}

async fn ensure(device_id: &str) -> anyhow::Result<()> {
	let device = DEVICES.get(device_id).ok_or_else(|| anyhow::anyhow!("device {device_id} not found"))?.clone();
	let actions: Vec<crate::shared::Action> = CATEGORIES.read().await.values().flat_map(|c| c.actions.iter().cloned()).collect();
	let find = |uuid: &str| actions.iter().find(|a| a.uuid == uuid).cloned().ok_or_else(|| anyhow::anyhow!("action {uuid} not registered"));

	let mut locks = acquire_locks_mut().await;
	let store = locks.profile_stores.get_profile_store_mut(&device, PROFILE).await?;
	let profile = &mut store.value;
	if profile.keys.iter().chain(profile.sliders.iter()).any(Option::is_some) {
		return Ok(());
	}
	let instance = |mut action: crate::shared::Action, controller: &str, position: u8| -> anyhow::Result<ActionInstance> {
		if controller == "Encoder" {
			let _ = crate::shared::initialise_encoder_layout(&mut action, None);
		}
		Ok(ActionInstance {
			states: action.states.clone(),
			action,
			context: ActionContext {
				device: device.id.clone(),
				profile: PROFILE.to_owned(),
				controller: controller.to_owned(),
				position,
				index: 0,
			},
			current_state: 0,
			settings: serde_json::Value::Object(serde_json::Map::new()),
			children: None,
		})
	};
	let key_count = device.rows as usize * device.columns as usize;
	for (position, slot) in profile.keys.iter_mut().enumerate().take(key_count) {
		let action = find(key_action(position as u8, device.rows, device.columns))?;
		*slot = Some(instance(action, "Keypad", position as u8)?);
	}
	for (position, slot) in profile.sliders.iter_mut().enumerate() {
		*slot = Some(instance(find(KNOB)?, "Encoder", position as u8)?);
	}
	store.save()?;
	log::info!("built the AI Dock menu profile for {device_id}");
	Ok(())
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
