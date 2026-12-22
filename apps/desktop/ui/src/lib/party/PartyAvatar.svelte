<script lang="ts">
  import { imageUrl } from "../api";
  import { parseHexColor } from "../profiles.svelte";
  import { partyInitial } from "../party.svelte";

  let {
    name,
    image = null,
    color = null,
    size = 44,
    presence = null,
    ringColor = "var(--nuvio-bg)",
  }: {
    name: string;
    image?: string | null;
    color?: string | null;
    size?: number;
    presence?: "watching" | "busy" | "away" | "offline" | null;
    ringColor?: string;
  } = $props();

  let failedSrc = $state<string | null>(null);
  const shownImage = $derived(image && failedSrc !== image ? image : null);
</script>

<span class="avatar" style:width={`${size}px`} style:height={`${size}px`}>
  <span
    class="face"
    style:background={color ? parseHexColor(color) : "var(--nuvio-surface-card)"}
    style:font-size={`calc(${size * 0.4}px * var(--nuvio-font-scale))`}
  >
    <span class="initial">{partyInitial(name)}</span>
    {#if shownImage}
      <img
        src={imageUrl(shownImage, "profileAvatar")}
        alt=""
        decoding="async"
        onerror={() => (failedSrc = shownImage)}
      />
    {/if}
  </span>
  {#if presence}
    <span class="presence {presence}" style:--ring={ringColor} style:width={`${size * 0.3}px`} style:height={`${size * 0.3}px`}>
      {#if presence === "busy"}<span class="pulse"></span>{/if}
      <span class="dot"></span>
    </span>
  {/if}
</span>

<style>
  .avatar {
    position: relative;
    display: inline-flex;
    flex: none;
  }

  .face {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: 50%;
    color: #fff;
  }

  .initial {
    font-weight: 600;
    line-height: 1;
  }

  .face img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .presence {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--ring);
  }

  .presence .dot {
    width: 62%;
    height: 62%;
    border-radius: 50%;
  }

  .presence.watching .dot,
  .presence.busy .dot {
    background: var(--nuvio-accent);
  }

  .presence.away .dot {
    background: var(--nuvio-text-muted);
  }

  .presence.offline .dot {
    border: 1.5px solid var(--nuvio-text-muted);
  }

  .presence .pulse {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    background: var(--nuvio-accent);
    animation: party-pulse 1100ms linear infinite;
  }

  @keyframes party-pulse {
    from {
      transform: scale(1);
      opacity: 1;
    }
    to {
      transform: scale(2);
      opacity: 0;
    }
  }
</style>
