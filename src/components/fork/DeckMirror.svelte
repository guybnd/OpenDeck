<!-- fork: small read-only mirror of the deck for Mission Control. Draws the active profile's key images
     (they follow the hardware live through the app's update_state events) at the hardware's positions.
     Keys are inactive: nothing here writes to the device or opens the editor. -->
<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Key from "../Key.svelte";

	import { findLayout } from "$lib/fork/deviceLayouts";

	export let device: DeviceInfo;
	export let profile: Profile;
	/** Drawn width in px. */
	export let width = 300;

	// Key.svelte draws ~116.7px at scale 1 (see HardwareLayout).
	const DRAWN = (144 + 6) * (112 / 144);
	const BOX = 132;

	$: layout = findLayout(device);
	$: fit = layout ? width / layout.width : 1;
</script>

{#if layout}
	<div class="relative pointer-events-none select-none" style={`width: ${layout.width * fit}px; height: ${layout.height * fit}px;`} aria-label="Deck mirror">
		{#each layout.items as item (item.controller + item.position)}
			<div
				class="absolute flex items-center justify-center"
				class:mirror-round={item.shape != "lcd"}
				style={`left: ${(item.x - BOX / 2) * fit}px; top: ${(item.y - BOX / 2) * fit}px; width: ${BOX * fit}px; height: ${BOX * fit}px;`}
			>
				<Key
					context={{ device: device.id, profile: profile.id, controller: item.controller, position: item.position }}
					inslot={item.controller == "Encoder" ? profile.sliders[item.position] : profile.keys[item.position]}
					active={false}
					scale={(item.size / DRAWN) * fit}
					tabindex={-1}
				/>
			</div>
		{/each}
	</div>
{:else}
	<p class="text-sm text-neutral-500">{device.name}: no mirror for this deck yet.</p>
{/if}

<style>
	.mirror-round :global(canvas) {
		border-radius: 9999px;
	}
</style>
