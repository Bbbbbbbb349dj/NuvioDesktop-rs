<script lang="ts">
  import { imageUrl } from "../api";
  import { partyMediaEpisodeLabel, type PartyMedia } from "../party.svelte";

  let { media, centered = false }: { media: PartyMedia; centered?: boolean } = $props();
  let logoFailed = $state(false);
  let lastLogo: string | null | undefined = undefined;

  $effect(() => {
    if (media.logo !== lastLogo) {
      lastLogo = media.logo;
      logoFailed = false;
    }
  });

  const logo = $derived(media.logo?.trim() && !logoFailed ? media.logo.trim() : null);
  const episode = $derived(partyMediaEpisodeLabel(media));
  const description = $derived(media.description?.trim() ?? "");
</script>

<div class="media-header" class:centered>
  {#if logo}
    <img
      class="logo"
      src={imageUrl(logo, "logo")}
      alt={media.title}
      onerror={() => (logoFailed = true)}
    />
  {:else if media.title.trim()}
    <h2 class="title">{media.title}</h2>
  {/if}
  {#if episode}
    <div class="episode">{episode}</div>
  {/if}
  {#if description}
    <p class="description">{description}</p>
  {/if}
</div>

<style>
  .media-header {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
  }

  .media-header.centered {
    align-items: center;
    text-align: center;
  }

  .logo {
    display: block;
    width: 70%;
    max-width: 360px;
    height: 80px;
    object-fit: contain;
  }

  .title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(28px * var(--nuvio-font-scale));
  }

  .episode {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .description {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
</style>
