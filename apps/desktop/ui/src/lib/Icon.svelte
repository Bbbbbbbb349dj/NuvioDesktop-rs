<script lang="ts">
  import { EVEN_ODD_ICONS, ICON_PATHS, type IconName } from "./icons";

  let {
    name,
    size = 24,
    className = "",
  }: { name: IconName; size?: number; className?: string } = $props();
</script>

<svg class={className} width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
  <path d={ICON_PATHS[name]} fill-rule={EVEN_ODD_ICONS.has(name) ? "evenodd" : "nonzero"} />
</svg>

<style>
  svg {
    display: block;
    flex: 0 0 auto;
    fill: currentColor;
  }
</style>
