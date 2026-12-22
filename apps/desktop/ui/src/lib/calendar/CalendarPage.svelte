<script lang="ts">
  import type { Snippet } from "svelte";
  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";
  import CalendarEmptyState from "./CalendarEmptyState.svelte";
  import type { CalendarStateView } from "./CalendarModels";

  // `CalendarPage` (`CalendarScreen.kt`): full-size background, 10 dp top padding, header, then
  // the loading indicator, the empty calendarState card or the layout content.
  let {
    calendarState,
    header,
    content,
  }: {
    calendarState: CalendarStateView;
    header: Snippet;
    content: Snippet;
  } = $props();
</script>

<div class="page">
  {@render header()}
  {#if calendarState.isLoading}
    <div class="loading"><NuvioLoadingIndicator /></div>
  {:else if Object.keys(calendarState.daysByDate).length === 0}
    <CalendarEmptyState />
  {:else}
    {@render content()}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-height: 0;
    box-sizing: border-box;
    padding-top: 10px;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
  }
  .loading {
    display: grid;
    place-items: center;
    flex: 1;
    width: 100%;
  }
</style>