<script lang="ts">
  // `ProfileMeshBackground`: black with four radial glows tinted by the profile colour, which
  // animates over 520 ms. `lerp` mixes in Oklab, as Compose's `Color.lerp` does. `secondary` is
  // `palette.secondaryVariant`; the scheme leaves `tertiary` at Material's dark default.
  let { color }: { color: string } = $props();
</script>

<div class="mesh" style:--profile-color={color}></div>

<style>
  @property --profile-color {
    syntax: "<color>";
    inherits: false;
    initial-value: #1e88e5;
  }

  .mesh {
    --primary-mesh: color-mix(in oklab, black, var(--profile-color) 58%);
    --secondary-mesh: color-mix(in oklab, var(--profile-color), var(--nuvio-accent-strong) 32%);
    --tertiary-mesh: color-mix(in oklab, var(--profile-color), #efb8c8 28%);
    --max: max(100vw, 100vh);
    position: absolute;
    inset: 0;
    background:
      radial-gradient(
        circle calc(var(--max) * 0.28) at 28% 40%,
        color-mix(in srgb, var(--tertiary-mesh) 8%, transparent) 0%,
        color-mix(in srgb, var(--tertiary-mesh) 3%, transparent) 52%,
        transparent 100%
      ),
      radial-gradient(
        circle calc(var(--max) * 0.36) at 90% 12%,
        color-mix(in srgb, var(--secondary-mesh) 16%, transparent) 0%,
        color-mix(in srgb, var(--secondary-mesh) 5%, transparent) 50%,
        transparent 100%
      ),
      radial-gradient(
        circle calc(var(--max) * 0.46) at 16% 18%,
        color-mix(in srgb, var(--profile-color) 24%, transparent) 0%,
        color-mix(in srgb, var(--profile-color) 9%, transparent) 44%,
        color-mix(in srgb, var(--profile-color) 2%, transparent) 78%,
        transparent 100%
      ),
      radial-gradient(
        circle calc(var(--max) * 0.7) at -8% -2%,
        color-mix(in srgb, var(--primary-mesh) 46%, transparent) 0%,
        color-mix(in srgb, var(--primary-mesh) 20%, transparent) 38%,
        color-mix(in srgb, var(--primary-mesh) 5%, transparent) 72%,
        transparent 100%
      ),
      black;
    transition: --profile-color 520ms cubic-bezier(0.4, 0, 0.2, 1);
  }
</style>
