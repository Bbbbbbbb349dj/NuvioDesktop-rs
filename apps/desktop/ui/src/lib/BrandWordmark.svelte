<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./i18n.svelte";
  import { ensureAppIconLoaded, wordmarkSrc } from "./branding.svelte";

  // `AppBrandWordmark`: the themed/selected-icon wordmark without the membership badge.
  let {
    height = 30,
    alt = t("app_brand_name"),
  }: {
    height?: number | string;
    alt?: string;
  } = $props();

  onMount(() => ensureAppIconLoaded());
</script>

<img
  class="brand-wordmark"
  src={wordmarkSrc()}
  {alt}
  style:height={typeof height === "string" ? height : `${height}px`}
/>

<style>
  .brand-wordmark {
    display: block;
    width: auto;
    object-fit: contain;
  }
</style>
