<script lang="ts">
  import { t } from "./i18n.svelte";

  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onDestroy, onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import NuvioModalBottomSheet from "./NuvioModalBottomSheet.svelte";
  import NuvioPrimaryButton from "./NuvioPrimaryButton.svelte";
  import {
    LIBRARY_LIST_CONTEXT_CHANGED,
    mdblistLibraryCreateList,
    mdblistLibraryDeleteList,
    mdblistLibraryTabs,
    mdblistLibraryUpdateList,
    type LibraryListPrivacy,
    type TrackingLibraryTab,
  } from "./api";

  // Port of `LibraryListManagementButton` + `LibraryListManagementDialog` +
  // `LibraryListEditor` + `LibraryListController` for the MDBList list manager
  // (`MdbListLibraryWriter`: private/public lists, no descriptions, no reordering).
  let { onClose }: { onClose: () => void } = $props();

  type Mode = "MANAGE" | "EDIT" | "DELETE";
  const PRIVACY_OPTIONS: LibraryListPrivacy[] = ["PRIVATE", "PUBLIC"];
  const PRIVACY_LABELS: Record<LibraryListPrivacy, string> = {
    PRIVATE: "library_list_private",
    PUBLIC: "library_list_public",
    LINK: "library_list_link",
    FRIENDS: "library_list_friends",
  };
  /** `privacyIcon` (`LibraryListEditor.kt:134-139`). */
  const PRIVACY_ICONS = { PRIVATE: "lock", PUBLIC: "public", LINK: "link", FRIENDS: "people" } as const;
  const PRIVACY_DESCRIPTIONS: Partial<Record<LibraryListPrivacy, string>> = {
    PRIVATE: "library_list_private_description",
    PUBLIC: "library_list_public_description",
  };

  interface DialogState {
    instance: number;
    mode: Mode;
    key: string | null;
    name: string;
    description: string;
    privacy: LibraryListPrivacy;
    isPending: boolean;
    error: string | null;
  }

  let tabs = $state<TrackingLibraryTab[]>([]);
  let dialog = $state<DialogState | null>(null);
  let sequence = 0;
  const nameFieldId = `library-list-name-${Math.random().toString(36).slice(2)}`;

  function freshState(
    mode: Mode,
    key: string | null = null,
    name = "",
    description = "",
    privacy: LibraryListPrivacy = PRIVACY_OPTIONS[0],
  ): DialogState {
    return { instance: ++sequence, mode, key, name, description, privacy, isPending: false, error: null };
  }

  const personalTabs = $derived(tabs.filter((tab) => tab.kind === "PERSONAL"));
  const editing = $derived(dialog?.key != null ? personalTabs.find((tab) => tab.key === dialog!.key) ?? null : null);
  const creating = $derived(dialog?.mode === "EDIT" && dialog.key === null);

  /** `LibraryManagementContext` (profile + MDBList account generation) the dialog opened with;
   *  `undefined` until the first load. */
  let context: string | null | undefined = undefined;
  let destroyed = false;
  const stops: UnlistenFn[] = [];

  /** `provider.snapshot().tabs`, read again whenever the library changes, and `reconcileContext`
   *  (`LibraryListManagementController.kt:37-39`): another profile, account or library source
   *  dismisses the dialog. */
  async function loadTabs() {
    try {
      const result = await mdblistLibraryTabs();
      if (destroyed) return;
      tabs = result.tabs;
      if (result.context === null || (context !== undefined && result.context !== context)) {
        onClose();
        return;
      }
      context = result.context;
    } catch (failure) {
      console.warn("mdblist library tabs failed", failure);
    }
  }

  function open() {
    dialog = freshState("MANAGE");
  }

  function create() {
    dialog = freshState("EDIT");
  }

  function edit(tab: TrackingLibraryTab) {
    const privacy =
      tab.privacy && PRIVACY_OPTIONS.includes(tab.privacy) ? tab.privacy : PRIVACY_OPTIONS[0];
    dialog = freshState("EDIT", tab.key, tab.title, "", privacy);
  }

  function requestDelete(tab: TrackingLibraryTab) {
    dialog = freshState("DELETE", tab.key, tab.title);
  }

  function editDraft(update: Partial<Pick<DialogState, "name" | "description" | "privacy">>) {
    const draft = dialog;
    if (!draft || draft.isPending || draft.mode !== "EDIT") return;
    dialog = { ...draft, ...update, error: null };
  }

  async function submit() {
    const draft = dialog;
    if (!draft || draft.isPending || draft.mode === "MANAGE") return;
    if (draft.mode === "EDIT" && draft.name.trim() === "") return;
    // `currentContext() != draft.context` → dismiss; the commands check it again (`listManager`).
    const target = context;
    if (!target) {
      if (target === null) onClose();
      return;
    }
    const pending = { ...draft, isPending: true, error: null };
    dialog = pending;
    const instance = draft.instance;
    const isCurrent = () => dialog?.instance === instance;
    try {
      if (draft.mode === "DELETE") {
        await mdblistLibraryDeleteList(target, draft.key as string);
      } else if (draft.key === null) {
        await mdblistLibraryCreateList(target, draft.name, draft.privacy);
      } else {
        await mdblistLibraryUpdateList(target, draft.key, draft.name, draft.privacy);
      }
      if (isCurrent()) {
        dialog = freshState("MANAGE");
        void loadTabs();
      }
    } catch (failure) {
      // A changed account (`CancellationException` or the `listManager` check): the draft is
      // restored without an error and the dialog dismissed (`submit`'s `finally`).
      if (String(failure) === LIBRARY_LIST_CONTEXT_CHANGED) {
        if (isCurrent()) dialog = draft;
        onClose();
        return;
      }
      if (isCurrent()) dialog = { ...pending, isPending: false, error: String(failure) };
    }
  }

  function titleLabel(): string {
    if (!dialog) return "";
    if (dialog.mode === "MANAGE") return t("library_manage_lists");
    if (dialog.mode === "DELETE") return t("library_list_delete");
    return creating ? t("library_create_list") : t("library_edit_list");
  }

  /** `errorMessage ?: library_list_save_failed / library_list_delete_failed`: the MDBList
   *  commands reject with the `mdbListMessageResource` key (`LibraryListManagementButton.kt:47-48`). */
  function errorText(draft: DialogState): string {
    const message = draft.error?.trim() ?? "";
    if (message !== "") return t(message);
    return draft.mode === "DELETE" ? t("library_list_delete_failed") : t("library_list_save_failed");
  }

  onMount(() => {
    // `LibraryListManagementButton`: the add button opens the create editor directly.
    create();
    void loadTabs();
    for (const event of ["library-changed", "cloud-sync", "mdblist-auth-changed"]) {
      void listen(event, () => void loadTabs()).then((stop) => (destroyed ? stop() : stops.push(stop)));
    }
  });

  onDestroy(() => {
    destroyed = true;
    stops.forEach((stop) => stop());
  });
