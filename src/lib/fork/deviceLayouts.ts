// fork: per-device editor layouts. A layout places each key/encoder slot where it sits on the real hardware,
// instead of upstream's generic rows x columns grid. Slot indices stay the same as upstream (Keypad = row * columns + column,
// Encoder = encoder index), so existing profiles keep working. Add a deck by adding a layout to LAYOUTS.

// Structural subset of $lib/DeviceInfo, kept import-free so the module runs under `deno test` without Vite aliases.
export interface LayoutDevice {
	id: string;
	name: string;
	rows: number;
	columns: number;
	encoders: number;
}

export type Controller = "Keypad" | "Encoder";
/** lcd: key with a screen. button: physical button without a screen. knob: rotary encoder (rotate + press). */
export type Shape = "lcd" | "button" | "knob";

export interface LayoutItem {
	controller: Controller;
	position: number;
	shape: Shape;
	/** Centre of the item, in layout pixels. */
	x: number;
	y: number;
	/** Visual diameter / side length, in layout pixels. */
	size: number;
	/** Grid row/column used for arrow-key navigation, matching DeviceView's rows (keypad rows, then one encoder row). */
	navRow: number;
	navCol: number;
}

export interface DeviceLayout {
	id: string;
	width: number;
	height: number;
	items: LayoutItem[];
}

interface LayoutDefinition {
	id: string;
	matches: (device: LayoutDevice) => boolean;
	build: (device: LayoutDevice) => DeviceLayout;
}

// Upstream pitch: Key.svelte reserves a 132px box per slot and draws ~117px inside it.
const PITCH = 132;
const KEY = 117;

/**
 * Mirabox N3 family (incl. 6603:1003), as exposed by the opendeck-akp03 plugin (device ids "n3-<serial>"):
 * 3x3 keypad where rows 1-2 are LCD keys and row 3 is three round buttons without screens,
 * plus 3 encoders. Plugin encoder order: 0 = left small, 1 = middle/top big, 2 = right small.
 * Physical layout: keys on the left, knob cluster on the right (big knob on top, two small knobs under it).
 */
const mirabox_n3: LayoutDefinition = {
	id: "mirabox-n3",
	matches: (d) => d.id.startsWith("n3-") && d.rows == 3 && d.columns == 3 && d.encoders == 3,
	build: (d) => {
		const items: LayoutItem[] = [];
		for (let r = 0; r < d.rows; r++) {
			for (let c = 0; c < d.columns; c++) {
				const lcd = r < 2;
				items.push({
					controller: "Keypad",
					position: r * d.columns + c,
					shape: lcd ? "lcd" : "button",
					x: c * PITCH + PITCH / 2,
					y: r * PITCH + PITCH / 2,
					size: lcd ? KEY : 84,
					navRow: r,
					navCol: c,
				});
			}
		}
		const keysWidth = d.columns * PITCH;
		const gap = 28;
		const panel = 210;
		const cx = keysWidth + gap + panel / 2;
		const knobs: [number, number, number, number][] = [
			// [encoder index, x, y, size]
			[1, cx, 2 * PITCH * 0.47, 150],
			[0, cx - 56, 2 * PITCH + PITCH / 2, 96],
			[2, cx + 56, 2 * PITCH + PITCH / 2, 96],
		];
		for (const [position, x, y, size] of knobs) {
			items.push({ controller: "Encoder", position, shape: "knob", x, y, size, navRow: d.rows, navCol: position });
		}
		return { id: "mirabox-n3", width: keysWidth + gap + panel, height: d.rows * PITCH, items };
	},
};

export const LAYOUTS: LayoutDefinition[] = [mirabox_n3];

/** Returns the hardware layout for a device, or null to fall back to upstream's generic grid. */
export function findLayout(device: LayoutDevice): DeviceLayout | null {
	const def = LAYOUTS.find((l) => l.matches(device));
	if (!def) return null;
	const layout = def.build(device);
	// Items must come in keypad-then-encoder index order: DeviceView's arrow-key navigation walks cells in DOM order.
	layout.items.sort((a, b) => (a.navRow - b.navRow) || (a.navCol - b.navCol));
	return layout;
}

/** The slot context for `item` on `profile`. Call it with the ids in the template
 * (`slotContext(device.id, profile.id, item)`): Svelte only re-runs a template expression for
 * variables it can see there, so a helper that reads `profile` itself keeps the first page's
 * context after a page switch, and that page's keys never draw on the deck. */
export function slotContext(device: string, profile: string, item: LayoutItem): { device: string; profile: string; controller: Controller; position: number } {
	return { device, profile, controller: item.controller, position: item.position };
}
