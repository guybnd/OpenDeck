<!-- fork: AI Dock mark: a tiny deck (four keys and a knob) on the brand gradient. -->
<script lang="ts">
	export let size = 20;
</script>

<span class="ad-logo" style="width: {size}px; height: {size}px;" aria-hidden="true">
	<svg viewBox="0 0 20 20" width={size * 0.7} height={size * 0.7} fill="#fff">
		<rect x="2" y="4" width="5" height="5" rx="1.3" />
		<rect x="8.5" y="4" width="5" height="5" rx="1.3" opacity="0.75" />
		<rect x="2" y="10.5" width="5" height="5" rx="1.3" opacity="0.75" />
		<rect x="8.5" y="10.5" width="5" height="5" rx="1.3" opacity="0.5" />
		<circle cx="16.5" cy="9.75" r="2.2" opacity="0.9" />
	</svg>
</span>
