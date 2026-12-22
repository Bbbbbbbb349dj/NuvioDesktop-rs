<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import Icon from "../../../lib/Icon.svelte";
  import NuvioPrimaryButton from "../../../lib/NuvioPrimaryButton.svelte";
  import LanguageSelectionDialog from "../../../lib/settings/LanguageSelectionDialog.svelte";
  import SettingsOutlinedTextField from "../../../lib/settings/SettingsOutlinedTextField.svelte";
  import SettingsRow from "../../../lib/settings/SettingsRow.svelte";
  import { showToast } from "../../../lib/toast/toast.svelte";
  import { ensureUsenetLoaded, updateUsenetSources, usenet } from "../../../lib/usenet/usenet.svelte";
  import {
    usenetExportRanking,
    usenetImportRanking,
    usenetPreviewRanking,
    usenetRankingDraft,
    type RankingPreview,
    type StreamRankingAction,
    type StreamRankingCondition,
    type StreamRankingField,
    type StreamRankingKey,
    type StreamRankingOperator,
    type StreamRankingProfile,
    type StreamRankingRule,
    type StreamRankingTier,
    type StreamReleaseQuality,
  } from "../../../lib/usenet/usenetApi";
  import {
    DEFAULT_SAMPLES,
    MAX_CONDITIONS,
    MAX_RULES,
    MAX_TIERS,
    QUALITIES,
    RANKING_ACTIONS,
    RANKING_FIELDS,
    RANKING_KEYS,
    RESOLUTIONS,
    addCondition,
    addPriority,
    addRule,
    addTier,
    formatNumber,
    moved,
    operatorsFor,
    parseLanguages,
    parseNumber,
    parseWhole,
    replaced,
    setRuleAction,
    toggled,
    unusedKeys,
    withField,
    without,
  } from "../../../lib/usenet/rankingEditing";
  import UsenetChip from "./UsenetChip.svelte";
  import UsenetParsedField from "./UsenetParsedField.svelte";
  import UsenetSwitchLine from "./UsenetSwitchLine.svelte";

  // Port of `usenetSortingContent` (`UsenetSortingPage.kt`): the custom sorting editor, NuvioTV's
  // phone editor as a settings page. Edits stay a draft until Save, which validates the profile
  // and makes it the active sorting of this profile's results.
  type Choice =
    | { kind: "priorityKey"; index: number }
    | { kind: "addPriority" }
    | { kind: "bucket" }
    | { kind: "conditionField"; rule: number; condition: number };

  let draft = $state<StreamRankingProfile | null>(null);
  let dirty = $state(false);
  let error = $state<string | null>(null);
  let expandedRule = $state<number | null>(null);
  let choice = $state<Choice | null>(null);
  let mediaType = $state<"movie" | "series">("movie");
  let samples = $state(DEFAULT_SAMPLES);
  let preview = $state<RankingPreview | null>(null);
  let previewError = $state<string | null>(null);

  const loaded = $derived(usenet.state?.loaded ?? false);

  onMount(() => {
    void ensureUsenetLoaded();
  });

  // `remember(uiState.loaded)`: the draft starts again once the sources are loaded.
  $effect(() => {
    if (loaded) void loadDraft();
  });

  async function loadDraft() {
    try {
      draft = await usenetRankingDraft();
    } catch {
      draft = null;
    }
  }

  function message(failure: unknown): string {
    return typeof failure === "string" && failure ? failure : t("usenet_ranking_invalid");
  }

  function edit(change: (profile: StreamRankingProfile) => StreamRankingProfile) {
    if (!draft) return;
    draft = change($state.snapshot(draft) as StreamRankingProfile);
    dirty = true;
    error = null;
    preview = null;
  }

  function editRule(index: number, change: (rule: StreamRankingRule) => StreamRankingRule) {
    edit((profile) => {
      const rule = profile.rules[index];
      return rule ? { ...profile, rules: replaced(profile.rules, index, change(rule)) } : profile;
    });
  }

  function editTier(index: number, change: (tier: StreamRankingTier) => StreamRankingTier) {
    edit((profile) => {
      const tier = profile.tiers[index];
      return tier ? { ...profile, tiers: replaced(profile.tiers, index, change(tier)) } : profile;
    });
  }

  async function save() {
    const profile = draft ? ($state.snapshot(draft) as StreamRankingProfile) : null;
    if (!profile) return;
    const failure = await updateUsenetSources((sources) => ({
      ...sources,
      ranking: { ...sources.ranking, preset: "CUSTOM", custom: profile },
    }));
    if (failure === null) {
      dirty = false;
      error = null;
      showToast(t("usenet_ranking_saved"));
    } else {
      error = message(failure);
    }
  }

  async function discard() {
    await loadDraft();
    dirty = false;
    error = null;
    preview = null;
  }

  async function runPreview() {
    if (!draft) return;
    try {
      preview = await usenetPreviewRanking($state.snapshot(draft) as StreamRankingProfile, samples, mediaType);
      previewError = null;
    } catch (failure) {
      preview = null;
      previewError = message(failure);
    }
  }

  async function copyProfile() {
    if (!draft) return;
    try {
      await navigator.clipboard.writeText(await usenetExportRanking($state.snapshot(draft) as StreamRankingProfile));
      showToast(t("usenet_ranking_copied"));
    } catch {
      // The clipboard can be unavailable; nothing was copied.
    }
  }

  async function pasteProfile() {
    let text = "";
    try {
      text = (await navigator.clipboard.readText()) ?? "";
    } catch {
      text = "";
    }
    if (!text.trim()) {
      error = t("usenet_ranking_clipboard_empty");
      return;
    }
    try {
      const imported = await usenetImportRanking(text);
      edit(() => imported);
      expandedRule = null;
      showToast(t("usenet_ranking_imported"));
    } catch (failure) {
      error = message(failure);
    }
  }

  function resolutionName(resolution: number): string {
    return resolution === 2160 ? "4K" : `${resolution}p`;
  }

  // `qualityName`: upstream's fixed names, the same in every language.
  const QUALITY_NAMES: Record<StreamReleaseQuality, string> = {
    REMUX: "Remux",
    BLURAY: "Blu-ray",
    WEB_DL: "WEB-DL",
    WEBRIP: "WEBRip",
    HDTV: "HDTV",
    DVD: "DVD",
    CAM: "CAM",
    UNKNOWN: "Unknown",
  };

  const KEY_LABELS: Record<StreamRankingKey, string> = {
    TIER: "usenet_ranking_key_tier",
    SCORE: "usenet_ranking_key_score",
    LANGUAGE: "usenet_ranking_key_language",
    RESOLUTION: "usenet_ranking_key_resolution",
    QUALITY: "usenet_ranking_key_quality",
    SIZE: "usenet_ranking_key_size",
    AGE: "usenet_ranking_key_age",
    INDEXER: "usenet_ranking_key_indexer",
    SIZE_PREFERENCE: "usenet_ranking_key_size_preference",
  };

  const FIELD_LABELS: Record<StreamRankingField, string> = {
    TITLE: "usenet_ranking_field_title",
    GROUP: "usenet_ranking_field_group",
    QUALITY: "usenet_ranking_key_quality",
    RESOLUTION: "usenet_ranking_key_resolution",
    CODEC: "usenet_ranking_field_codec",
    VISUAL: "usenet_ranking_field_visual",
    AUDIO: "usenet_ranking_field_audio",
    LANGUAGE: "usenet_ranking_field_language",
    INDEXER: "usenet_ranking_field_indexer",
    SIZE_GB: "usenet_ranking_key_size",
    AGE_DAYS: "usenet_ranking_field_age",
    MEDIA_TYPE: "usenet_ranking_field_media",
  };

  const OPERATOR_LABELS: Record<StreamRankingOperator, string> = {
    IS: "usenet_ranking_is",
    IS_NOT: "usenet_ranking_is_not",
    CONTAINS: "usenet_ranking_contains",
    MATCHES: "usenet_ranking_matches",
    AT_LEAST: "usenet_ranking_at_least",
    AT_MOST: "usenet_ranking_at_most",
  };

  const ACTION_LABELS: Record<StreamRankingAction, string> = {
    BOOST: "usenet_ranking_boost",
    EXCLUDE: "usenet_ranking_exclude",
    REQUIRE: "usenet_ranking_require",
  };

  const keyLabel = (key: StreamRankingKey) => t(KEY_LABELS[key]);
  const fieldLabel = (field: StreamRankingField) => t(FIELD_LABELS[field]);

  function ruleSummary(rule: StreamRankingRule): string {
    return [
      rule.action === "BOOST"
        ? t("usenet_ranking_score_value", String(rule.score))
        : rule.action === "EXCLUDE"
          ? t("usenet_ranking_exclude")
          : t("usenet_ranking_require"),
      rule.enabled ? null : t("usenet_ranking_disabled"),
    ]
      .filter((part): part is string => part !== null)
      .join(" · ");
  }

  function updateCondition(ruleIndex: number, position: number, change: (condition: StreamRankingCondition) => StreamRankingCondition) {
    editRule(ruleIndex, (rule) => {
      const condition = rule.conditions[position];
      return condition ? { ...rule, conditions: replaced(rule.conditions, position, change(condition)) } : rule;
    });
  }
