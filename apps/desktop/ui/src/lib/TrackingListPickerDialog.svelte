<script lang="ts">
  import { localizeMessage, t } from "./i18n.svelte";

  import {
    libraryApplyMembership,
    libraryListTabs,
    libraryMembershipSnapshot,
    libraryState,
    type LibraryListTab,
  } from "./api";
  import { tick } from "svelte";
  import { notifyLocalLibraryChange } from "./cloud.svelte";
  import DialogButton from "./dialog/DialogButton.svelte";
  import DialogButtons from "./dialog/DialogButtons.svelte";
  import DialogOption from "./dialog/DialogOption.svelte";
  import DialogSurface from "./dialog/DialogSurface.svelte";
  import NuvioLoadingIndicator from "./NuvioLoadingIndicator.svelte";
  import { showTrackingMembershipRewriteFeedback, trackingTabTitle } from "./library/trackingMembership";
  import { libraryListPicker } from "./listPicker.svelte";
  import { removalConfirmation, RemovalCancelled, withRemovalConfirmation } from "./removalConfirmation.svelte";

  // Port of `TrackingListPickerDialog` (upstream PR #3021): the membership destinations grouped
  // by source (the Nuvio statuses, then each provider), with the `selectionGroup` rule of
  // `toggleTrackingLibraryMembership`. It opens scrolled to the library source's group.
  const request = $derived(libraryListPicker.request);
  let tabs = $state<LibraryListTab[]>([]);
  const destinations = $derived(tabs.filter((tab) => tab.isMembershipDestination));
  /** `trackingMembershipSources`: the destinations by provider, in first-seen order. */
  const sources = $derived.by(() => {
    const groups = new Map<string | null, LibraryListTab[]>();
    for (const tab of destinations) {
      const group = groups.get(tab.providerId);
      if (group) group.push(tab);
      else groups.set(tab.providerId, [tab]);
    }
    return [...groups.entries()];
  });
  let preferredProvider = $state<string | null | undefined>(undefined);
  let optionsElement = $state<HTMLDivElement | null>(null);
  let scrolledFor: unknown = null;

  // `preferredProviderId = librarySourceMode.providerId` (`initialFirstVisibleItemIndex`).
  $effect(() => {
    const current = request;
    preferredProvider = undefined;
    if (!current) return;
    void libraryState()
      .then((state) => {
        if (current === request) preferredProvider = state.sourceMode === "LOCAL" ? null : state.sourceMode.toLowerCase();
      })
      .catch(() => (preferredProvider = null));
  });
  $effect(() => {
    const current = request;
    const provider = preferredProvider;
    if (!current || provider === undefined || sources.length < 2 || scrolledFor === current) return;
    scrolledFor = current;
    void tick().then(() => {
      const header = optionsElement?.querySelector<HTMLElement>(`[data-source="${provider}"]`);
      if (header && optionsElement) optionsElement.scrollTop = header.offsetTop - optionsElement.offsetTop;
    });
  });
  let membership = $state<Record<string, boolean>>({});
  let pending = $state(false);
  let error = $state("");
  /** `pickerPending`: upstream clears it once the save asks for a removal confirmation. */
  const busy = $derived(pending && removalConfirmation.pending === null);
  let loadGeneration = 0;

  $effect(() => {
    const current = request;
    const generation = ++loadGeneration;
    if (!current) return;
    // `pickerTabs = libraryListTabs(item)` from the cached snapshots (taken by `openListPicker`),
    // every destination unchecked until `getMembershipSnapshot` returns.
    const openingTabs = current.tabs ?? [];
    tabs = openingTabs;
    membership = Object.fromEntries(openingTabs.map((tab) => [tab.key, false]));
    error = "";
    pending = true;
    void (async () => {
      try {
        if (!current.tabs) {
          const cachedTabs = await libraryListTabs(current.item);
          if (generation !== loadGeneration) return;
          tabs = cachedTabs;
          membership = Object.fromEntries(cachedTabs.map((tab) => [tab.key, false]));
        }
        const snapshot = await libraryMembershipSnapshot(current.item);
        const listTabs = await libraryListTabs(current.item);
        if (generation !== loadGeneration) return;
        tabs = listTabs;
        const next: Record<string, boolean> = {};
        for (const tab of listTabs) next[tab.key] = snapshot[tab.key] === true;
        membership = next;
      } catch (failure) {
        if (generation !== loadGeneration) return;
        const message = String(failure).trim();
        error = message !== "" ? localizeMessage(message) : t("trakt_lists_load_failed");
      } finally {
        if (generation === loadGeneration) pending = false;
      }
    })();
  });

  /** `toggleTrackingLibraryMembership`. */
  function toggle(key: string) {
    if (pending) return;
    const target = tabs.find((tab) => tab.key === key);
    if (!target) return;
    const selecting = membership[key] !== true;
    const next = { ...membership };
    if (selecting && target.selectionGroup !== null) {
      for (const tab of tabs) {
        if (tab.providerId === target.providerId && tab.selectionGroup === target.selectionGroup) {
          next[tab.key] = false;
        }
      }
    }
    next[key] = selecting;
    membership = next;
  }

  function dismiss() {
    if (!pending) libraryListPicker.request = null;
  }

  async function save() {
    const active = request;
    if (!active || pending) return;
    pending = true;
    error = "";
    const desired = { ...membership };
    try {
      let rewrites: Awaited<ReturnType<typeof libraryApplyMembership>> = [];
      await withRemovalConfirmation(active.item.name, async (confirmed) => {
        rewrites = await libraryApplyMembership(active.item, desired, confirmed);
      });
      // `completeMembershipUpdate`: the rewrite toast, then the picker closes.
      showTrackingMembershipRewriteFeedback(rewrites);
      notifyLocalLibraryChange();
      if (libraryListPicker.request === active) libraryListPicker.request = null;
      active.onSaved?.();
    } catch (failure) {
      if (libraryListPicker.request === active && !(failure instanceof RemovalCancelled)) {
        const message = String(failure).trim();
        error = message !== "" ? localizeMessage(message) : t("tracking_lists_update_failed");
      }
    } finally {
      if (libraryListPicker.request === active) pending = false;
    }
  }
