<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./i18n.svelte";
  import { ensureMembershipStarted, membership } from "./membership.svelte";
  import { ensureAppIconLoaded, wordmarkSrc } from "./branding.svelte";

  let {
    src = null,
    height = 30,
    alt = t("app_brand_name"),
  }: {
    src?: string | null;
    height?: number;
    alt?: string;
  } = $props();

  onMount(() => {
    ensureMembershipStarted();
    ensureAppIconLoaded();
  });

  const effectiveSrc = $derived(src ?? wordmarkSrc());
  const tier = $derived(membership.access.tier);
  const badgeLabel = $derived(
    tier === "SUPPORTER_PLUS" ? "Supporter+" : tier === "SUPPORTER" ? t("community_membership_tier_supporter") : null,
  );
  const badgeFontSize = $derived((height * 132) / 344);
  const badgeOffsetY = $derived((height * -12) / 344);
  const badgeGap = $derived(height * 0.14);
</script>

<span class="member-wordmark" style:height="{height}px">
  <img class="wordmark-img" src={effectiveSrc} {alt} style:height="{height}px" />
  {#if tier && badgeLabel}
    <span
      class="member-badge"
      class:supporter-plus={tier === "SUPPORTER_PLUS"}
      style:margin-left="{badgeGap}px"
      style:font-size="calc({badgeFontSize}px * var(--nuvio-font-scale))"
      style:transform="translateY({badgeOffsetY}px)"
    >
      {badgeLabel}
    </span>
  {/if}
</span>

<style>
  .member-wordmark {
    display: inline-flex;
    align-items: center;
    user-select: none;
  }

  .wordmark-img {
    display: block;
    object-fit: contain;
  }

  /* `MemberBrandWordmark.kt`: 100deg metallic gradient sweep, 2.75s reverse ease-in-out. */
  .member-badge {
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
    background-image: linear-gradient(100deg, #d4843d 0%, #ffde90 50%, #d4843d 100%);
    background-size: 240% 100%;
    background-clip: text;
    -webkit-background-clip: text;
    color: transparent;
    -webkit-text-fill-color: transparent;
    animation: member-badge-sweep 2.75s cubic-bezier(0.42, 0, 0.58, 1) infinite alternate;
  }

  .member-badge.supporter-plus {
    background-image: linear-gradient(
      100deg,
      #91a8ff 0%,
      #f08bd8 52%,
      #ff9b8e 78%,
      #91a8ff 100%
    );
  }

  @keyframes member-badge-sweep {
    from {
      background-position: 0% 50%;
    }
    to {
      background-position: 100% 50%;
    }
  }
</style>
