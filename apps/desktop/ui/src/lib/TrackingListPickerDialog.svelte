<script lang="ts">
  import { localizeMessage, t } from "./i18n.svelte";

  import {
    libraryApplyMembership,
    libraryListTabs,
    libraryMembershipSnapshot,
    type LibraryListTab,
  } from "./api";
  import { notifyLocalLibraryChange } from "./cloud.svelte";
  import DialogButton from "./dialog/DialogButton.svelte";
  import DialogButtons from "./dialog/DialogButtons.svelte";
  import DialogOption from "./dialog/DialogOption.svelte";
  import DialogSurface from "./dialog/DialogSurface.svelte";
  import NuvioLoadingIndicator from "./NuvioLoadingIndicator.svelte";
  import { showTrackingMembershipRewriteFeedback, trackingTabTitle } from "./library/trackingMembership";
  import { libraryListPicker } from "./listPicker.svelte";
  import { removalConfirmation, RemovalCancelled, withRemovalConfirmation } from "./removalConfirmation.svelte";

  // Port of `TrackingListPickerDialog` (`MetaDetailsScreen` / `MainAppContent` at `3bc13a527`):
  // the membership destinations of the local library and every connected provider, with the
  // `selectionGroup` rule of `toggleTrackingLibraryMembership`.
  const request = $derived(libraryListPicker.request);
  let tabs = $state<LibraryListTab[]>([]);
  const destinations = $derived(tabs.filter((tab) => tab.isMembershipDestination));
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

  /** `TrackingLibraryTab.membershipTitle`, with the titles upstream takes from resources. */
  function membershipTitle(tab: LibraryListTab): string {
    const title = trackingTabTitle(tab);
    return tab.providerName ? `${tab.providerName} · ${title}` : title;
  }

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
      <div class="options">
        {#each destinations as tab (tab.key)}
          <DialogOption
            text={membershipTitle(tab)}
            selected={membership[tab.key] === true}
            enabled={!busy}
            role="checkbox"
            onclick={() => toggle(tab.key)}
          />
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
