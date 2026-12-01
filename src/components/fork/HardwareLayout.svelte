<script lang="ts">
	// fork: draws a device the way the real hardware looks, using a layout from $lib/fork/deviceLayouts.
	// Slot handling (drag/drop/paste) stays in DeviceView and is passed in, so behaviour matches the upstream grid.
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { DeviceLayout, LayoutItem } from "$lib/fork/deviceLayouts";
	import type { Profile } from "$lib/Profile";
	import type { CopiedItem } from "$lib/propertyInspector";

	import Key from "../Key.svelte";

	import ArrowClockwise from "phosphor-svelte/lib/ArrowClockwise";
	import ArrowCounterClockwise from "phosphor-svelte/lib/ArrowCounterClockwise";
	import ArrowsCounterClockwise from "phosphor-svelte/lib/ArrowsCounterClockwise";
	import HandTap from "phosphor-svelte/lib/HandTap";

	import { describeControl } from "$lib/fork/knob";

	import { t } from "$lib/i18n";

	export let device: DeviceInfo;
	export let profile: Profile;
	export let layout: DeviceLayout;
	export let focusedRow: number;
	export let focusedCol: number;
	export let handleDragOver: (event: DragEvent) => void;
	export let handleDrop: (event: DragEvent, controller: string, position: number) => void;
	export let handleDragStart: (event: DragEvent, controller: string, position: number) => void;
	export let handlePaste: (item: CopiedItem, destination: Context) => Promise<void>;

	// Key.svelte reserves a 132px box and draws ~116.7px (144px canvas + border, scaled by 112/144) at scale 1.
	const BOX = 132;
	const DRAWN = (144 + 6) * (112 / 144);
	const PAD = 16;
	let available = 0;
	$: fit = available > 0 ? Math.min(1, available / (layout.width + PAD * 2)) : 1;
	// Captions are counter-scaled so they stay ~11px on screen when the layout shrinks (capped so they still fit).
	$: captionFont = Math.min(14, 11 / fit);
	// Extra room under the bottom row: captions under round buttons/knobs run up to four lines.
	$: CAPTION_PAD = Math.ceil(4 * 1.3 * captionFont) + 6;

	// Gesture glyphs render as icons: the arrow characters draw badly in most UI fonts.
	const GESTURE: Record<string, typeof HandTap> = { "↺↻": ArrowsCounterClockwise, "↺": ArrowCounterClockwise, "↻": ArrowClockwise, "●": HandTap };
	function gesture(line: string): { icon: typeof HandTap | null; text: string } {
		const m = line.match(/^(↺↻|↺|↻|●)\s*(.*)$/);
		return m ? { icon: GESTURE[m[1]], text: m[2] } : { icon: null, text: line };
	}

	function context(item: LayoutItem): Context {
		return { device: device.id, profile: profile.id, controller: item.controller, position: item.position };
	}

	function label(item: LayoutItem): string {
		if (item.controller == "Encoder") return `${$t("device_view.encoder")} ${item.position + 1}`;
		return `${$t("device_view.key")} ${String.fromCharCode(65 + item.navRow)}${item.navCol + 1}`;
	}

	// Knobs and round buttons have no screen: say what they do under them.
	function caption(item: LayoutItem, profile: Profile): string[] {
		if (item.shape == "lcd") return [];
		const instance = item.controller == "Encoder" ? profile.sliders[item.position] : profile.keys[item.position];
		return describeControl(instance);
	}

	function place(item: LayoutItem): string {
		return `left: ${item.x - BOX / 2}px; top: ${item.y - BOX / 2}px; width: ${BOX}px; height: ${BOX}px;`;
	}
</script>

<!-- -mx-12 reclaims most of DeviceView's px-16 gutter so the layout can draw larger in narrow windows. -->
<div class="-mx-12 w-[calc(100%+6rem)] flex justify-center" bind:clientWidth={available}>
	<div style={`width: ${(layout.width + PAD * 2) * fit}px; height: ${(layout.height + PAD * 2 + CAPTION_PAD) * fit}px;`}>
		<div
			class="ad-chassis relative origin-top-left rounded-[2.5rem]"
			style={`width: ${layout.width + PAD * 2}px; height: ${layout.height + PAD * 2 + CAPTION_PAD}px; transform: scale(${fit});`}
			data-layout={layout.id}
			role="rowgroup"
		>
			{#each layout.items as item (item.controller + item.position)}
				<div class="absolute flex items-center justify-center" class:hw-button={item.shape == "button"} style={`${place(item)} margin: ${PAD}px;`} role="row">
					{#if item.controller == "Encoder"}
						<Key
							context={context(item)}
							bind:inslot={profile.sliders[item.position]}
							on:dragover={handleDragOver}
							on:drop={(event) => handleDrop(event, "Encoder", item.position)}
							on:dragstart={(event) => handleDragStart(event, "Encoder", item.position)}
							{handlePaste}
							scale={item.size / DRAWN}
							label={label(item)}
							tabindex={focusedRow === item.navRow && focusedCol === item.navCol ? 0 : -1}
						/>
					{:else}
						<Key
							context={context(item)}
							bind:inslot={profile.keys[item.position]}
							on:dragover={handleDragOver}
							on:drop={(event) => handleDrop(event, "Keypad", item.position)}
							on:dragstart={(event) => handleDragStart(event, "Keypad", item.position)}
							{handlePaste}
							scale={item.size / DRAWN}
							label={label(item)}
							tabindex={focusedRow === item.navRow && focusedCol === item.navCol ? 0 : -1}
						/>
					{/if}
					{#if caption(item, profile).length}
						<div
							class="hw-caption"
							style={`top: ${BOX / 2 + (item.size > 120 ? item.size : 96) / 2 + 4}px; font-size: ${captionFont}px; width: ${item.size > 120 ? item.size + 24 : 104}px;`}
						>
							{#each caption(item, profile) as line, i}
								{@const g = gesture(line)}
								<div class:hw-caption-title={i == 0 && !g.icon}>
									{#if g.icon}<svelte:component this={g.icon} size="1.05em" class="hw-glyph" />{/if}{g.text}
								</div>
							{/each}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	</div>
</div>

<style>
	.hw-caption {
		position: absolute;
		left: 50%;
		transform: translateX(-50%);
		/* Small knobs sit 112px apart: stay narrower than that. */
		width: 104px;
		text-align: center;
		overflow-wrap: anywhere;
		/* Counter-scaled inline so it stays readable when the layout shrinks to fit. */
		font-size: 11px;
		line-height: 1.3;
		color: var(--ad-muted);
		pointer-events: none;
	}
	.hw-caption-title {
		color: var(--ad-ink);
		font-weight: 500;
	}
	.hw-caption :global(.hw-glyph) {
		display: inline-block;
		vertical-align: -0.15em;
		margin-right: 0.3em;
		color: var(--ad-accent);
	}
	/* Buttons without a screen are round on the hardware. */
	.hw-button :global(canvas) {
		border-radius: 9999px;
	}
</style>
