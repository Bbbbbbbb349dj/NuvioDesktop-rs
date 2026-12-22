<script lang="ts">
  import { localizeMessage, t } from "./i18n.svelte";

  import {
    libraryAdd,
    libraryApplyMembership,
    libraryContains,
    libraryMembershipSnapshot,
    libraryRemove,
    libraryRemoveFromList,
    libraryState,
    posterToggleWatched,
    previewToLibrary,
    type LibraryItem,
  } from "./api";
  import { notifyLocalLibraryChange } from "./cloud.svelte";
  import { openListPickerForItem } from "./listPicker.svelte";
  import { RemovalCancelled, withRemovalConfirmation } from "./removalConfirmation.svelte";
  import { showToast } from "./toast/toast.svelte";
  import NuvioPosterZoomActionOverlay, { type PosterZoomAction } from "./NuvioPosterZoomActionOverlay.svelte";
  import { posterActions, type PosterActionTarget } from "./posterActions.svelte";
  import { formatReleaseDateForDisplay } from "./release";
  import { isPosterWatched } from "./watched.svelte";
  import {
    libraryDisintegrationRequests,
    librarySectionItemKey,
  } from "./disintegrationControllers";

  let open = $state<{ target: PosterActionTarget; subtitle: string; actions: PosterZoomAction[] } | null>(null);
  let generation = 0;

  $effect(() => {
    const target = posterActions.target;
    if (!target) {
      open = null;
      return;
    }
    const current = ++generation;
    void prepare(target).then((prepared) => {
      if (current === generation && posterActions.target === target) open = prepared;
    });
  });

  async function prepare(target: PosterActionTarget) {
    const preview = target.preview;
    const item = previewToLibrary(preview);
    const [isSaved, sourceMode] = await Promise.all([
      libraryContains(preview.type, preview.id).catch(() => false),
      libraryState()
        .then((state) => state.sourceMode)
        .catch(() => "LOCAL" as const),
    ]);
    const remote = sourceMode !== "LOCAL";
    const isWatched = isPosterWatched(preview);
    const removesFromLibrary = isSaved && (target.libraryItem !== null || !remote);
    const animationKey =
      target.libraryItem != null && target.libraryListKey != null
        ? librarySectionItemKey(target.libraryListKey, target.libraryItem)
        : null;
    const subtitle = preview.releaseInfo?.trim()
      ? formatReleaseDateForDisplay(preview.releaseInfo)
      : preview.type.charAt(0).toUpperCase() + preview.type.slice(1);
    const actions: PosterZoomAction[] = [
      {
        icon: isSaved ? "deleteOutline" : "add",
        label: isSaved ? t("hero_remove_from_library") : t("hero_add_to_library"),
        isDestructive: removesFromLibrary,
        exitAnimation: removesFromLibrary && !remote ? "disintegrate" : "collapse",
        onSelected: () => {
          if (target.libraryItem != null) {
            if (remote) {
              void removeRemoteLibraryMembership(
                target,
                item,
                removesFromLibrary,
                animationKey,
              );
            } else {
              void toggleLibrary(target, true, removesFromLibrary, animationKey);
            }
          } else if (!remote) {
            void toggleLibrary(target, isSaved, false, null);
          } else {
            // Remote library source from Home, catalog or search: the picker chooses the lists
            // for both Add and Remove (`MainAppContent` poster actions).
            void openListPickerForItem(item);
          }
        },
      },
      {
        icon: isWatched ? "checkCircle" : "checkCircleOutline",
        label: isWatched ? t("hero_mark_unwatched") : t("hero_mark_watched"),
        onSelected: () => void posterToggleWatched(preview).catch((error) => console.warn("watched toggle failed", error)),
      },
    ];
    return { target, subtitle, actions };
  }

  /**
   * A Library poster in a remote library source: removes only the section's list when it has a
   * list key (`removeFromList`), otherwise every membership (`applyMembershipChanges` all false).
   */
  async function removeRemoteLibraryMembership(
    target: PosterActionTarget,
    item: LibraryItem,
    removesFromLibrary: boolean,
    animationKey: string | null,
  ) {
    const listKey = target.libraryListKey?.trim() ?? "";
    try {
      await withRemovalConfirmation(item.name, async (confirmed) => {
        const request =
          removesFromLibrary && animationKey !== null
            ? libraryDisintegrationRequests.arm(animationKey)
            : null;
        try {
          if (listKey === "") {
            const snapshot = await libraryMembershipSnapshot(item);
            const desired: Record<string, boolean> = {};
            for (const key of Object.keys(snapshot)) desired[key] = false;
            await libraryApplyMembership(item, desired, confirmed);
          } else {
            await libraryRemoveFromList(item, listKey, confirmed);
          }
        } catch (failure) {
          if (request) libraryDisintegrationRequests.cancel(request);
          throw failure;
        }
      });
      notifyLocalLibraryChange();
    } catch (failure) {
      if (failure instanceof RemovalCancelled) return;
      console.warn("library removal failed", failure);
      const message = String(failure).trim();
      showToast(message !== "" ? localizeMessage(message) : t("tracking_lists_update_failed"));
    }
  }

  /** A library entry is removed; any other poster toggles its local saved state. */
  async function toggleLibrary(
    target: PosterActionTarget,
    isSaved: boolean,
    removesFromLibrary: boolean,
    animationKey: string | null,
  ) {
    const preview = target.preview;
    const request =
      removesFromLibrary && animationKey !== null
        ? libraryDisintegrationRequests.arm(animationKey)
        : null;
    try {
      if (target.libraryItem || isSaved) await libraryRemove(preview.type, preview.id, preview.name);
      else await libraryAdd(previewToLibrary(preview));
      notifyLocalLibraryChange();
    } catch (error) {
      if (request) libraryDisintegrationRequests.cancel(request);
      console.warn("library toggle failed", error);
    }
  }

  function dismiss() {
    posterActions.target = null;
  }
</script>

{#if open}
  {#key open.target}
    <NuvioPosterZoomActionOverlay
      title={open.target.preview.name}
      subtitle={open.subtitle}
      anchor={open.target.anchor}
      actions={open.actions}
      onDismissed={dismiss}
    />
  {/key}
{/if}
