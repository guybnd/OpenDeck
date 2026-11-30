//! fork: three-slot knobs. A knob (encoder) can hold the built-in "Knob" parent action, whose children are
//! ordinary actions bound to slots: turn left (`ccw`), press, turn right (`cw`). Turning fires the slot's
//! action once per tick as keyDown + keyUp; pressing sends keyDown / keyUp on dialDown / dialUp.
//! Children can be any non-parent action, Keypad-only ones included. `settings.slots` is a list of slot
//! names parallel to `children` (same idea as Multi Action's `delays`), so it survives moves and copies.

use crate::events::frontend::Error;
use crate::shared::{Action, ActionContext, ActionInstance, Context};
use crate::store::profiles::{acquire_locks, acquire_locks_mut, get_slot, get_slot_mut, save_profile_now};

use serde::Serialize;
use tauri::command;

pub const KNOB_UUID: &str = "aideck.knob";
pub const SLOTS: [&str; 3] = ["ccw", "press", "cw"];

/// Actions that hold children: upstream's Multi / Toggle Action plus our Knob.
pub fn is_parent(uuid: &str) -> bool {
	matches!(uuid, "opendeck.multiaction" | "opendeck.toggleaction" | KNOB_UUID)
}

pub fn knob_action() -> Action {
	serde_json::from_value(serde_json::json!({
		"name": "Knob",
		"icon": "opendeck/knob.png",
		"plugin": "opendeck",
		"uuid": KNOB_UUID,
		"tooltip": "Separate actions for turn left, press and turn right",
		"controllers": [ "Encoder" ],
		"states": [ { "image": "opendeck/knob.png" } ],
		"supported_in_multi_actions": false,
		"visible_in_action_list": false
	}))
	.unwrap()
}

/// Slot name for each child, parallel to `children`. Missing entries read as no slot.
fn slots(settings: &serde_json::Value) -> Vec<String> {
	settings
		.get("slots")
		.and_then(|v| v.as_array())
		.map(|a| a.iter().map(|v| v.as_str().unwrap_or_default().to_owned()).collect())
		.unwrap_or_default()
}

fn set_slots(settings: &mut serde_json::Value, slots: Vec<String>) {
	if !settings.is_object() {
		*settings = serde_json::Value::Object(serde_json::Map::new());
	}
	settings.as_object_mut().unwrap().insert("slots".to_owned(), serde_json::json!(slots));
}

/// Index into `children` of the child bound to `slot`.
pub fn slot_index(instance: &ActionInstance, slot: &str) -> Option<usize> {
	let children = instance.children.as_ref()?;
	slots(&instance.settings).iter().position(|s| s == slot).filter(|i| *i < children.len())
}

pub fn slot_child<'a>(instance: &'a ActionInstance, slot: &str) -> Option<&'a ActionInstance> {
	slot_index(instance, slot).and_then(|i| instance.children.as_ref()?.get(i))
}

/// Keep `settings.slots` in step after upstream's remove_instance drops child `index` of a parent.
/// Takes the parent's uuid and settings (not the instance) so callers can hold a borrow of its children.
pub fn on_child_removed(parent_uuid: &str, settings: &mut serde_json::Value, index: usize) {
	if parent_uuid != KNOB_UUID {
		return;
	}
	let mut s = slots(settings);
	if index < s.len() {
		s.remove(index);
	}
	set_slots(settings, s);
}

pub fn rotate_slot(ticks: i16) -> &'static str {
	if ticks < 0 { "ccw" } else { "cw" }
}

fn new_knob(context: &Context) -> ActionInstance {
	let action = knob_action();
	ActionInstance {
		states: action.states.clone(),
		action,
		context: ActionContext::from_context(context.clone(), 0),
		current_state: 0,
		settings: serde_json::json!({ "slots": [] }),
		children: Some(vec![]),
	}
}

/// Put `action` in `slot` of `knob`, replacing what was there. Returns the new child and the one it replaced.
pub(crate) fn place(knob: &mut ActionInstance, context: &Context, slot: &str, action: Action) -> (ActionInstance, Option<ActionInstance>) {
	let removed = slot_index(knob, slot).map(|i| {
		let old = knob.children.as_mut().unwrap().remove(i);
		on_child_removed(KNOB_UUID, &mut knob.settings, i);
		old
	});
	let children = knob.children.get_or_insert_with(Vec::new);
	let index = children.iter().map(|c| c.context.index).max().unwrap_or(0) + 1;
	let child = ActionInstance {
		states: action.states.clone(),
		action,
		context: ActionContext::from_context(context.clone(), index),
		current_state: 0,
		settings: serde_json::Value::Object(serde_json::Map::new()),
		children: None,
	};
	children.push(child.clone());
	let mut s = slots(&knob.settings);
	s.resize(children.len() - 1, String::new());
	s.push(slot.to_owned());
	set_slots(&mut knob.settings, s);
	(child, removed)
}

