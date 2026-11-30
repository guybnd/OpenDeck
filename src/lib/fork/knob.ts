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

/** What turning and pressing does, for actions that use the whole knob (AI Dock's own). */
const KNOB_HINTS: Record<string, string> = {
	"com.guybnd.aideck.claude.scroll": "↺↻ pick session · ● open",
	"com.guybnd.aideck.claude.steer": "↻ mode menu · ● pick / stop",
	"com.guybnd.aideck.claude.volume": "↺↻ volume · ● mute",
	"com.guybnd.aideck.claude.mic": "↺↻ mic level · ● mute",
	"com.guybnd.aideck.claude.menuknob": "↺↻ page · ● back",
	"com.guybnd.aideck.whisper.send": "tap: send · hold: say again",
};

/** Caption lines for a knob or round button on the deck picture: what it does at a glance. */
export function describeControl(instance: ActionInstance | null | undefined): string[] {
	if (!instance) return [];
	if (isKnob(instance)) {
		return KNOB_SLOTS.map((s) => {
			const child = slotChild(instance, s.id);
			return child ? `${s.glyph} ${child.action.name}` : null;
		}).filter((x): x is string => x != null);
	}
	if (instance.action.uuid == "com.guybnd.aideck.whisper.ptt") {
		const focused = (instance.settings as { target?: string } | null)?.target == "focused";
		return [instance.action.name, focused ? "→ where you're typing" : "→ selected session"];
	}
	const hint = KNOB_HINTS[instance.action.uuid];
	// One line per gesture so captions of neighbouring small knobs stay narrow.
	return hint ? [instance.action.name, ...hint.split(" · ")] : [instance.action.name];
}
