<script lang="ts" generics="T">
  import SettingsRow from "../settings/SettingsRow.svelte";
  import type { IconName } from "../icons";

  // `SignInPicker` (`ServerSignInParts.kt`): a `SettingsGroup` (phone layout) of navigation rows.
  let {
    items,
    icon,
    title,
    description,
    enabled,
    key,
    onPick,
  }: {
    items: T[];
    icon: IconName;
    title: (item: T) => string;
    description: (item: T) => string;
    enabled: (item: T) => boolean;
    key: (item: T) => string;
    onPick: (item: T) => void;
  } = $props();
</script>

<div class="picker">
  {#each items as item, index (key(item))}
    {#if index > 0}<div class="divider"></div>{/if}
    <SettingsRow
      title={title(item)}
      description={description(item)}
      {icon}
      enabled={enabled(item)}
      onclick={() => onPick(item)}
    />
  {/each}
</div>

<style>
  .picker {
    border-radius: 16px;
    background: var(--nuvio-surface-card);
    overflow: hidden;
  }

  .divider {
    height: 1px;
    margin: 0 16px;
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }
</style>
