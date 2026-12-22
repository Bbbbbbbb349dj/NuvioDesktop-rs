<script lang="ts">
  import { t } from "./i18n.svelte";

  import Icon from "./Icon.svelte";
  import NuvioLoadingIndicator from "./NuvioLoadingIndicator.svelte";
  import { imageUrl } from "./api";

  // `OpeningOverlay` as `StreamLoadingScreen` shows it (no P2P progress): black, the artwork
  // cropped from the top under a 30/60/80/90 % black gradient, the close button top-right
  // (44 dp; its black 30 % container is dropped on desktop), the logo (≤ 320 × 180 dp, fading
  // in after 400 ms over 700 ms and pulsing to 1.04 every 2 s) or the title (ExtraBold 42/30 sp) or a 54 dp loading indicator,
  // centred, and the status message 16 dp below in labelMedium, white at 72 %.
  let {
    artwork,
    logo,
    title,
    message,
    onBack,
  }: {
    artwork: string | null;
    logo: string | null;
    title: string | null;
    message: string | null;
    onBack: () => void;
  } = $props();

  let logoLoadError = $state(false);
  const logoUrl = $derived(logo?.trim() ? logo : null);
</script>

<div class="opening-overlay">
  {#if artwork}
    <img class="artwork" src={imageUrl(artwork, "heroBackdrop")} alt="" />
    <div class="scrim"></div>
  {/if}
  <button type="button" class="close" aria-label={t("compose_player_close")} onclick={onBack}>
    <Icon name="arrowBack" size={24} />
  </button>
  <div class="center">
    <div class="art">
      {#if logoUrl && !logoLoadError}
        <img class="logo pulse" src={imageUrl(logoUrl, "logo")} alt="" onerror={() => (logoLoadError = true)} />
      {:else if title?.trim()}
        <h1 class="title pulse">{title}</h1>
      {:else}
        <NuvioLoadingIndicator size={54} />
      {/if}
    </div>
    <div class="status">
      {#if message?.trim()}<span>{message}</span>{/if}
    </div>
  </div>
</div>

<style>
  .opening-overlay {
    position: absolute;
    inset: 0;
    z-index: 30;
    background: #000;
    overflow: hidden;
  }

  .artwork {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top center;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      rgb(0 0 0 / 30%) 0%,
      rgb(0 0 0 / 60%) 35%,
      rgb(0 0 0 / 80%) 70%,
      rgb(0 0 0 / 90%) 100%
    );
  }

  .close {
    position: absolute;
    top: 20px;
    right: 20px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: 50%;
    /* `NuvioBackButton` drops the black 30 % container on desktop (no
       `showContainerOnDesktop`) (LXV-30). */
    background: transparent;
    color: #fff;
    cursor: pointer;
  }

  .center {
    position: absolute;
    inset: 0 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }

  /* The status sits under the centred artwork without moving it. */
  .status {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 40px;
    margin-top: 16px;
    margin-bottom: -56px;
    color: rgb(255 255 255 / 72%);
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 500;
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    text-align: center;
  }

  .logo {
    display: block;
    width: min(320px, calc(100vw - 48px));
    height: min(180px, 40vh);
    object-fit: contain;
  }

  .title {
    margin: 0;
    padding: 0 24px;
    color: #fff;
    font-size: calc(42px * var(--nuvio-font-scale));
    font-weight: 800;
    text-align: center;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  @media (max-width: 600px) {
    .title {
      font-size: calc(30px * var(--nuvio-font-scale));
    }
  }

  .pulse {
    opacity: 0;
    animation:
      opening-fade 700ms linear 400ms forwards,
      opening-pulse 2000ms linear infinite alternate;
  }

  @keyframes opening-fade {
    to {
      opacity: 1;
    }
  }

  @keyframes opening-pulse {
    from {
      transform: scale(1);
    }
    to {
      transform: scale(1.04);
    }
  }
</style>
