<script lang="ts">
  import {
    buildControllerHints,
    controllerState,
    type ControllerGlyph,
  } from "./controller.svelte";

  const hints = $derived(buildControllerHints(controllerState.screenContext));
  const visible = $derived(
    controllerState.isControllerActive &&
      controllerState.screenContext.screenType !== "Player" &&
      hints.length > 0,
  );

  function faceLetter(glyph: ControllerGlyph): string | null {
    return glyph === "A" || glyph === "B" || glyph === "X" || glyph === "Y" ? glyph : null;
  }
</script>

{#if visible}
  <div class="controller-hints" role="status" aria-live="off">
    {#each hints as item, index (item.glyph + ":" + item.actionLabel)}
      <div class="chip">
        {#if faceLetter(item.glyph)}
          <span class="badge face face-{item.glyph.toLowerCase()}">{item.glyph}</span>
        {:else if item.glyph === "LB_RB"}
          <span class="badge-pair">
            <span class="badge bumper">LB</span>
            <span class="badge bumper">RB</span>
          </span>
        {:else if item.glyph === "LT_RT"}
          <span class="badge-pair">
            <span class="badge trigger">LT</span>
            <span class="badge trigger">RT</span>
          </span>
        {:else if item.glyph === "LB"}
          <span class="badge bumper">LB</span>
        {:else if item.glyph === "RB"}
          <span class="badge bumper">RB</span>
        {:else if item.glyph === "LT"}
          <span class="badge trigger">LT</span>
        {:else if item.glyph === "RT"}
          <span class="badge trigger">RT</span>
        {:else if item.glyph === "DPad"}
          <span class="badge round dpad" aria-label="D-Pad"
            ><svg viewBox="0 0 20 20" width="20" height="20">
              <path d="M8 2h4v6h6v4h-6v6H8v-6H2V8h6z" fill="none" stroke="white" stroke-width="1.5" stroke-linejoin="round" />
            </svg></span
          >
        {:else if item.glyph === "LS" || item.glyph === "RS"}
          <span class="badge round stick">{item.glyph}</span>
        {:else if item.glyph === "View"}
          <span class="badge round view" aria-label="View"
            ><svg viewBox="0 0 11 11" width="11" height="11">
              <path d="M4.5 0.7h6.8v6.2h-4.2v3.4H0.7V4.5h3.8z" fill="none" stroke="white" stroke-width="1.4" stroke-linecap="round" />
            </svg></span
          >
        {:else if item.glyph === "Menu"}
          <span class="badge round menu" aria-label="Menu"
            ><svg viewBox="0 0 11 11" width="11" height="11">
              <path d="M0.7 2.4h9.6M0.7 5.5h9.6M0.7 8.6h9.6" fill="none" stroke="white" stroke-width="1.6" stroke-linecap="round" />
            </svg></span
          >
        {/if}
        <span class="label">{item.actionLabel}</span>
      </div>
      {#if index < hints.length - 1}
        <span class="divider" aria-hidden="true"></span>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .controller-hints {
    position: fixed;
    right: 24px;
    bottom: 20px;
    z-index: 100;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 14px;
    border-radius: 8px;
    background: rgba(16, 16, 18, 0.68);
    color: rgba(255, 255, 255, 0.92);
    pointer-events: none;
    animation: hints-in 200ms cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes hints-in {
    from {
      opacity: 0;
      transform: translateY(50%);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .label {
    font-size: calc(12.5px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.1px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  .divider {
    width: 1px;
    height: 14px;
    background: rgba(255, 255, 255, 0.12);
  }

  .badge-pair {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: white;
    box-sizing: border-box;
    flex: none;
  }

  .badge.face {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 1.75px solid currentColor;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(11px * var(--nuvio-font-scale));
    font-weight: 800;
  }

  .badge.face-a {
    color: #38d430;
  }

  .badge.face-b {
    color: #ff3b30;
  }

  .badge.face-x {
    color: #2899ff;
  }

  .badge.face-y {
    color: #ffc800;
  }

  .badge.bumper {
    height: 20px;
    padding: 0 6px;
    border: 1.65px solid white;
    border-radius: 7px 7px 4px 4px;
    font-size: calc(10px * var(--nuvio-font-scale));
    font-weight: 800;
    line-height: calc(10px * var(--nuvio-font-scale));
  }

  .badge.trigger {
    height: 20px;
    padding: 0 6px;
    border: 1.65px solid white;
    border-radius: 4px 4px 8px 8px;
    font-size: calc(10px * var(--nuvio-font-scale));
    font-weight: 800;
    line-height: calc(10px * var(--nuvio-font-scale));
  }

  .badge.round {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 1.75px solid white;
  }

  .badge.stick {
    font-size: calc(9.5px * var(--nuvio-font-scale));
    font-weight: 800;
    line-height: calc(9.5px * var(--nuvio-font-scale));
  }

  .badge.dpad {
    border: none;
  }
</style>
