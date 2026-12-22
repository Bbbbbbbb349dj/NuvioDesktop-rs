<script lang="ts">
  import Icon from "../Icon.svelte";
  import { imageUrl } from "../api";
  import {
    avatarFor,
    parseHexColor,
    profileAvatarImageUrl,
    profileStore,
    withAlpha,
    type NuvioProfile,
  } from "../profiles.svelte";

  // `ActiveProfileMiniAvatar`: the avatar image on its background colour, else the initial (or
  // `Icons.Rounded.Person`) on the profile colour at 15 %, with a 1.5 dp ring that is
  // `borderSelected` when selected and the profile colour at 50 % otherwise.
  let { profile, selected = false, size = 24 }: { profile: NuvioProfile | null; selected?: boolean; size?: number } =
    $props();

  const avatar = $derived(profile ? avatarFor(profile, profileStore.avatars) : null);
  const image = $derived(profile ? profileAvatarImageUrl(profile, avatar) : null);
  const color = $derived(parseHexColor(profile?.avatar_color_hex));
</script>

{#if !profile}
  <span class="person" style:width={`${size}px`} style:height={`${size}px`}>
    <Icon name="roundedPerson" {size} />
  </span>
{:else}
  <span
    class="mini"
    style:width={`${size}px`}
    style:height={`${size}px`}
    style:background={image ? (avatar?.bgColor ? parseHexColor(avatar.bgColor) : color) : withAlpha(color, 0.15)}
    style:--ring={selected ? "var(--nuvio-border-selected)" : withAlpha(color, 0.5)}
  >
    {#if image}
      <img src={imageUrl(image)} alt={profile.name} />
    {:else if profile.name.trim()}
      <span class="initial" style:color={color} style:font-size={`calc(${size * 0.45}px * var(--nuvio-font-scale))`}>
        {profile.name.slice(0, 1).toUpperCase()}
      </span>
    {:else}
      <span style:color={color}><Icon name="roundedPerson" size={size * 0.6} /></span>
    {/if}
  </span>
{/if}

<style>
  .person {
    display: grid;
    place-items: center;
    color: currentColor;
  }

  .mini {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    overflow: hidden;
    border-radius: 50%;
  }

  /* The ring is drawn over the clipped image, as Compose's `border` modifier is. */
  .mini::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px var(--ring);
  }

  .mini img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .initial {
    font-weight: 700;
    line-height: 1;
  }
</style>
