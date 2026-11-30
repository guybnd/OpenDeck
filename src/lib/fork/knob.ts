// fork: three-slot knobs (turn left / press / turn right). Mirrors src-tauri/src/fork/knob.rs.
// A knob holding the built-in Knob action keeps one child per slot; settings.slots names each child's slot.
import type { ActionInstance } from "../ActionInstance.ts";

export const KNOB_UUID = "aideck.knob";

export type KnobSlot = "ccw" | "press" | "cw";
export const KNOB_SLOTS: { id: KnobSlot; label: string; glyph: string }[] = [
	{ id: "ccw", label: "Turn left", glyph: "↺" },
	{ id: "press", label: "Press", glyph: "●" },
	{ id: "cw", label: "Turn right", glyph: "↻" },
];

/** Actions that hold child actions; none of these can go in a knob slot. */
export function isParent(uuid: string): boolean {
	return uuid == "opendeck.multiaction" || uuid == "opendeck.toggleaction" || uuid == KNOB_UUID;
}

export function isKnob(instance: ActionInstance | null | undefined): boolean {
	return instance?.action.uuid == KNOB_UUID;
}

/** The child bound to `slot`, if any. */
export function slotChild(instance: ActionInstance | null | undefined, slot: KnobSlot): ActionInstance | null {
	if (!isKnob(instance) || !instance!.children) return null;
	const slots: unknown = instance!.settings?.slots;
	if (!Array.isArray(slots)) return null;
	const index = slots.indexOf(slot);
	return index >= 0 && index < instance!.children.length ? instance!.children[index] : null;
}
