<script lang="ts">
  // What is printed on a card: the question, and only what helps to answer it.
  import { getContext } from 'svelte';
  import PixelCover from '../PixelCover.svelte';
  import SourceTag from '../SourceTag.svelte';
  import { platformLabel } from '../library/platform';
  import { GLOBAL_PLAYER, type GlobalPlayer, type PlayerTrack } from '../player';
  import type { CopyDto, MatchCandidateDto, PendingValidationDto } from '../types';
  import AutoLimit from './AutoLimit.svelte';
  import { clock, deck, isBetter, names, type Card } from './deck.svelte';
  import { offered, original, playable, toPlayer } from './listen';

  let { card, question }: { card: Card; question: string } = $props();

  const player = getContext<GlobalPlayer>(GLOBAL_PLAYER);
  const usable = (src: string | null) => (src && /^(https?:\/\/|\/)/.test(src) ? src : null);
  const year = (d: string | null) => d?.match(/^\d{4}/)?.[0] ?? null;
  const facts = (t: { artists: { name: string }[]; album: { title: string } | null; date: string | null; duration: number | null }) =>
    [names(t.artists) || 'Unknown artist', t.album?.title, year(t.date), clock(t.duration)].filter(Boolean).join(' · ');
  const page = (t: PendingValidationDto) => t.references.find((r) => r.ref_type === 'Source' && r.external_url) ?? null;
  const artistPage = (t: PendingValidationDto) =>
    t.references.find((r) => r.external_url?.startsWith('https://soundcloud.com/'))?.external_url?.replace(/^(https:\/\/soundcloud\.com\/[^/]+).*/, '$1') ?? null;
  const matchPage = (c: MatchCandidateDto) => c.references.find((r) => r.external_url)?.external_url ?? null;
  const reading = $derived(card.kind === 'pair' ? card : null);
  const copies = $derived(card.kind === 'copies' ? card : null);

  /** The bitrate of a converted file only tells how big it is. */
  const format = ({ quality: q, converted }: CopyDto) =>
    q && converted ? `${q.format}, converted` : q && `${q.format === 'VORBIS' ? 'OGG' : q.format}${q.lossless ? ', lossless' : q.bitrate_kbps ? ` ${q.bitrate_kbps} kbps` : ''}`;
  /** How the copies compare, and why. The first one is the better one, if there is any. */
  function judge(own: CopyDto, [best, other]: [CopyDto, CopyDto], official: number | null): { verdict: string; why: string; better: boolean } {
    if (!other.worse) {
      const verdict = best.track.file_path === other.track.file_path ? 'Same file' : 'Same quality';
      return { verdict, why: '', better: false };
    }
    const off = official && other.track.duration ? other.track.duration - official : 0;
    const wrong = Math.abs(off) > 8;
    if (own === best) return { verdict: wrong ? 'Right version' : 'Better quality', why: '', better: true };
    if (wrong) return { verdict: 'Other version', why: `${clock(Math.abs(off))} ${off > 0 ? 'longer' : 'shorter'} than the original`, better: false };
    const why = other.converted ? 'Made from a compressed file' : (best.highest_hz ?? 0) - (other.highest_hz ?? 0) >= 1500 ? 'Sounds duller' : 'Less detail';
    return { verdict: 'Lower quality', why, better: false };
  }
</script>

