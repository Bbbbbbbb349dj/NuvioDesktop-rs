<script lang="ts">
  let { title, restoreLabel, onRestore }: { title: string; restoreLabel: string; onRestore: () => void } = $props();
</script>

<div class="pip-placeholder" role="status">
  <p class="pip-placeholder-title">{title}</p>
  <button type="button" class="pip-restore-button" onclick={onRestore}>
    {restoreLabel}
  </button>
</div>

<style>
  /* `PlayerEngine.desktop.kt:379-407`: main-window placeholder while the surface is in PiP. */
  .pip-placeholder {
    position: fixed;
    inset: 0;
    z-index: 1500;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: #000;
  }

  .pip-placeholder-title {
    margin: 0;
    color: #fff;
    font-family: inherit;
    /* `titleMedium` (`Theme.kt:98-103`): bodyLg 16 sp over the bodyMd 20 sp line height. */
    font-size: var(--nuvio-type-body-lg);
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
  }

  .pip-restore-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    /* Material 3 `Button`: min height 40 dp, `ContentPadding` 24 × 8 dp, `labelLarge` 14/18 sp. */
    min-height: 40px;
    margin-top: 12px;
    padding: 8px 24px;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-accent, #f5f5f5);
    color: var(--nuvio-on-accent, #0d0d0d);
    font-family: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .pip-restore-button:hover {
    background: var(--nuvio-accent-strong, #fff);
  }
</style>
