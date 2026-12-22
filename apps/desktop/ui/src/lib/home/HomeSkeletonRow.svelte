<script lang="ts">
  import type { PosterCardStyle } from "../theme";

  // `HomeSkeletonRow` → a 128 × 16 title block in a 32 dp header, then `SkeletonPosterRow`.
  let { posterStyle, padX }: { posterStyle: PosterCardStyle | null; padX: number } = $props();

  let width = $state(0);

  const landscape = $derived(posterStyle?.catalogLandscapeModeEnabled ?? false);
  const styleWidth = $derived(posterStyle?.widthDp ?? 126);
  const styleHeight = $derived(posterStyle?.heightDp ?? Math.floor((styleWidth * 3) / 2));
  // `desktopCatalogShelfPosterBaseWidthDp`.
  const baseWidth = $derived(Math.round(styleWidth * 1.4));
  // `landscapePosterWidth` (× 180 / 110) and `landscapePosterHeightForWidth` (÷ 1.77).
  const skeletonWidth = $derived(landscape ? (baseWidth * 180) / 110 : baseWidth);
  const skeletonHeight = $derived(
    landscape ? skeletonWidth / 1.77 : Math.trunc((styleHeight * baseWidth) / styleWidth),
  );
  const showLabels = $derived(!(posterStyle?.hideLabelsEnabled ?? false));
  // `SkeletonPosterRow`: enough posters to overflow the row, 10 dp apart.
  const count = $derived(Math.max(0, Math.trunc((width - padX) / (skeletonWidth + 10))) + 2);
</script>

<div class="skeleton-row" bind:clientWidth={width}>
  <div class="head" style:padding="0 {padX}px">
    <span class="skeleton title-block"></span>
  </div>
  <div class="posters" style:padding="0 {padX}px">
    {#each Array(count) as _, index (index)}
      <div class="poster" style:width="{skeletonWidth}px">
        <span
          class="skeleton art"
          style:aspect-ratio="{skeletonWidth} / {skeletonHeight}"
          style:border-radius="{posterStyle?.cornerRadiusDp ?? 12}px"
        ></span>
        {#if showLabels}
          <span class="skeleton label"></span>
          {#if !landscape}
            <span class="skeleton detail"></span>
          {/if}
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .skeleton-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .head {
    display: flex;
    align-items: center;
    height: 32px;
  }

  .title-block {
    width: 128px;
    height: 16px;
    border-radius: 6px;
  }

  .posters {
    display: flex;
    gap: 10px;
    overflow: hidden;
  }

  /* `SkeletonPoster(labelSpacing = 6.dp)`: label 82 % × 16, detail 46 % × 12. */
  .poster {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .art {
    display: block;
    width: 100%;
  }

  .label,
  .detail {
    display: block;
    border-radius: 6px;
  }

  .label {
    width: 82%;
    height: 16px;
  }

  .detail {
    width: 46%;
    height: 12px;
  }
</style>