{#snippet art(track: PendingValidationDto, src: string | null, from = track.references)}
  <div class="art">
    <PixelCover size="large" src={usable(deck.about.get(`track:${track.id}`)?.art ?? src)} seed="track:{track.id}" loading="eager" />
    <span class="source"><SourceTag references={from} /></span>
    {#if player && playable(track)}
      {@const on = player.isPlaying(track.id, 'library')}
      <button type="button" class="play" title={on ? 'Pause (Space)' : 'Play (Space)'} aria-label={on ? `Pause ${track.title}` : `Play ${track.title}`} onclick={() => player.play(toPlayer(track))}>
        <i class="pxi {player.isResolving(track.id, 'library') ? 'pxi-loader pxi-spin' : on ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true"></i>
      </button>
    {/if}
  </div>
{/snippet}

{#snippet line(label: string, title: string, sub: string, href: string | null)}
  <dt>{label}</dt>
  <dd>
    {#if href}<a href={href} target="_blank" rel="noopener noreferrer">{title}</a>{:else}<span class="t">{title}</span>{/if}
    <span class="sub">{sub}</span>
  </dd>
{/snippet}

{#snippet hear(track: PlayerTrack | null, which: string, keys = '')}
  {#if player && track}
    {@const on = player.isPlaying(track.id, 'sample')}
    <dd class="hear">
      <button type="button" title={`${on ? 'Pause' : 'Play'}${keys}`} aria-label={`${on ? 'Pause' : 'Play'} ${which}`} onclick={() => player.play(track)}>
        <i class="pxi {player.isResolving(track.id, 'sample') ? 'pxi-loader pxi-spin' : on ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true"></i>
      </button>
    </dd>
  {/if}
{/snippet}

{#if card.kind === 'match'}
  {@render art(card.track, card.candidate.cover ?? card.track.cover)}
  <div class="text">
    <h2>{question}</h2>
    <dl>
      {@render line('Yours', card.track.title, facts(card.track), page(card.track)?.external_url ?? null)}
      {@render line(card.candidate.provider === 'acoustid' ? 'MusicBrainz' : platformLabel(card.candidate.provider), card.candidate.title, facts(card.candidate), matchPage(card.candidate))}
    </dl>
    <p class="note">{Math.round(card.candidate.score * 100)}% sure{card.candidate.provider === 'acoustid' ? ' by sound' : ''}</p>
  </div>
{:else if card.kind === 'keep'}
  {@const source = page(card.track)}
  {@render art(card.track, card.track.cover)}
  <div class="text">
    <h2>{question}</h2>
    {#if card.track.on_spotify}
      <dl class="both">
        {@render line('Yours', card.track.title, facts(card.track), source?.external_url ?? null)}
        {@render line('Spotify', card.track.on_spotify.title, facts(card.track.on_spotify), matchPage(card.track.on_spotify))}
        {@render hear(offered(card), 'a clip from Spotify')}
      </dl>
    {:else}
    <p class="name">{card.track.title}</p>
    <p class="sub">{facts(card.track)}</p>
    {/if}
    <p class="note">
      {#if card.track.on_spotify}Sounds the same, in better quality. It replaces yours in one of the next nights.
      {:else if card.track.validation_reason === 'audio_duration_mismatch'}The audio is a different length than expected. Listen first.
      {:else if source}Not in the music databases, so check the title and artist. <a href={source.external_url} target="_blank" rel="noopener noreferrer">Open on {platformLabel(source.platform)}</a>
      {:else}Not in the music databases, so check the title and artist.{/if}
    </p>
  </div>
{:else if card.kind === 'blocked'}
  {@const version = deck.versionOf(card)}
  {@const found = deck.versions.get(card.track.id)}
  {@const source = page(card.track)}
  {@const clip = original(card.track)}
  {@render art(card.track, version?.cover ?? card.track.cover, version?.references)}
  <div class="text">
    <h2>{question}</h2>
    <dl class="both">
      {@render line(platformLabel(source?.platform ?? 'soundcloud'), card.track.title, facts(card.track), source?.external_url ?? null)}
      {@render hear(clip, 'the original')}
      {#if version}
        {@render line(platformLabel(version.provider.replace('_', '')), version.title, facts(version), matchPage(version))}
        {@render hear(offered(card), 'this version', ' (Space)')}
      {/if}
    </dl>
    <p class="note">
      {#if version === undefined}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Looking on Spotify and YouTube
      {:else if found === 'failed'}Couldn't search. <button type="button" class="again" onclick={() => deck.retryVersions(card.track.id)}>Try again</button>
      {:else if version}SoundCloud blocks this download.
        {#if clip}{version.provider === 'spotify' ? 'Both play as a clip of 30 seconds.' : 'The original plays as a clip of 30 seconds.'}
        {:else if source && deck.originals.get(card.track.id) === false}<a href={source.external_url} target="_blank" rel="noopener noreferrer">Listen to the original on SoundCloud</a>{/if}
      {:else}SoundCloud blocks this download, and it isn't on Spotify or YouTube.{/if}
    </p>
  </div>
{:else if reading}
  <div class="sides" role="radiogroup" aria-label="Which name to keep">
    {#each reading.sides as side (side.id)}
      {@const about = deck.about.get(`${reading.type}:${side.id}`)}
      <button type="button" role="radio" aria-checked={reading.keep === side.id} class="side" class:keep={reading.keep === side.id} onclick={() => deck.keepSide(side.id)}>
        <span class="side-art" class:round={reading.type === 'artist'}><PixelCover size="large" src={usable(about?.art ?? null)} seed="{reading.type}:{side.id}" loading="eager" /></span>
        <span class="t">{side.name}</span>
        <span class="sub">{side.detail}</span>
        {#if about?.songs.length}<span class="songs">{about.songs.join(', ')}</span>{/if}
        <span class="stays">{reading.keep === side.id ? 'Stays' : 'Tap to keep this one'}</span>
      </button>
    {/each}
  </div>
  <div class="text"><h2>{question}</h2></div>
{:else if copies}
  <div class="sides" role="radiogroup" aria-label="Which copy to keep">
    {#each copies.sides as side (side.track.id)}
      {@const { track } = side}
      {@const { verdict, why, better } = judge(side, copies.sides, copies.official)}
      {@const kept = copies.keep === track.id}
      {@const on = player?.isPlaying(track.id, 'library') ?? false}
      <div class="copy">
        <button type="button" role="radio" aria-checked={kept} class="side" class:keep={kept} onclick={() => deck.keepSide(track.id)}>
          <span class="side-art"><PixelCover size="large" src={usable(deck.about.get(`track:${track.id}`)?.art ?? track.cover)} seed="track:{track.id}" loading="eager" /><span class="source"><SourceTag references={track.references} /></span></span>
          <span class="t">{track.title}</span>
          <span class="sub">{names(track.artists)}</span>
          <span class="verdict" class:better>{verdict}</span>
          <span class="sub facts">{[clock(track.duration), format(side)].filter(Boolean).join(' · ')}</span>
          {#if why}<span class="sub why">{why}</span>{/if}
          <span class="stays">{kept ? 'Stays' : 'Tap to keep this one'}</span>
        </button>
        {#if player && playable(track)}
          <button type="button" class="play" aria-label={on ? `Pause this copy of ${track.title}` : `Play this copy of ${track.title}`} onclick={() => player.play(toPlayer(track))}>
            <i class="pxi {player.isResolving(track.id, 'library') ? 'pxi-loader pxi-spin' : on ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true"></i>
          </button>
        {/if}
      </div>
    {/each}
  </div>
  <div class="text"><h2>{question}</h2></div>
{:else if card.kind === 'better'}
  {@const { yours, version, same_recording: same } = card.offer}
  {@const longer = (version.track.duration ?? 0) - (yours.track.duration ?? 0)}
  {@const profile = artistPage(yours.track)}
  {@const better = isBetter(card.offer)}
  <div class="sides">
    {#each [yours, version] as side (side)}
      {@const { track } = side}
      {@const own = side === yours}
      {@const source = own ? 'library' : 'version'}
      {@const on = player?.isPlaying(track.id, source) ?? false}
      <div class="copy">
        <div class="side">
          <span class="side-art"><PixelCover size="large" src={usable(track.cover)} seed="track:{track.id}" loading="eager" /><span class="source"><SourceTag references={track.references} /></span></span>
          <span class="t">{own ? track.title : "Artist's own file"}</span>
          <span class="sub">{own ? names(track.artists) : 'Free download'}</span>
          <span class="verdict" class:better={!own && better}>{own ? (better ? 'Lower quality' : 'Yours') : better ? 'Better quality' : same ? 'Higher bitrate' : 'Other version'}</span>
          <span class="sub facts">{[clock(track.duration), format(side)].filter(Boolean).join(' · ')}</span>
          {#if own && (version.highest_hz ?? 0) - (yours.highest_hz ?? 0) >= 1500}<span class="sub why">Sounds duller</span>
          {:else if !own && same && !better}<span class="sub why">Sounds slightly duller</span>
          {:else if !own && !same && longer !== 0}<span class="sub why">{clock(Math.abs(longer))} {longer > 0 ? 'longer' : 'shorter'}</span>{/if}
        </div>
        {#if player && playable(track)}
          <button type="button" class="play" title={own ? undefined : on ? 'Pause (Space)' : 'Play (Space)'} aria-label="{on ? 'Pause' : 'Play'} {own ? 'your file' : "the artist's file"} of {track.title}" onclick={() => player.play(toPlayer(track, source))}>
            <i class="pxi {player.isResolving(track.id, source) ? 'pxi-loader pxi-spin' : on ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true"></i>
          </button>
        {/if}
      </div>
    {/each}
  </div>
  <div class="text">
    <h2>{question}</h2>
    {#if profile}<p class="note"><a href={profile} target="_blank" rel="noopener noreferrer">Follow the artist on SoundCloud</a></p>{/if}
  </div>
{:else if card.kind === 'rename'}
  <div class="text alone">
    <h2>{question}</h2>
    <dl>
      {@render line('Yours', card.audit.local_name, card.audit.entity_type === 'artist' ? 'Artist' : card.audit.entity_type === 'album' ? 'Album' : 'Track', null)}
      {@render line('Online', card.audit.remote_name ?? '', card.audit.platform ? platformLabel(card.audit.platform) : '', card.audit.external_url)}
    </dl>
  </div>
{:else if card.kind === 'sure'}
  <div class="text alone">
    <h2>{question}</h2>
    <p class="sub">Each is at least 90% sure by sound, with the same name and length.</p>
  </div>
  <ul class="list">
    {#each card.items as { track, candidate } (track.id)}
      <li><span class="t">{candidate.title}</span><span class="sub">{names(candidate.artists)}</span></li>
    {/each}
  </ul>
{:else if card.kind === 'auto'}
  <div class="text alone">
    <h2>{question}</h2>
    <p class="sub">Several matches in a row were right. Matches this certain can be added without asking, now and when new tracks come in. You can change it in Tools.</p>
  </div>
  <div class="offer"><AutoLimit value={card.from} onchange={(from) => deck.setLimit(from)} /></div>
{/if}

<style>
  /* Text takes what it needs, artwork the rest. */
  .art { position: relative; flex: 1; min-height: 0; overflow: hidden; background: var(--surface); }
  .art :global(.cover-art), .side-art :global(.cover-art) { width: 100%; height: 100%; object-fit: cover; border-radius: 0; pointer-events: none; }
  .play {
    position: absolute;
    right: 12px;
    bottom: 12px;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--text-bright);
    color: var(--bg);
    font-size: 20px;
    cursor: pointer;
  }
  .text { flex: none; padding: 16px 20px 18px; }
  .text.alone { padding-top: 22px; }
  h2 { margin: 0 0 10px; font-size: 20px; font-weight: 600; line-height: 1.2; letter-spacing: -0.02em; color: var(--text-bright); }
  .sides + .text { border-top: 1px solid var(--border-soft); }
  .sides + .text h2 { margin: 0; }
  dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 8px 14px; margin: 0; }
  dl.both { grid-template-columns: max-content minmax(0, 1fr) auto; }
  .both dt { grid-column: 1; }
  .both .hear { display: grid; align-items: center; }
  .hear button { display: grid; place-items: center; width: 44px; height: 44px; padding: 0; border: 0; border-radius: 50%; background: var(--text-bright); color: var(--bg); font-size: 20px; cursor: pointer; }
  dt { font-size: 13px; line-height: 20px; color: var(--muted-2); }
  dd { min-width: 0; margin: 0; }
  .t, dd a, .name { display: block; font-size: 14px; font-weight: 500; line-height: 20px; color: var(--text-bright); overflow-wrap: anywhere; }
  .name { margin: 0; font-size: 16px; line-height: 1.35; }
  dd a { text-decoration: none; }
  dd a:hover { text-decoration: underline; text-underline-offset: 2px; }
  dd .t, dd a { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .sub { display: block; margin: 0; font-size: 13px; line-height: 1.4; color: var(--muted); overflow-wrap: anywhere; }
  .note { margin: 12px 0 0; font-size: 13px; line-height: 1.4; color: var(--muted); }
  .note a, .again { padding: 0; border: 0; background: none; font: inherit; color: var(--accent); cursor: pointer; text-decoration: none; }
  .note a:hover, .again:hover { text-decoration: underline; }

  /* Both sides share their rows, so what belongs together lines up:
     cover, name, artist, verdict, facts, reason, and which one stays. */
  .sides { flex: 1; min-height: 0; display: grid; grid-template: minmax(56px, max-content) repeat(5, auto) minmax(max-content, 1fr) / minmax(0, 1fr) minmax(0, 1fr); }
  .side { position: relative; grid-row: 1 / -1; display: grid; grid-template-rows: subgrid; grid-template-columns: minmax(0, 1fr); justify-items: start; min-width: 0; padding: 20px; overflow: hidden; border: 0; background: none; font-family: inherit; text-align: left; cursor: pointer; }
  .side .t { grid-row: 2; }
  .side .sub { grid-row: 3; }
  .side .verdict, .songs { grid-row: 4; }
  .side .facts { grid-row: 5; }
  .side .why { grid-row: 6; }
  .copy .t, .copy .sub { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  @media (max-height: 740px) { .copy .sub { -webkit-line-clamp: 1; line-clamp: 1; } .copy .why { -webkit-line-clamp: 2; line-clamp: 2; } }
  .stays { grid-row: 7; align-self: end; }
  div.side { cursor: inherit; }
  .sides + .text .note { margin-top: 6px; }
  .copy { position: relative; grid-row: 1 / -1; display: grid; grid-template-rows: subgrid; grid-template-columns: minmax(0, 1fr); min-width: 0; }
  /* On the cover, wherever its size puts the other corners. */
  .copy .play { inset: 28px auto auto 28px; }
  .copy .side-art { position: relative; }
  .source { position: absolute; bottom: 12px; left: 12px; display: flex; }
  .copy .source { bottom: 8px; left: 8px; }
  @media (max-width: 400px) {
    .copy .source { bottom: 6px; left: 6px; }
    .copy .source :global(.tag) { gap: 4px; padding: 0 7px; font-size: 11px; }
  }
  .verdict { margin-top: 10px; font-size: 14px; font-weight: 600; line-height: 20px; color: var(--text); }
  .verdict.better { color: var(--success); }
  /* Drawn over the edge: a border would make this side narrower than the other. */
  .copy + .copy::before, .side + .side::before { content: ''; position: absolute; inset: 0 auto 0 0; width: 1px; background: var(--border-soft); }
  .side-art { box-sizing: border-box; width: 100%; max-height: calc(100% - 12px); margin-bottom: 12px; aspect-ratio: 1; overflow: hidden; border-radius: var(--radius-control); background: var(--surface); }
  .side-art.round { border-radius: 50%; }
  .side .t { font-size: 15px; font-weight: 600; }
  .songs { margin-top: 6px; font-size: 13px; line-height: 1.4; color: var(--muted-2); display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
  .stays { padding-top: 12px; font-size: 13px; color: var(--muted-2); }
  .side.keep .stays { font-weight: 600; color: var(--accent); }

  .offer { padding: 0 20px 20px; }
  .list { flex: 1; min-height: 0; margin: 0; padding: 0 20px 12px; overflow-y: auto; overscroll-behavior: contain; list-style: none; }
  .list li { padding: 8px 0; border-top: 1px solid var(--border-soft); content-visibility: auto; contain-intrinsic-size: auto 56px; }
</style>