</script>

{#if dialog}
  <!-- `LibraryListManagementDialog` is a `NuvioModalBottomSheet` (`LibraryListManagementDialog.kt:66-81`):
       a column at most 640 dp tall, `sheetPadding` 20 dp at the sides and bottom, `listGap` 12 dp. -->
  <NuvioModalBottomSheet label={titleLabel()} onDismissRequest={onClose}>
    <div class="sheet-content">
      <!-- Header row (`LibraryListManagementDialog.kt:82-101`): Back (`AutoMirrored.Rounded.ArrowBack`,
           content colour) when the state has a key, the titleLarge SemiBold title, then Close
           (`Rounded.Close`, textMuted). Material 3 `IconButton`s: 48 dp targets, 24 dp icons. -->
      <div class="dialog-header">
        {#if dialog.key !== null}
          <button
            type="button"
            class="icon-button back"
            aria-label={t("action_back")}
            title={t("action_back")}
            disabled={dialog.isPending}
            onclick={open}
          >
            <Icon name="arrowBack" size={24} />
          </button>
        {/if}
        <h3 class="dialog-title">{titleLabel()}</h3>
        <button
          type="button"
          class="icon-button close"
          aria-label={t("action_close")}
          title={t("action_close")}
          disabled={dialog.isPending}
          onclick={onClose}
        >
          <Icon name="roundedClose" size={24} />
        </button>
      </div>

      {#if dialog.mode === "MANAGE"}
        {#if personalTabs.length === 0}
          <!-- `LibraryListRows` empty state (`LibraryListRows.kt:37-46`). -->
          <div class="empty-lists">
            <Icon name="listAlt" size={36} />
            <p>{t("library_lists_empty")}</p>
          </div>
        {:else}
          <!-- `LibraryListRows` (`LibraryListRows.kt:48-68`). -->
          <div class="list-rows">
            {#each personalTabs as tab (tab.key)}
              <button type="button" class="list-row" onclick={() => edit(tab)}>
                <Icon name="listAlt" size={24} className="list-icon" />
                <span class="list-copy">
                  <span class="list-title">{tab.title}</span>
                  {#if tab.privacy}
                    <span class="list-privacy">{t(PRIVACY_LABELS[tab.privacy])}</span>
                  {/if}
                </span>
                <Icon name="keyboardArrowRight" size={20} className="chevron" />
              </button>
            {/each}
          </div>
        {/if}
      {:else if dialog.mode === "EDIT"}
        <!-- `LibraryListEditor` (`LibraryListEditor.kt:51-122`). -->
        <div class="editor">
          <div class="field" class:filled={dialog.name !== ""} class:disabled={dialog.isPending}>
            <input
              id={nameFieldId}
              type="text"
              placeholder=" "
              autocomplete="off"
              spellcheck="false"
              value={dialog.name}
              disabled={dialog.isPending}
              oninput={(event) => editDraft({ name: (event.currentTarget as HTMLInputElement).value })}
              onkeydown={(event) => {
                if (event.key === "Enter" && !dialog?.isPending && dialog && dialog.name.trim() !== "") void submit();
              }}
            />
            <label for={nameFieldId}>{t("library_list_name")}</label>
          </div>
          <div class="privacy-field">
            <span class="privacy-label">{t("library_list_privacy")}</span>
            <div class="privacy-options" role="radiogroup">
              {#each PRIVACY_OPTIONS as privacy (privacy)}
                {@const selected = dialog.privacy === privacy}
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  class="privacy-option"
                  class:selected
                  disabled={dialog.isPending}
                  onclick={() => editDraft({ privacy })}
                >
                  <Icon name={PRIVACY_ICONS[privacy]} size={20} />
                  <span>{t(PRIVACY_LABELS[privacy])}</span>
                </button>
              {/each}
            </div>
            {#if PRIVACY_DESCRIPTIONS[dialog.privacy]}
              <p class="privacy-description">{t(PRIVACY_DESCRIPTIONS[dialog.privacy] ?? "")}</p>
            {/if}
          </div>
        </div>
      {:else}
        <p class="delete-message">
          {t("library_list_delete_message", dialog.name)}
        </p>
      {/if}

      {#if dialog.error}
        <p class="error-message">{errorText(dialog)}</p>
      {/if}

      {#if dialog.mode === "MANAGE"}
        <NuvioPrimaryButton text={t("library_create_list")} onclick={create} />
      {:else if dialog.mode === "EDIT"}
        <NuvioPrimaryButton
          text={dialog.isPending ? t("action_saving") : creating ? t("library_create_list_action") : t("action_save")}
          enabled={!dialog.isPending && dialog.name.trim() !== ""}
          onclick={() => void submit()}
        />
        <div class="secondary-action">
          {#if creating}
            <button type="button" class="text-button" disabled={dialog.isPending} onclick={open}>{t("library_manage_lists")}</button>
          {:else if editing}
            <button
              type="button"
              class="text-button danger"
              disabled={dialog.isPending}
              onclick={() => requestDelete(editing)}
            >
              <Icon name="roundedDeleteOutline" size={24} />
              <span class="text-button-label">{t("library_list_delete_action")}</span>
            </button>
          {/if}
        </div>
      {:else}
        <!-- DELETE: a `TextButton` Cancel and a danger `Button` (52 dp) sharing the row 8 dp apart,
             top-aligned (`LibraryListManagementDialog.kt:161-174`). -->
        <div class="delete-actions">
          <button type="button" class="text-button" disabled={dialog.isPending} onclick={open}>{t("action_cancel")}</button>
          <button type="button" class="danger-button" disabled={dialog.isPending} onclick={() => void submit()}>
            {t("library_list_delete_action")}
          </button>
        </div>
      {/if}
    </div>
  </NuvioModalBottomSheet>
{/if}

<style>
  .sheet-content {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    max-height: 640px;
    padding: 0 20px 20px;
  }

  .dialog-header {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
  }

  .dialog-title {
    flex: 1 1 auto;
    margin: 0;
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* Material 3 `IconButton`: a 48 dp target around the 40 dp state layer and the 24 dp icon.
     Back takes the sheet's content colour (onSurface at 38 % when disabled); Close is tinted
     textMuted, which a disabled `IconButton` does not change. */
  .icon-button {
    position: relative;
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .icon-button::before {
    position: absolute;
    inset: 4px;
    border-radius: 50%;
    content: "";
  }

  :root:not([data-nav-active="true"]) .icon-button:hover:not(:disabled)::before {
    background: color-mix(in srgb, currentColor 8%, transparent);
  }

  .icon-button.close {
    color: var(--nuvio-text-muted);
  }

  .icon-button.back:disabled {
    color: rgb(245 247 248 / 38%);
  }

  .icon-button:disabled {
    cursor: default;
  }

  /* `LazyColumn` with 8 dp between rows; `weight(1f, fill = false)` scrolls inside the sheet. */
  .list-rows {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    overflow-y: auto;
  }

  /* `Surface(compactCard, surfaceCard, textPrimary)` with a 16 dp padded row, 14 dp gaps. */
  .list-row {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 14px;
    width: 100%;
    padding: 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    text-align: left;
    font: inherit;
    cursor: pointer;
  }

  .list-row :global(.list-icon),
  .list-row :global(.chevron) {
    color: var(--nuvio-text-muted);
  }

  .list-copy {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  /* titleMedium (16 / 20) at FontWeight.Medium, two lines at most. */
  .list-title {
    font-size: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  /* bodySmall (default font, 12 / 16, 0.4 sp) in textMuted. */
  .list-privacy {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  /* Empty state: 28 dp vertical padding, 14 dp gap, a 36 dp ListAlt and bodyLarge in textMuted. */
  .empty-lists {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 28px 0;
    color: var(--nuvio-text-muted);
  }

  .empty-lists p {
    margin: 0;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: center;
  }

  /* `Column(verticalScroll, spacedBy(20.dp))`, `weight(1f, fill = false)` in the sheet. */
  .editor {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    gap: 20px;
    min-height: 0;
    overflow-y: auto;
    padding-top: 8px;
  }

  /* `OutlinedTextField`: 56 dp, `compactCard` 12 dp, `surfaceCard` container, `borderDefault`
     outline (`borderFocus` 2 dp when focused), bodyLarge text, the label inside until the field
     is focused or filled, then bodySmall on the outline (onSurfaceVariant, primary when focused). */
  .field {
    position: relative;
    flex: 0 0 auto;
  }

  .field input {
    box-sizing: border-box;
    width: 100%;
    height: 56px;
    margin: 0;
    padding: 0 16px;
    border: 1px solid #252a2a;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .field input:focus {
    border: 2px solid var(--nuvio-focus-ring);
    padding-left: 15px;
  }

  .field label {
    position: absolute;
    top: 17px;
    left: 16px;
    padding: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    pointer-events: none;
    transition:
      top 150ms ease,
      left 150ms ease,
      font-size 150ms ease,
      line-height 150ms ease;
  }

  /* The notch: sheet surface above the outline, field container below it. */
  .field input:focus + label,
  .field input:not(:placeholder-shown) + label,
  .field.filled label {
    top: -8px;
    left: 12px;
    padding: 0 4px;
    background: linear-gradient(var(--nuvio-surface) 50%, var(--nuvio-surface-card) 50%);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .field input:focus + label {
    color: var(--nuvio-accent);
  }

  /* Material 3 disabled field: text and label at 38 %, outline at 12 %. */
  .field.disabled input {
    border-color: rgb(245 247 248 / 12%);
    color: rgb(245 247 248 / 38%);
  }

  .field.disabled label {
    color: rgb(245 247 248 / 38%);
  }

  .privacy-field {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* labelLarge (14 / 18 SemiBold) in the sheet content colour. */
  .privacy-label {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `privacyOptions.chunked(2)`: rows of two `weight(1f)` cells, 8 dp apart. */
  .privacy-options {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  /* `Surface(compactCard)` + `Row(padding 14 dp, spacedBy 10 dp)`: a 20 dp icon and labelLarge.
     Unselected: surfaceCard, borderSubtle, textMuted. Selected: accent at 12 % / 50 %, accent. */
  .privacy-option {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px;
    /* Compose draws the 1 dp border inside the surface: 1 + 13 = the 14 dp padding. */
    padding: 13px;
    border: 1px solid rgb(37 42 42 / 55%);
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }

  .privacy-option.selected {
    border-color: color-mix(in srgb, var(--nuvio-accent) 50%, transparent);
    background: color-mix(in srgb, var(--nuvio-accent) 12%, transparent);
    color: var(--nuvio-accent);
  }

  /* While pending the content is textDisabled (textMuted at 38 %); the surface does not change. */
  .privacy-option:disabled {
    color: rgb(150 156 163 / 38%);
    cursor: default;
  }

  /* bodySmall in textMuted. */
  .privacy-description {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  /* bodyLarge in textMuted, scrolling inside the sheet. */
  .delete-message {
    flex: 0 1 auto;
    min-height: 0;
    margin: 0;
    overflow-y: auto;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  /* bodyMedium in danger. */
  .error-message {
    margin: 0;
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .secondary-action {
    display: flex;
    justify-content: center;
  }

  /* Material 3 `TextButton`: at least 40 dp tall and 58 dp wide, 12 × 8 dp padding, full corners,
     labelLarge in primary (the accent); disabled content onSurface at 38 %. */
  .text-button {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 58px;
    min-height: 40px;
    padding: 8px 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .text-button:hover:not(:disabled) {
    background: color-mix(in srgb, currentColor 8%, transparent);
  }

  /* Delete: a 24 dp `Rounded.DeleteOutline` and the label 6 dp after it, both in danger. */
  .text-button.danger {
    color: var(--nuvio-danger);
  }

  .text-button-label {
    padding-left: 6px;
  }

  .text-button:disabled {
    color: rgb(245 247 248 / 38%);
    cursor: default;
  }

  .delete-actions {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  .delete-actions > * {
    flex: 1 1 0;
    min-width: 0;
  }

  /* `Button` in danger / onAccent, at least 52 dp, `shapes.button` 16 dp, 24 × 8 dp padding,
     labelLarge; disabled uses the Material 3 defaults (onSurface at 12 % / 38 %). */
  .danger-button {
    min-height: 52px;
    padding: 8px 24px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-danger);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .danger-button:disabled {
    background: rgb(245 247 248 / 12%);
    color: rgb(245 247 248 / 38%);
    cursor: default;
  }
</style>
