<script lang="ts" module>
  import type { TrackQualityDto } from '../types';

  /** Lossy files below this bitrate are worth pointing out; everything else is fine. */
  const LOW_KBPS = 128;

  export function isLowQuality(q: TrackQualityDto | null | undefined): boolean {
    return !!q && !q.lossless && q.bitrate_kbps != null && q.bitrate_kbps < LOW_KBPS;
  }

  /** Full detail for a tooltip, e.g. "FLAC, 1002 kbps, lossless". */
  export function qualityDetail(q: TrackQualityDto | null | undefined): string {
    if (!q) return '';
    return [q.format, q.bitrate_kbps != null ? `${q.bitrate_kbps} kbps` : null, q.lossless ? 'lossless' : 'lossy']
      .filter(Boolean)
      .join(', ');
  }
</script>

<script lang="ts">
  let { quality }: { quality?: TrackQualityDto | null } = $props();
</script>

{#if isLowQuality(quality)}
  <span class="low-quality" title={qualityDetail(quality)} aria-label={`Low quality, ${quality?.bitrate_kbps} kbps`}>{quality?.bitrate_kbps} kbps</span>
{/if}

<style>
  .low-quality {
    color: var(--warning);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