</script>

<!-- The picker stays up under `TrackingMembershipRemovalConfirmationHost`, no longer pending,
     as upstream (`MetaDetailsScreen.kt:1964-1994`). -->
{#if request}
  <DialogSurface title={request.item.name} onDismissRequest={dismiss}>
    <!-- `TrackingListPickerDialog.kt:49-61`: the subtitle (bodyMedium, textMuted) and the error
         (bodySmall, danger) are content, not the surface message. -->
    <p class="subtitle">{t("compose_tracking_list_picker_subtitle")}</p>
    {#if error.trim() !== ""}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if busy && destinations.length === 0}
      <div class="loading">
        <NuvioLoadingIndicator size={24} colorVar="--nuvio-text-muted" />
        <span>{t("compose_tracking_list_picker_loading")}</span>
      </div>
    {:else}
      <div class="options" bind:this={optionsElement}>
        {#each sources as [providerId, sourceTabs] (providerId)}
          {#if sources.length > 1}
            <p class="source" data-source={providerId}>{sourceTabs[0].providerName ?? t("library_title")}</p>
          {/if}
          {#each sourceTabs as tab (tab.key)}
            <DialogOption
              text={trackingTabTitle(tab)}
              selected={membership[tab.key] === true}
              enabled={!busy}
              role={tab.selectionGroup !== null ? "radio" : "checkbox"}
              onclick={() => toggle(tab.key)}
            />
          {/each}
        {/each}
      </div>
    {/if}
    <DialogButtons>
      <DialogButton text={t("action_cancel")} enabled={!busy} onclick={dismiss} />
      <DialogButton text={t("action_save")} style="primary" loading={busy} onclick={() => void save()} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  /* `LazyColumn` of a fixed `s80 * 3 + s40` = 280 dp, `controlGap` 8 dp
     (`TrackingListPickerDialog.kt:85-90`), whatever the number of destinations. */
  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 280px;
    overflow-y: auto;
  }

  /* The source title: labelLarge in textMuted, 8 dp above (`TrackingListPickerDialog.kt`). */
  .source {
    flex-shrink: 0;
    margin: 0;
    padding-top: 8px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* bodyMedium (14 / 20) in textMuted. */
  .subtitle {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }

  /* The loading box has the same fixed 280 dp, the indicator and bodyMedium textMuted 12 dp apart
     (`TrackingListPickerDialog.kt:63-83`). */
  .loading {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    height: 280px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* bodySmall (default font, 12 / 16, 0.4 sp) in danger. */
  .error {
    margin: 0;
    color: var(--nuvio-danger);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }
</style>