/// Put `action` in `slot` of the knob at `context`, making the Knob parent first if the knob is empty.
/// Returns the updated knob, or None if the knob holds a whole-knob action (clear it first).
#[command]
pub async fn set_knob_slot(context: Context, slot: String, action: Action) -> Result<Option<ActionInstance>, Error> {
	if context.controller != "Encoder" || !SLOTS.contains(&slot.as_str()) || is_parent(&action.uuid) {
		return Ok(None);
	}

	let mut locks = acquire_locks_mut().await;
	let entry = get_slot_mut(&context, &mut locks).await?;
	if entry.is_none() {
		*entry = Some(new_knob(&context));
	}
	let Some(knob) = entry.as_mut().filter(|k| k.action.uuid == KNOB_UUID) else {
		return Ok(None);
	};
	let (child, removed) = place(knob, &context, &slot, action);
	let result = knob.clone();
	save_profile_now(&context.device, &mut locks).await?;
	drop(locks);

	if let Some(old) = removed {
		let _ = crate::events::outbound::will_appear::will_disappear(&old, false).await;
	}
	let _ = crate::events::outbound::will_appear::will_appear(&child).await;

	let locks = acquire_locks().await;
	Ok(get_slot(&context, &locks).await?.clone().or(Some(result)))
}

#[derive(Serialize)]
struct KeyEvent {
	event: &'static str,
	action: String,
	context: ActionContext,
	device: String,
	payload: crate::events::outbound::GenericInstancePayload,
}

async fn send_key(child: &ActionInstance, event: &'static str) -> Result<(), anyhow::Error> {
	crate::events::outbound::send_to_plugin(
		&child.action.plugin,
		&KeyEvent {
			event,
			action: child.action.uuid.clone(),
			context: child.context.clone(),
			device: child.context.device.clone(),
			payload: crate::events::outbound::GenericInstancePayload::new(child),
		},
	)
	.await
}

/// Turn: fire the turn slot's action once per tick.
pub async fn rotate(knob: &ActionInstance, ticks: i16) -> Result<(), anyhow::Error> {
	let Some(child) = slot_child(knob, rotate_slot(ticks)).cloned() else { return Ok(()) };
	for _ in 0..ticks.unsigned_abs() {
		send_key(&child, "keyDown").await?;
		send_key(&child, "keyUp").await?;
	}
	Ok(())
}

/// Press / release: forward to the press slot's action as keyDown / keyUp.
pub async fn press(knob: &ActionInstance, down: bool) -> Result<(), anyhow::Error> {
	let Some(child) = slot_child(knob, "press").cloned() else { return Ok(()) };
	send_key(&child, if down { "keyDown" } else { "keyUp" }).await
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ctx() -> Context {
		Context {
			device: "n3-test".to_owned(),
			profile: "Default".to_owned(),
			controller: "Encoder".to_owned(),
			position: 1,
		}
	}

	fn action(uuid: &str) -> Action {
		serde_json::from_value(serde_json::json!({ "name": uuid, "uuid": uuid, "plugin": "p", "states": [ {} ] })).unwrap()
	}

	#[test]
	fn knob_is_parent() {
		assert!(is_parent(KNOB_UUID));
		assert!(is_parent("opendeck.multiaction"));
		assert!(!is_parent("com.example.a"));
		assert_eq!(knob_action().uuid, KNOB_UUID);
	}

	#[test]
	fn rotate_direction() {
		assert_eq!(rotate_slot(-3), "ccw");
		assert_eq!(rotate_slot(1), "cw");
	}

	#[test]
	fn place_fills_and_replaces_slots() {
		let mut knob = new_knob(&ctx());
		place(&mut knob, &ctx(), "cw", action("a.next"));
		place(&mut knob, &ctx(), "press", action("a.open"));
		place(&mut knob, &ctx(), "ccw", action("a.prev"));
		assert_eq!(slot_child(&knob, "cw").unwrap().action.uuid, "a.next");
		assert_eq!(slot_child(&knob, "press").unwrap().action.uuid, "a.open");
		assert_eq!(slot_child(&knob, "ccw").unwrap().action.uuid, "a.prev");

		let (child, removed) = place(&mut knob, &ctx(), "cw", action("a.vol"));
		assert_eq!(removed.unwrap().action.uuid, "a.next");
		assert_eq!(knob.children.as_ref().unwrap().len(), 3);
		assert_eq!(slot_child(&knob, "cw").unwrap().action.uuid, "a.vol");
		assert_eq!(slot_child(&knob, "ccw").unwrap().action.uuid, "a.prev");
		// child indices stay unique so contexts don't collide
		let mut idx: Vec<u16> = knob.children.as_ref().unwrap().iter().map(|c| c.context.index).collect();
		idx.sort();
		idx.dedup();
		assert_eq!(idx.len(), 3);
		assert_eq!(child.context.index, 4);
		assert_eq!(child.context.controller, "Encoder");
	}

	#[test]
	fn removing_a_child_keeps_slots_aligned() {
		let mut knob = new_knob(&ctx());
		place(&mut knob, &ctx(), "ccw", action("a.prev"));
		place(&mut knob, &ctx(), "press", action("a.open"));
		place(&mut knob, &ctx(), "cw", action("a.next"));
		knob.children.as_mut().unwrap().remove(0);
		on_child_removed(KNOB_UUID, &mut knob.settings, 0);
		assert!(slot_child(&knob, "ccw").is_none());
		assert_eq!(slot_child(&knob, "press").unwrap().action.uuid, "a.open");
		assert_eq!(slot_child(&knob, "cw").unwrap().action.uuid, "a.next");
	}

	#[test]
	fn missing_or_bad_slots_setting_is_safe() {
		let mut knob = new_knob(&ctx());
		knob.children.as_mut().unwrap().push(new_knob(&ctx()));
		knob.settings = serde_json::Value::Null;
		assert!(slot_child(&knob, "cw").is_none());
		knob.settings = serde_json::json!({ "slots": ["cw", "press", "ccw"] }); // longer than children
		assert!(slot_child(&knob, "press").is_none());
		assert!(slot_child(&knob, "cw").is_some());
	}
}
