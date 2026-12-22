<script lang="ts">
  import { t } from "../i18n.svelte";
  import Icon from "../Icon.svelte";
  import type { CalendarViewMode } from "./CalendarModels";

  // `ViewModeButton` (`CalendarScreen.kt`): 48 dp icon button toggling MONTH <-> AGENDA.
  let { mode, onChange }: { mode: CalendarViewMode; onChange: (mode: CalendarViewMode) => void } =
    $props();
  const target = $derived<CalendarViewMode>(mode === "MONTH" ? "AGENDA" : "MONTH");
</script>

<button
  type="button"
  class="view-mode"
  aria-label={t(target === "AGENDA" ? "calendar_view_agenda" : "calendar_view_month")}
  title={t(target === "AGENDA" ? "calendar_view_agenda" : "calendar_view_month")}
  onclick={() => onChange(target)}
>
  <Icon name={target === "AGENDA" ? "viewAgenda" : "calendarMonth"} size={24} />
</button>

<style>
  .view-mode {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text-muted);
    cursor: pointer;
  }
  :root:not([data-nav-active="true"]) .view-mode:hover {
    background: rgb(245 247 248 / 8%);
  }
  .view-mode:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>