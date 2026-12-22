<script lang="ts">
  import { t } from "../i18n.svelte";
  import Icon from "../Icon.svelte";
  import FullscreenActionButton from "../FullscreenActionButton.svelte";
  import CalendarViewModeButton from "./CalendarViewModeButton.svelte";
  import type { CalendarViewMode } from "./CalendarModels";

  // `CalendarHeader` + `NuvioScreenHeader` (`CalendarScreen.kt` / `Components.kt`).
  // Desktop has no native navigation bar, so the Compose-owned header is always shown.
  let {
    viewMode,
    onViewModeChange,
    onBack,
    padded = true,
  }: {
    viewMode: CalendarViewMode;
    onViewModeChange: (mode: CalendarViewMode) => void;
    onBack: () => void;
    padded?: boolean;
  } = $props();
</script>

<div class="header" style:padding={padded ? "0 16px 4px" : "0 0 4px"}>
  <div class="leading">
    <button type="button" class="back" aria-label={t("action_back")} title={t("action_back")} onclick={onBack}>
      <Icon name="arrowBack" size={24} />
    </button>
    <h1>{t("calendar_title")}</h1>
  </div>
  <div class="actions">
    <FullscreenActionButton size={48} iconSize={24} />
    <CalendarViewModeButton mode={viewMode} onChange={onViewModeChange} />
  </div>
</div>

<style>
  .header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    width: 100%;
    box-sizing: border-box;
    background: var(--nuvio-bg);
  }
  .leading {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .back {
    display: grid;
    place-items: center;
    flex: none;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }
  :root:not([data-nav-active="true"]) .back:hover {
    background: rgb(245 247 248 / 8%);
  }
  .back:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
  /* displayLarge: 38 / 42, Bold, -1.2 sp. */
  h1 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }
</style>