</script>

{#snippet itemActions(index: number, count: number, onMove: (offset: number) => void, onRemove: () => void)}
  <div class="item-actions">
    <button type="button" class="text" disabled={index <= 0} onclick={() => onMove(-1)}>{t("usenet_ranking_up")}</button>
    <button type="button" class="text" disabled={index >= count - 1} onclick={() => onMove(1)}>{t("usenet_ranking_down")}</button>
    <span class="spacer"></span>
    <button type="button" class="text danger" onclick={onRemove}>{t("usenet_ranking_remove")}</button>
  </div>
{/snippet}

{#snippet addButton(text: string, onclick: () => void)}
  <button type="button" class="text add" {onclick}>
    <Icon name="roundedAdd" size={18} />
    <span>{text}</span>
  </button>
{/snippet}

{#if draft}
  {@const profile = draft}
  <section class="settings-section">
    <h3 class="section-label">{t("usenet_ranking_section_profile")}</h3>
    <div class="group">
      <div class="editor">
        <p class="hint">{t("usenet_ranking_intro")}</p>
        {#if error !== null}
          <p class="error">{error}</p>
        {:else if dirty}
          <p class="draft">{t("usenet_ranking_draft")}</p>
        {/if}
        <NuvioPrimaryButton text={t("usenet_save")} enabled={loaded} onclick={() => void save()} />
        {#if dirty}
          <button type="button" class="text start" onclick={() => void discard()}>{t("usenet_ranking_discard")}</button>
        {/if}
        <SettingsOutlinedTextField
          bind:value={() => profile.name, (value) => edit((it) => ({ ...it, name: value }))}
          label={t("usenet_ranking_name")}
        />
        <UsenetParsedField
          value={profile.preferredLanguages}
          label={t("usenet_ranking_languages")}
          format={(value: string[]) => value.join(", ")}
          parse={parseLanguages}
          onValue={(value: string[]) => edit((it) => ({ ...it, preferredLanguages: value }))}
        />
        <p class="hint">{t("usenet_ranking_languages_hint")}</p>
        <UsenetParsedField
          value={profile.preferredMovieSizeGb}
          label={t("usenet_ranking_movie_size")}
          format={formatNumber}
          parse={parseNumber}
          onValue={(value: number) => edit((it) => ({ ...it, preferredMovieSizeGb: value }))}
        />
        <UsenetParsedField
          value={profile.preferredEpisodeSizeGb}
          label={t("usenet_ranking_episode_size")}
          format={formatNumber}
          parse={parseNumber}
          onValue={(value: number) => edit((it) => ({ ...it, preferredEpisodeSizeGb: value }))}
        />
        <p class="hint">{t("usenet_ranking_size_hint")}</p>
      </div>
      <div class="divider"></div>
      <SettingsRow
        title={t("usenet_ranking_bucket")}
        description={`${profile.topPerBucket} · ${t("usenet_ranking_bucket_hint")}`}
        onclick={() => (choice = { kind: "bucket" })}
      />
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_ranking_priorities")}</h3>
    <div class="group">
      <div class="editor"><p class="hint">{t("usenet_ranking_priorities_hint")}</p></div>
      {#each profile.sort as sort, index (sort.key)}
        <div class="divider"></div>
        <div class="priority">
          <button type="button" class="priority-label" onclick={() => (choice = { kind: "priorityKey", index })}>
            <span class="priority-title">{index + 1}. {keyLabel(sort.key)}</span>
            <span class="priority-order">{sort.descending ? t("usenet_ranking_descending") : t("usenet_ranking_ascending")}</span>
          </button>
          <button
            type="button"
            class="icon"
            aria-label={t("usenet_ranking_ascending")}
            onclick={() => edit((it) => ({ ...it, sort: replaced(it.sort, index, { ...sort, descending: !sort.descending }) }))}
          >
            <Icon name="roundedSwapVert" />
          </button>
          <button
            type="button"
            class="icon"
            aria-label={t("usenet_ranking_up")}
            disabled={index <= 0}
            onclick={() => edit((it) => ({ ...it, sort: moved(it.sort, index, -1) }))}
          >
            <Icon name="keyboardArrowUp" />
          </button>
          <button
            type="button"
            class="icon"
            aria-label={t("usenet_ranking_down")}
            disabled={index >= profile.sort.length - 1}
            onclick={() => edit((it) => ({ ...it, sort: moved(it.sort, index, 1) }))}
          >
            <Icon name="keyboardArrowDown" />
          </button>
          <button
            type="button"
            class="icon"
            aria-label={t("usenet_ranking_remove")}
            onclick={() => edit((it) => ({ ...it, sort: without(it.sort, index) }))}
          >
            <Icon name="roundedClose" />
          </button>
        </div>
      {/each}
      {#if unusedKeys(profile).length > 0}
        <div class="divider"></div>
        <div class="add-row">{@render addButton(t("usenet_ranking_add_priority"), () => (choice = { kind: "addPriority" }))}</div>
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_ranking_tiers")}</h3>
    <div class="group">
      <div class="editor"><p class="hint">{t("usenet_ranking_tiers_hint")}</p></div>
      {#each profile.tiers as tier, index (index)}
        <div class="divider"></div>
        <div class="editor">
          <SettingsOutlinedTextField
            bind:value={() => tier.name, (value) => editTier(index, (it) => ({ ...it, name: value }))}
            label={`${index + 1}. ${t("usenet_ranking_tier_name")}`}
          />
          <p class="label">{t("usenet_ranking_resolutions")}</p>
          <div class="chips">
            {#each RESOLUTIONS as resolution (resolution)}
              <UsenetChip
                label={resolutionName(resolution)}
                selected={tier.resolutions.includes(resolution)}
                onclick={() => editTier(index, (it) => ({ ...it, resolutions: toggled(it.resolutions, resolution) }))}
              />
            {/each}
          </div>
          <p class="label">{t("usenet_ranking_qualities")}</p>
          <div class="chips">
            {#each QUALITIES as quality (quality)}
              <UsenetChip
                label={QUALITY_NAMES[quality]}
                selected={tier.qualities.includes(quality)}
                onclick={() => editTier(index, (it) => ({ ...it, qualities: toggled(it.qualities, quality) }))}
              />
            {/each}
          </div>
          {@render itemActions(
            index,
            profile.tiers.length,
            (offset) => edit((it) => ({ ...it, tiers: moved(it.tiers, index, offset) })),
            () => edit((it) => ({ ...it, tiers: without(it.tiers, index) })),
          )}
        </div>
      {/each}
      {#if profile.tiers.length < MAX_TIERS}
        <div class="divider"></div>
        <div class="add-row">
          {@render addButton(t("usenet_ranking_add_tier"), () => edit((it) => addTier(it, t("usenet_ranking_tier_name"))))}
        </div>
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_ranking_rules")}</h3>
    <div class="group">
      <div class="editor">
        <p class="hint">{t("usenet_ranking_rules_hint")}</p>
        <p class="hint">{t("usenet_ranking_values_hint")}</p>
      </div>
      {#each profile.rules as rule, index (index)}
        <div class="divider"></div>
        <SettingsRow
          title={rule.name}
          description={ruleSummary(rule)}
          onclick={() => (expandedRule = expandedRule === index ? null : index)}
        />
        {#if expandedRule === index}
          <div class="editor">
            <SettingsOutlinedTextField
              bind:value={() => rule.name, (value) => editRule(index, (it) => ({ ...it, name: value }))}
              label={t("usenet_ranking_rule_name")}
            />
            <UsenetSwitchLine
              title={t("usenet_ranking_enabled")}
              checked={rule.enabled}
              onchange={(value) => editRule(index, (it) => ({ ...it, enabled: value }))}
            />
            <p class="label">{t("usenet_ranking_action")}</p>
            <div class="chips">
              {#each RANKING_ACTIONS as action (action)}
                <UsenetChip
                  label={t(ACTION_LABELS[action])}
                  selected={rule.action === action}
                  onclick={() => edit((it) => setRuleAction(it, index, action))}
                />
              {/each}
            </div>
            {#if rule.action === "BOOST"}
              <UsenetParsedField
                value={rule.score}
                label={t("usenet_ranking_score")}
                format={String}
                parse={(text: string) => parseWhole(text, false)}
                onValue={(value: number) => editRule(index, (it) => ({ ...it, score: value }))}
              />
            {:else}
              <UsenetParsedField
                value={rule.minimumRemaining}
                label={t("usenet_ranking_minimum")}
                format={String}
                parse={(text: string) => parseWhole(text, true)}
                onValue={(value: number) => editRule(index, (it) => ({ ...it, minimumRemaining: value }))}
              />
              <p class="hint">{t("usenet_ranking_minimum_hint")}</p>
            {/if}
            <div class="chips">
              <UsenetChip
                label={t("usenet_ranking_all")}
                selected={!rule.matchAny}
                onclick={() => editRule(index, (it) => ({ ...it, matchAny: false }))}
              />
              <UsenetChip
                label={t("usenet_ranking_any")}
                selected={rule.matchAny}
                onclick={() => editRule(index, (it) => ({ ...it, matchAny: true }))}
              />
            </div>
            {#each rule.conditions as condition, position (position)}
              <div class="condition">
                <div class="condition-head">
                  <button
                    type="button"
                    class="condition-field"
                    onclick={() => (choice = { kind: "conditionField", rule: index, condition: position })}
                  >
                    {t("usenet_ranking_condition", String(position + 1))} · {fieldLabel(condition.field)}
                  </button>
                  <button
                    type="button"
                    class="icon"
                    aria-label={t("usenet_ranking_remove")}
                    onclick={() => editRule(index, (it) => ({ ...it, conditions: without(it.conditions, position) }))}
                  >
                    <Icon name="roundedClose" />
                  </button>
                </div>
                <div class="chips">
                  {#each operatorsFor(condition.field) as operator (operator)}
                    <UsenetChip
                      label={t(OPERATOR_LABELS[operator])}
                      selected={condition.operator === operator}
                      onclick={() => updateCondition(index, position, (it) => ({ ...it, operator }))}
                    />
                  {/each}
                </div>
                <SettingsOutlinedTextField
                  bind:value={() => condition.value, (value) => updateCondition(index, position, (it) => ({ ...it, value }))}
                  label={t("usenet_ranking_value")}
                />
              </div>
            {/each}
            {#if rule.conditions.length < MAX_CONDITIONS}
              <div class="start">
                {@render addButton(t("usenet_ranking_add_condition"), () => editRule(index, addCondition))}
              </div>
            {/if}
            {@render itemActions(
              index,
              profile.rules.length,
              (offset) => {
                edit((it) => ({ ...it, rules: moved(it.rules, index, offset) }));
                expandedRule = Math.min(Math.max(index + offset, 0), profile.rules.length - 1);
              },
              () => {
                edit((it) => ({ ...it, rules: without(it.rules, index) }));
                expandedRule = null;
              },
            )}
          </div>
        {/if}
      {/each}
      {#if profile.rules.length < MAX_RULES}
        <div class="divider"></div>
        <div class="add-row">
          {@render addButton(t("usenet_ranking_add_rule"), () => {
            edit((it) => addRule(it, t("usenet_ranking_rule_name")));
            expandedRule = (draft?.rules.length ?? 1) - 1;
          })}
        </div>
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_ranking_preview")}</h3>
    <div class="group">
      <div class="editor">
        <p class="hint">{t("usenet_ranking_preview_hint")}</p>
        <p class="label">{t("usenet_ranking_field_media")}</p>
        <div class="chips">
          <UsenetChip
            label={t("usenet_ranking_movies")}
            selected={mediaType === "movie"}
            onclick={() => {
              mediaType = "movie";
              preview = null;
            }}
          />
          <UsenetChip
            label={t("usenet_ranking_episodes")}
            selected={mediaType === "series"}
            onclick={() => {
              mediaType = "series";
              preview = null;
            }}
          />
        </div>
        <label class="samples">
          <span class="samples-label">{t("usenet_ranking_samples")}</span>
          <textarea
            rows="6"
            spellcheck="false"
            autocomplete="off"
            bind:value={() => samples,
            (value) => {
              samples = value;
              preview = null;
              previewError = null;
            }}
          ></textarea>
        </label>
        <NuvioPrimaryButton text={t("usenet_ranking_preview")} onclick={() => void runPreview()} />
        {#if previewError !== null}
          <p class="error">{previewError}</p>
        {/if}
        {#if preview}
          <div class="preview">
            <p class="hint">{t("usenet_ranking_preview_count", String(preview.results.length))}</p>
            {#each preview.results as row, index (index)}
              <div class="preview-row">
                <span class="preview-title">{index + 1}. {row.title}</span>
                <span class="preview-meta">
                  {[
                    row.tier ?? t("usenet_ranking_unmatched"),
                    t("usenet_ranking_score_value", String(row.score)),
                    row.overflow ? t("usenet_ranking_more") : null,
                  ]
                    .filter((part) => part !== null)
                    .join(" · ")}
                </span>
                {#if row.matches.length > 0}
                  <span class="preview-meta">{row.matches.join(" · ")}</span>
                {/if}
              </div>
            {/each}
            {#if preview.excluded.length > 0}
              <p class="hint">{t("usenet_ranking_excluded", String(preview.excluded.length))}</p>
              {#each preview.excluded as title, index (index)}
                <span class="preview-meta">{title}</span>
              {/each}
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_ranking_import_export")}</h3>
    <div class="group">
      <div class="editor">
        <p class="hint">{t("usenet_ranking_import_hint")}</p>
        <div class="buttons">
          <button type="button" class="text" onclick={() => void copyProfile()}>{t("usenet_ranking_export")}</button>
          <button type="button" class="text" onclick={() => void pasteProfile()}>{t("usenet_ranking_import")}</button>
        </div>
      </div>
    </div>
  </section>

  {#if choice?.kind === "priorityKey"}
    {@const index = choice.index}
    {@const sort = profile.sort[index]}
    {#if sort}
      <LanguageSelectionDialog
        title={t("usenet_ranking_priorities")}
        options={RANKING_KEYS.filter((key) => key === sort.key || !profile.sort.some((it) => it.key === key)).map((key) => ({
          value: key,
          label: keyLabel(key),
        }))}
        selectedValue={sort.key}
        onSelect={(value) => {
          edit((it) => ({ ...it, sort: replaced(it.sort, index, { ...sort, key: value as StreamRankingKey }) }));
          choice = null;
        }}
        onDismiss={() => (choice = null)}
      />
    {/if}
  {:else if choice?.kind === "addPriority"}
    {@const unused = unusedKeys(profile)}
    {#if unused.length > 0}
      <LanguageSelectionDialog
        title={t("usenet_ranking_add_priority")}
        options={unused.map((key) => ({ value: key, label: keyLabel(key) }))}
        selectedValue={unused[0]}
        onSelect={(value) => {
          edit((it) => addPriority(it, value as StreamRankingKey));
          choice = null;
        }}
        onDismiss={() => (choice = null)}
      />
    {/if}
  {:else if choice?.kind === "bucket"}
    <LanguageSelectionDialog
      title={t("usenet_ranking_bucket")}
      options={Array.from({ length: 21 }, (_, value) => ({
        value: String(value),
        label: String(value),
        ...(value === profile.topPerBucket ? { description: t("usenet_ranking_bucket_hint") } : {}),
      }))}
      selectedValue={String(profile.topPerBucket)}
      onSelect={(value) => {
        edit((it) => ({ ...it, topPerBucket: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice?.kind === "conditionField"}
    {@const ruleIndex = choice.rule}
    {@const position = choice.condition}
    {@const condition = profile.rules[ruleIndex]?.conditions[position]}
    {#if condition}
      <LanguageSelectionDialog
        title={t("usenet_ranking_condition_field")}
        options={RANKING_FIELDS.map((field) => ({ value: field, label: fieldLabel(field) }))}
        selectedValue={condition.field}
        onSelect={(value) => {
          updateCondition(ruleIndex, position, (it) => withField(it, value as StreamRankingField));
          choice = null;
        }}
        onDismiss={() => (choice = null)}
      />
    {/if}
  {/if}
{/if}

<style>
  /* `EditorColumn`: 20 × 12 dp padding (tablet), `spacedBy(10)`. */
  .editor {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 20px;
  }

  /* `Hint`: bodySmall textMuted. */
  .hint,
  .preview-meta {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* `Label`: labelLarge textSecondary. */
  .label {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .error,
  .draft {
    margin: 0;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .error {
    color: var(--nuvio-danger);
  }

  .draft {
    color: var(--nuvio-accent);
  }

  /* `ChipFlow`: 8 dp across, 4 dp down. */
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
  }

  /* A priority row: 20 dp in, 4 dp out, 6 dp vertical padding. */
  .priority {
    display: flex;
    align-items: center;
    padding: 6px 4px 6px 20px;
  }

  .priority-label {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .priority-title {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .priority-order {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `IconButton`: 48 dp. */
  .icon {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 24px;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .icon:disabled {
    opacity: 0.38;
    cursor: default;
  }

  /* `TextButton`: 40 dp, 12 dp side padding, labelLarge in the primary colour. */
  .text {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .text:disabled {
    opacity: 0.38;
    cursor: default;
  }

  .text.danger {
    color: var(--nuvio-danger);
  }

  .start {
    align-self: flex-start;
  }

  /* `AddButton`: 12 dp in, 4 dp vertical padding. */
  .add-row {
    padding: 4px 12px;
  }

  .item-actions,
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .item-actions {
    gap: 0;
  }

  .spacer {
    flex: 1;
  }

  .condition {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 4px;
  }

  .condition-head {
    display: flex;
    align-items: center;
  }

  .condition-field {
    flex: 1;
    padding: 8px 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 500;
    text-align: start;
    cursor: pointer;
  }

  /* The samples field: an `OutlinedTextField` of six lines in a monospace bodySmall. */
  .samples {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .samples-label {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  textarea {
    box-sizing: border-box;
    width: 100%;
    padding: 12px 16px;
    border: 1px solid rgb(73 69 79 / 42%);
    border-radius: 16px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    resize: vertical;
    outline: none;
  }

  textarea:focus {
    border-color: color-mix(in srgb, var(--nuvio-accent) 75%, transparent);
  }

  .preview {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .preview-row {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .preview-title {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    overflow-wrap: anywhere;
  }

  :root:not([data-nav-active="true"]) .text:not(:disabled):hover,
  :root:not([data-nav-active="true"]) .icon:not(:disabled):hover {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }
</style>
