<script lang="ts">
  import { colorAlpha, cssColor, subtitleFontFamily, type SubtitleStyleState } from "../subtitleStyle";

  // `StyledSubtitleText` (`StyledSubtitle.kt:98-185`), centred: the text at `fontSizeSp × scale`,
  // a rounded background box (`backgroundRadius × scale`) with 8 × 4 dp padding (scaled), the
  // outline stroked under the fill at `outlineWidth × scale` in the outline color times the text
  // alpha, and the drop shadow offset and blurred by `shadowSize × scale` in black at
  // `shadowOpacity × text alpha`.
  let { text, style, scale = 1 }: { text: string; style: SubtitleStyleState; scale?: number } = $props();

  let family = $state("sans-serif");

  $effect(() => {
    const id = style.appearance.fontId;
    let current = true;
    void subtitleFontFamily(id).then((resolved) => {
      if (current) family = resolved;
    });
    return () => {
      current = false;
    };
  });

  const textAlpha = $derived(colorAlpha(style.textColor));
  const outline = $derived(style.outlineEnabled ? style.outlineWidth * scale : 0);
  const shadowSize = $derived(style.appearance.shadowSize * scale);
  const shadow = $derived(
    style.appearance.shadowEnabled
      ? `${shadowSize}px ${shadowSize}px ${shadowSize * 2}px rgb(0 0 0 / ${(style.appearance.shadowOpacity / 100) * textAlpha})`
      : "none",
  );
</script>

<div class="subtitle-line">
  <span
    class="subtitle-box"
    style:background-color={cssColor(style.backgroundColor)}
    style:border-radius="{style.appearance.backgroundRadius * scale}px"
    style:padding="{4 * scale}px {8 * scale}px"
  >
    <span
      class="subtitle-text"
      style:font-family={family}
      style:font-size="calc({style.fontSizeSp * scale}px * var(--nuvio-font-scale))"
      style:font-weight={style.bold ? 700 : 400}
      style:color={cssColor(style.textColor)}
      style:-webkit-text-stroke="{outline}px {cssColor(style.outlineColor, textAlpha)}"
      style:text-shadow={shadow}>{text}</span
    >
  </span>
</div>

<style>
  .subtitle-line {
    display: flex;
    justify-content: center;
    width: 100%;
  }

  .subtitle-box {
    display: inline-block;
    max-width: 100%;
    text-align: center;
  }

  .subtitle-text {
    paint-order: stroke fill;
    overflow-wrap: anywhere;
  }
</style>
