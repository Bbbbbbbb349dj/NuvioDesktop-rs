<script lang="ts">
  import { onMount } from "svelte";
  import CalendarMonthContent from "./CalendarMonthContent.svelte";
  import type { CalendarEntryView, CalendarStateView } from "./CalendarModels";

  // `DayList` (`CalendarMonthContent.kt`) and the day sections styling (`CalendarDays.kt`):
  // scrollable day list with 12 dp item spacing, reset to the top when the selected day changes.
  let {
    calendarState,
    selectedDay,
    onDaySelected,
    onEntryClick,
    contentPadding = "0",
  }: {
    calendarState: CalendarStateView;
    selectedDay: number;
    onDaySelected: (day: number) => void;
    onEntryClick: (entry: CalendarEntryView) => void;
    contentPadding?: string;
  } = $props();

  let list: HTMLDivElement | null = $state(null);

  $effect(() => {
    void selectedDay;
    if (list) list.scrollTop = 0;
  });
  onMount(() => {
    if (list) list.scrollTop = 0;
  });
</script>

<div class="day-list" bind:this={list} style:padding={contentPadding}>
  <CalendarMonthContent {calendarState} {selectedDay} {onDaySelected} {onEntryClick} thumbnailWidth={104} />
</div>

<style>
  .day-list {
    width: 100%;
    height: 100%;
    box-sizing: border-box;
    overflow-y: auto;
    overflow-x: hidden;
  }
</style>