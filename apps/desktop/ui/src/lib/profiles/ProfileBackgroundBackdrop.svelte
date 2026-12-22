<script lang="ts">
  import ProfileMeshBackground from "./ProfileMeshBackground.svelte";
  import { parseHexColor, type NuvioProfile } from "../profiles.svelte";
  import { hasEntitlement } from "../membership.svelte";
  import {
    ensureBackgroundsLoaded,
    loadBackgroundImage,
    resolveProfileBackgroundUrl,
  } from "../membershipBackgrounds.svelte";

  // `ProfileBackgroundBackdrop.kt`: mesh tinted by the profile colour, with the member catalog
  // image (landscape or portrait) or custom URL over it and a 28 % black scrim.
  let {
    profile = null,
    colorOverride = null,
  }: {
    profile?: NuvioProfile | null;
    colorOverride?: string | null;
  } = $props();

  let windowWidth = $state(window.innerWidth);
  let windowHeight = $state(window.innerHeight);

  $effect(() => {
    const onResize = () => {
      windowWidth = window.innerWidth;
      windowHeight = window.innerHeight;
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });

  const isPortrait = $derived(windowHeight > windowWidth);
  const profileColor = $derived(
    colorOverride ?? parseHexColor(profile?.avatar_color_hex ?? "#1E88E5"),
  );
  const backgroundId = $derived(profile?.profile_background_id?.trim() || null);
  const customUrl = $derived(profile?.profile_background_url?.trim() || null);
  const imageUrl = $derived(profile ? resolveProfileBackgroundUrl(profile, isPortrait) : null);

  $effect(() => {
    if (!hasEntitlement("PROFILE_BACKGROUNDS")) return;
    if (!backgroundId && !customUrl) return;
    void ensureBackgroundsLoaded();
    if (backgroundId) void loadBackgroundImage(backgroundId, isPortrait);
  });

</script>

<div class="backdrop">
  <ProfileMeshBackground color={profileColor} />
  {#if imageUrl}
    <img class="background-image" src={imageUrl} alt="" />
    <div class="scrim"></div>
  {/if}
</div>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }

  .background-image {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    animation: background-fade 500ms both;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 28%);
  }

  @keyframes background-fade {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
</style>
