<script lang="ts">
  import { onMount } from "svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";
  import { ensureUsenetLoaded, usenetSupported } from "../../lib/usenet/usenet.svelte";
  import { t } from "../../lib/i18n.svelte";

  import Icon from "../../lib/Icon.svelte";
  import { openExternalUrl } from "../../lib/api";

  // Port of `LicensesAttributionsPage.kt` for the desktop host.
  const APP_LICENSE = {
    titleKey: "app_brand_name",
    bodyKey: "settings_licenses_attributions_nuvio_body",
    licenseKey: "settings_licenses_attributions_nuvio_license",
    link: "https://github.com/NuvioMedia/NuvioDesktop",
  };

  const ATTRIBUTIONS = [
    {
      titleKey: "settings_licenses_attributions_tmdb_title",
      bodyKey: "settings_licenses_attributions_tmdb_body",
      link: "https://www.themoviedb.org",
      logo: "/images/rating_tmdb.png",
    },
    {
      titleKey: "settings_licenses_attributions_trakt_title",
      bodyKey: "settings_licenses_attributions_trakt_body",
      link: "https://trakt.tv",
      logo: "/images/trakt_logo_wordmark.svg",
    },
    {
      titleKey: "settings_licenses_attributions_simkl_title",
      bodyKey: "settings_licenses_attributions_simkl_body",
      link: "https://simkl.com",
      logo: "/images/simkl_logo_wordmark.svg",
    },
    {
      titleKey: "settings_licenses_attributions_premiumize_title",
      bodyKey: "settings_licenses_attributions_premiumize_body",
      link: "https://www.premiumize.me",
      logo: null,
    },
    {
      titleKey: "settings_licenses_attributions_torbox_title",
      bodyKey: "settings_licenses_attributions_torbox_body",
      link: "https://torbox.app",
      logo: null,
    },
    {
      titleKey: "settings_licenses_attributions_mdblist_title",
      bodyKey: "settings_licenses_attributions_mdblist_body",
      link: "https://mdblist.com",
      logo: "/images/mdblist_logo.svg",
    },
    {
      titleKey: "settings_licenses_attributions_introdb_title",
      bodyKey: "settings_licenses_attributions_introdb_body",
      link: "https://introdb.app/",
      logo: null,
    },
    {
      titleKey: "settings_licenses_attributions_imdb_title",
      bodyKey: "settings_licenses_attributions_imdb_body",
      link: "https://developer.imdb.com/non-commercial-datasets/",
      logo: null,
    },
  ];

  onMount(() => {
    if (APP_FEATURE_POLICY.usenetEnabled) void ensureUsenetLoaded();
  });

  const PLAYBACK_LICENSES = $derived([
    {
      titleKey: "settings_licenses_attributions_mpv_title",
      bodyKey: "settings_licenses_attributions_mpv_body",
      licenseKey: "settings_licenses_attributions_mpv_license",
      link: "https://github.com/mpv-player/mpv",
    },
    // The Usenet engine, after the platform's licences, where it runs (`LicensesAttributionsPage.kt:149`).
    ...(usenetSupported()
      ? [
          {
            titleKey: "settings_licenses_attributions_usenet_title",
            bodyKey: "settings_licenses_attributions_usenet_body",
            licenseKey: "settings_licenses_attributions_usenet_license",
            link: "https://github.com/NuvioMedia/nuvio-usenet-engine",
          },
        ]
      : []),
  ]);

  const UI_LICENSES = [
    {
      titleKey: "settings_licenses_attributions_haze_title",
      bodyKey: "settings_licenses_attributions_haze_body",
      licenseKey: "settings_licenses_attributions_haze_license",
      link: "https://github.com/chrisbanes/haze/blob/1.7.2/LICENSE",
    },
  ];
</script>

<div class="licenses-page">
  <section>
    <h3>{t("settings_licenses_attributions_section_app")}</h3>
    <button type="button" class="license-row" onclick={() => void openExternalUrl(APP_LICENSE.link)}>
      <span class="row-text">
        <strong>{t(APP_LICENSE.titleKey)}</strong>
        <span>{t(APP_LICENSE.bodyKey)}</span>
        <span>{t(APP_LICENSE.licenseKey)}</span>
        <span class="link">{APP_LICENSE.link}</span>
      </span>
      <span class="open-icon"><Icon name="link" size={20} /></span>
    </button>
  </section>

  <section>
    <h3>{t("settings_licenses_attributions_section_data")}</h3>
    <div class="group">
      {#each ATTRIBUTIONS as item, index (item.titleKey)}
        {#if index > 0}<div class="divider"></div>{/if}
        <button type="button" class="license-row" onclick={() => void openExternalUrl(item.link)}>
          {#if item.logo}
            <span class="row-logo"><img src={item.logo} alt={t(item.titleKey)} /></span>
          {/if}
          <span class="row-text">
            <strong>{t(item.titleKey)}</strong>
            <span>{t(item.bodyKey)}</span>
            <span class="link">{item.link}</span>
          </span>
          <span class="open-icon"><Icon name="link" size={20} /></span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h3>{t("settings_licenses_attributions_section_playback")}</h3>
    <div class="group">
      {#each PLAYBACK_LICENSES as item, index (item.titleKey)}
        {#if index > 0}<div class="divider"></div>{/if}
        <button type="button" class="license-row" onclick={() => void openExternalUrl(item.link)}>
          <span class="row-text">
            <strong>{t(item.titleKey)}</strong>
            <span>{t(item.bodyKey)}</span>
            <span>{t(item.licenseKey)}</span>
            <span class="link">{item.link}</span>
          </span>
          <span class="open-icon"><Icon name="link" size={20} /></span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h3>{t("settings_licenses_attributions_section_ui")}</h3>
    <div class="group">
      {#each UI_LICENSES as item, index (item.titleKey)}
        {#if index > 0}<div class="divider"></div>{/if}
        <button type="button" class="license-row" onclick={() => void openExternalUrl(item.link)}>
          <span class="row-text">
            <strong>{t(item.titleKey)}</strong>
            <span>{t(item.bodyKey)}</span>
            <span>{t(item.licenseKey)}</span>
            <span class="link">{item.link}</span>
          </span>
          <span class="open-icon"><Icon name="link" size={20} /></span>
        </button>
      {/each}
    </div>
  </section>
</div>

<style>
  .licenses-page {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  section h3 {
    margin: 0 0 10px;
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(0.6px * var(--nuvio-font-scale));
  }

  .group {
    border-radius: 24px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 82%, transparent);
  }

  .license-row {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    width: 100%;
    padding: 16px 14px;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .license-row:hover {
    background: var(--nuvio-overlay-hover);
  }

  .row-logo {
    display: grid;
    place-items: center;
    flex: none;
    width: 40px;
    height: 40px;
  }

  .row-logo img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  .row-text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .row-text strong {
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(21px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .row-text span {
    color: var(--nuvio-text-secondary);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(19px * var(--nuvio-font-scale));
  }

  .row-text .link {
    overflow: hidden;
    color: var(--nuvio-accent);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .open-icon {
    display: flex;
    flex: none;
    padding-top: 2px;
    color: var(--nuvio-text-secondary);
    opacity: 0.72;
  }

  .divider {
    height: 0.5px;
    margin: 0 14px;
    background: color-mix(in srgb, var(--nuvio-border) 60%, transparent);
  }
</style>
