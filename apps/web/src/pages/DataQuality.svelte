<script lang="ts">
  import { getContext, onMount } from 'svelte';
  import CoverGlow from '../lib/CoverGlow.svelte';
  import Dialog from '../lib/Dialog.svelte';
  import PixelCover from '../lib/PixelCover.svelte';
  import TrackCard from '../lib/TrackCard.svelte';
  import { approveValidation, rejectValidation } from '../lib/api';
  import { BACK } from '../lib/connection.svelte';
  import { haptic } from '../lib/haptics';
  import { roll } from '../lib/motion';
  import { GLOBAL_PLAYER, type GlobalPlayer } from '../lib/player';
  import CardFace from '../lib/sort/CardFace.svelte';
  import SwipeCard from '../lib/sort/SwipeCard.svelte';
  import { deck, isBetter, nameOf, ROUND, type Answer, type Card, type Tally } from '../lib/sort/deck.svelte';
  import { heard, sounds } from '../lib/sort/listen';
  import { stackIn, stackOut, wallIn, wallOut } from '../lib/sort/round-motion';

  let { onReviewed }: {
    /** Something in the library changed. */
    onReviewed?: () => void;
  } = $props();

  const player = getContext<GlobalPlayer>(GLOBAL_PLAYER);
  let pull = $state(0);
  let editing = $state(false);
  let outcome: 'added' | 'removed' = 'added';

  const top = $derived(deck.cards[0] as Card | undefined);
  const editable = $derived(top && 'track' in top ? top.track : null);
  const usable = (src: string | null) => (src && /^(https?:\/\/|\/)/.test(src) ? src : null);
  /** The colours of the cover on top, behind the stack. */
  const light = $derived(usable(top ? artOf(top).src : null));
  const n = (count: number) => count.toLocaleString();

  /** The question, and what each side of it does. */
  function ask(card: Card): { question: string; no: string; yes: string } {
    switch (card.kind) {
      case 'match': return { question: 'Same track?', no: 'No, keep mine', yes: 'Yes, use match' };
      case 'keep': return { question: 'Keep this track?', no: 'Remove', yes: card.track.on_spotify ? 'Keep and upgrade' : 'Keep' };
      case 'blocked': {
        const found = deck.versions.get(card.track.id);
        const more = Array.isArray(found) && card.at + 1 < found.length;
        return deck.versionOf(card) === null
          ? { question: 'Keep this track?', no: 'Remove', yes: 'Keep for later' }
          : { question: 'Same track?', no: more ? 'No, show another' : 'Remove', yes: 'Yes, download' };
      }
      case 'pair': return { question: `Same ${card.type}?`, no: 'No, different', yes: 'Yes, merge' };
      case 'copies': return { question: 'You have this song twice', no: 'Keep both', yes: card.keep !== card.sides[0].track.id ? 'Keep this one' : card.sides[1].worse ? 'Keep the best' : 'Keep one' };
      case 'better': return { question: isBetter(card.offer) ? 'Better version found' : card.offer.same_recording ? 'Another file found' : 'Another version found', no: 'Keep mine', yes: 'Use this one' };
      case 'rename': return { question: 'Use the online name?', no: 'Keep mine', yes: 'Rename' };
      case 'sure': return { question: `Add ${n(card.items.length)} sure matches?`, no: 'One by one', yes: 'Add all' };
      case 'auto': return { question: 'Approve ones like these for you?', no: 'Not now', yes: 'Turn on' };
    }
  }
  const asked = $derived(top ? ask(top) : null);
  const removeLabel = $derived.by(() => {
    const copies = top?.kind === 'copies' ? deck.copiesLeft(top).length : 1;
    return copies > 2 ? `Remove all ${copies}` : copies === 2 ? 'Remove both' : 'Remove';
  });

  const order: Tally[] = ['added', 'improved', 'merged', 'renamed', 'removed', 'kept apart', 'left as is', 'for later'];
  const result = $derived(
    order
      .map((tally) => ({ tally, total: deck.done.filter((d) => d.tally === tally).reduce((sum, d) => sum + d.size, 0) }))
      .filter(({ total }) => total > 0)
      .map(({ tally, total }) => `${n(total)} ${tally}`)
      .join(' · '),
  );

  onMount(() => {
    deck.onSaved = () => onReviewed?.();
    deck.start();
    // Leaving means the answers stand. A closing tab sends them on its way out.
    const hide = () => deck.flushNow();
    window.addEventListener('pagehide', hide);
    const back = () => { if (deck.error) deck.start(); };
    window.addEventListener(BACK, back);
    return () => {
      window.removeEventListener('pagehide', hide);
      window.removeEventListener(BACK, back);
      deck.flush();
    };
  });

  let lastHeard: ReturnType<typeof heard> = null;
  /** What played until a card without sound, or the end of a round. */
  let interrupted: ReturnType<typeof heard> = null;
  /** Or about to: it can take a moment to start. */
  const plays = (t: NonNullable<ReturnType<typeof heard>>) =>
    !!player && (player.isPlaying(t.id, t.source) || player.isResolving(t.id, t.source));
  /** While you listen, the next card plays by itself. */
  function carryOn(step: () => void) {
    // Either side, when a card has two.
    const all = sounds(top);
    const before = interrupted ?? all.find(plays) ?? all[0] ?? lastHeard;
    lastHeard = before;
    const playing = !!before && plays(before);
    // Unless something else was put on in the meantime.
    const waiting = !!interrupted && !playing && !!player?.isCurrent(interrupted.id, interrupted.source);
    interrupted = null;
    step();
    if (!player || !before || !(playing || waiting)) return;
    if (deck.cards[0]?.kind === 'auto') return;
    const next = deck.finished ? null : heard(deck.cards[0]);
    if (!next) {
      interrupted = before;
      if (playing) player.play(before);
      return;
    }
    if (playing && next.id === before.id && next.source === before.source) return;
    player.play(next);
  }

  function answer(value: Answer) {
    if (!top || deck.finished || !deck.canSay(top, value)) return;
    pull = 0;
    carryOn(() => deck.answer(value));
  }

  const undo = () => carryOn(() => deck.undo());
  const nextRound = () => carryOn(() => deck.nextRound());

  function swiped(value: Answer) {
    haptic();
    answer(value);
  }

  function keydown(event: KeyboardEvent) {
    if (event.metaKey || event.altKey || editing) return;
    const target = event.target as HTMLElement;
    // Everywhere but in a text field: the arrows swipe, even after a click in the player.
    if (target.closest('input:not([type="range"]), textarea, select, dialog, [contenteditable]')) return;
    const key = event.key.toLowerCase();
    if (event.ctrlKey && key !== 'z') return;
    const track = heard(top);
    const run =
      key === 'z' ? undo
        : deck.finished ? (key === 'enter' && deck.cards.length > 0 && !target.closest('button, a') ? nextRound : undefined)
          : key === 'arrowright' ? () => answer('yes')
            : key === 'arrowleft' ? () => answer('no')
              : key === 'arrowdown' ? () => answer('later')
                : key === 'arrowup' ? () => answer('remove')
                : key === 'e' && editable ? () => { editing = true; }
                  : key === ' ' && track && !target.closest('button, a') ? () => player?.play(track)
                    : undefined;
    if (!run) return;
    event.preventDefault();
    event.stopPropagation();
    // What was clicked last would show a focus ring at the first key.
    if (key.startsWith('arrow')) (document.activeElement as HTMLElement | null)?.blur();
    if (!event.repeat) run();
  }

  function artOf(card: Card): { src: string | null; seed: string } {
    if (card.kind === 'pair') return { src: deck.about.get(`${card.type}:${card.keep}`)?.art ?? null, seed: `${card.type}:${card.keep}` };
    if (card.kind === 'copies') {
      const { track } = card.sides.find((s) => s.track.id === card.keep) ?? card.sides[0];
      return { src: deck.about.get(`track:${track.id}`)?.art ?? track.cover, seed: `track:${track.id}` };
    }
    if (card.kind === 'better') return { src: card.offer.yours.track.cover, seed: `track:${card.offer.yours.track.id}` };
    if ('track' in card) return { src: (card.kind === 'match' ? card.candidate.cover : null) ?? card.track.cover, seed: `track:${card.track.id}` };
    return { src: null, seed: card.key };
  }
</script>

<svelte:document onkeydowncapture={keydown} />

<!-- Clicking here never takes the keyboard from the cards; tabbing still does. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="page" onmousedown={(e) => e.preventDefault()}>
  <header>
    <h1>Data quality</h1>
    {#if deck.started}<p class="left" role="status"><a href="#tasks/{deck.started.taskId}">Adding {n(deck.started.count)} matches</a></p>
    {:else if !deck.loading && deck.left > 0}<p class="left"><span class="num" use:roll={deck.left}>{n(deck.left)}</span> left</p>{/if}
  </header>

  <!-- One view leaves while the other arrives, in the same place. -->
  <div class="view">
    {#if deck.finished}
      <section class="end" in:wallIn out:wallOut>
        <h2>{deck.left > 0 || deck.aside > 0 ? `${n(deck.done.length)} sorted` : 'All sorted'}</h2>
        <p class="sub">{result}</p>
        <ul class="wall">
          {#each deck.done as entry (entry.card.key)}
            {@const art = artOf(entry.card)}
            <li class:out={entry.answer === 'later' || entry.tally === 'removed'} title={`${nameOf(entry.card)}: ${entry.tally}`}>
              <PixelCover src={usable(art.src)} seed={art.seed} loading="eager" alt={`${nameOf(entry.card)}: ${entry.tally}`} />
            </li>
          {/each}
        </ul>
        <div class="end-actions">
          {#if deck.canUndo}<button type="button" class="btn-secondary" onclick={undo}>Undo last<kbd class="key" aria-hidden="true">Z</kbd></button>{/if}
          {#if deck.cards.length > 0}
            <button type="button" class="btn-primary" title="Next round (Enter)" onclick={nextRound}>Next {ROUND}<kbd class="key" aria-hidden="true">Enter</kbd></button>
          {:else if deck.aside > 0}
            <button type="button" class="btn-primary" onclick={() => void deck.restart()}>Go through the {n(deck.aside)} set aside</button>
          {/if}
        </div>
      </section>
    {:else if deck.error && !top}
      <div class="empty">
        <p class="empty-title">{deck.error}</p>
        <button type="button" class="btn-secondary" onclick={() => deck.start()}>Try again</button>
      </div>
    {:else if !top && deck.drained}
      <div class="empty">
        {#if deck.scanning}
          <p class="empty-title">Looking for duplicates</p>
        {:else if deck.aside > 0}
          <p class="empty-title">Only what you set aside is left</p>
          <button type="button" class="btn-secondary" onclick={() => void deck.restart()}>Go through {n(deck.aside)}</button>
        {:else}
          <p class="empty-title">Nothing to sort</p>
        {/if}
      </div>
    {:else}
      <div class="game" in:stackIn out:stackOut>
        <div class="round" role="progressbar" aria-label="This round" aria-valuemin="0" aria-valuemax={ROUND} aria-valuenow={deck.done.length}>
          {#each { length: ROUND } as _, i}<span class:on={i < deck.done.length} class:later={deck.done[i]?.answer === 'later'}></span>{/each}
        </div>

        <div class="stack">
          <CoverGlow src={light} />
          {#if !top}
            <div class="blank" role="status" aria-label="Loading"><span class="sk blank-art"></span><span class="sk blank-a"></span><span class="sk blank-b"></span></div>
          {/if}
          {#each deck.cards as card, index (card.key)}
            {@const face = ask(card)}
            <SwipeCard
              {index}
              label="{face.question} {nameOf(card)}"
              bind:pull
              allowed={(value) => deck.canSay(card, value)}
              exit={() => deck.exit}
              returning={deck.returning}
              onanswer={swiped}
            >
              <CardFace {card} question={face.question} />
            </SwipeCard>
          {/each}
        </div>

        <div class="answers">
          <button type="button" class="say no" style:--pull={Math.max(0, -pull)} disabled={!top || !deck.canSay(top, 'no')} onclick={() => answer('no')}>
            <i class="pxi pxi-arrow-left" aria-hidden="true"></i><span>{asked?.no ?? 'No'}</span>
          </button>
          <button type="button" class="say yes" style:--pull={Math.max(0, pull)} disabled={!top || !deck.canSay(top, 'yes')} onclick={() => answer('yes')}>
            <span>{asked?.yes ?? 'Yes'}</span><i class="pxi pxi-arrow-right" aria-hidden="true"></i>
          </button>
        </div>
        <div class="more">
          <button type="button" class="quiet" disabled={!deck.canUndo} title="Undo (Z)" onclick={undo}>Undo<kbd class="key" aria-hidden="true">Z</kbd></button>
          <button type="button" class="quiet" disabled={!top} title="Later (down arrow)" onclick={() => answer('later')}>Later<kbd class="key" aria-hidden="true"><i class="pxi pxi-arrow-down"></i></kbd></button>
          <button type="button" class="quiet" disabled={!editable} title="{top?.kind === 'match' ? 'More' : 'Edit'} (E)" onclick={() => (editing = true)}>{top?.kind === 'match' ? 'More' : 'Edit'}<kbd class="key" aria-hidden="true">E</kbd></button>
          <button type="button" class="quiet" disabled={!top || !deck.canSay(top, 'remove')} title="{removeLabel}, with the {top?.kind === 'copies' ? 'files' : 'file'} (up arrow)" onclick={() => answer('remove')}>{removeLabel}<kbd class="key" aria-hidden="true"><i class="pxi pxi-arrow-up"></i></kbd></button>
        </div>
      </div>
    {/if}
  </div>
</div>

<Dialog open={editing && !!editable} onClose={() => (editing = false)} title={top?.kind === 'match' ? 'All options' : 'Edit track'} width={820}>
  {#if editing && editable}
    <TrackCard
      track={editable}
      startEditing={top?.kind !== 'match'}
      onApprove={async (id, patch) => { await approveValidation(id, patch); outcome = 'added'; }}
      onReject={async (id) => { await rejectValidation(id); outcome = 'removed'; }}
      onResolved={() => { editing = false; carryOn(() => deck.drop(outcome)); }}
    />
  {/if}
</Dialog>

<style>
  /* The stack takes the height that is left, so the buttons stay in one place. */
  .page { isolation: isolate; box-sizing: border-box; display: flex; flex-direction: column; flex: 1 0 auto; width: 100%; height: 0; min-height: 590px; padding: var(--space-page);
    /* Centred on the window, like the player under it, as far as the space allows. */
    padding-right: clamp(var(--space-page), 100% - 420px - var(--space-page), var(--sidebar-width) + var(--space-page)); }
  .page:has(.end) { min-height: 650px; }
  .view { flex: 1; min-height: 0; display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
  .view > :global(*) { grid-area: 1 / 1; }
  header, .game, .end { width: 100%; max-width: 420px; margin-inline: auto; }
  .game { min-height: 0; display: flex; flex-direction: column; }
  header { display: flex; align-items: baseline; justify-content: space-between; gap: 16px; margin-bottom: 16px; }
  h1 { margin: 0; font-size: 28px; font-weight: 600; line-height: 1.05; letter-spacing: -0.035em; }
  .left { margin: 0; font-size: 14px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .num { display: inline-block; }
  .left a { color: var(--accent); }

  .round { display: flex; gap: 3px; margin-bottom: 16px; }
  .round span { flex: 1; height: 4px; border-radius: 1px; background: var(--border-strong); transition: background-color var(--motion-normal) var(--ease-out); }
  .round .on { background: var(--accent); }
  .round .later { background: var(--border-heavy); }

  /* Room below for the edges of the cards underneath. */
  .stack { --glow-inset: -4% -14%; position: relative; flex: 1; min-height: 0; max-height: 600px; display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); margin-bottom: 36px; }
  .blank { grid-area: 1 / 1; display: flex; flex-direction: column; gap: 12px; padding-bottom: 24px; overflow: hidden; border: 1px solid var(--border); border-radius: var(--radius-panel); }
  .blank-art { flex: 1; width: 100%; border-radius: 0; }
  .blank-a { width: 50%; height: 18px; margin: 4px 20px 0; }
  .blank-b { width: 70%; height: 14px; margin: 0 20px; }

  .answers { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .say {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-width: 0;
    min-height: 48px;
    padding: 0 12px;
    overflow: hidden;
    isolation: isolate;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-control);
    background: none;
    color: var(--text-bright);
    font-family: inherit;
    font-size: 14px;
    font-weight: 600;
    cursor: pointer;
  }
  .say .pxi { font-size: 18px; color: var(--muted); }
  /* Fills up as the card is dragged that way: when it is full, letting go counts. */
  .say::before { content: ''; position: absolute; inset: 0; z-index: -1; background: var(--surface-2); transform: scaleX(var(--pull)); transform-origin: right; }
  .say.yes::before { transform-origin: left; }
  .say:hover:not(:disabled) { background: var(--surface); }
  .say:disabled { color: var(--muted-2); cursor: default; }
  .more { display: flex; flex-wrap: wrap; justify-content: center; gap: 4px; margin-top: 8px; }
  .quiet { display: inline-flex; align-items: center; justify-content: center; gap: 6px; min-width: 72px; min-height: 36px; padding: 0 10px; white-space: nowrap; border: 0; border-radius: var(--radius-control); background: none; color: var(--muted); font-family: inherit; font-size: 14px; cursor: pointer; }
  .quiet:hover:not(:disabled) { color: var(--text-bright); }
  .quiet:disabled { color: var(--muted-2); opacity: 0.5; cursor: default; }

  .end h2 { margin: 24px 0 4px; font-size: 24px; font-weight: 600; letter-spacing: -0.025em; color: var(--text-bright); }
  .sub { margin: 0 0 20px; font-size: 14px; color: var(--muted); }
  .wall { display: grid; grid-template-columns: repeat(5, 1fr); gap: 6px; margin: 0 0 24px; padding: 0; list-style: none; }
  .wall li { aspect-ratio: 1; overflow: hidden; border-radius: var(--radius-chip); background: var(--surface); }
  .wall li.out :global(.cover-art) { opacity: 0.2; }
  .wall :global(.cover-art) { width: 100%; height: 100%; object-fit: cover; }
  .end-actions { display: flex; gap: 8px; }
  .end-actions button { display: inline-flex; align-items: center; justify-content: center; gap: 8px; flex: 1; min-height: 48px; font-size: 14px; }
  .empty { padding: 72px 16px; }
  .empty button { margin-top: 12px; }

  @media (min-width: 768px) { h1 { font-size: 32px; } }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .quiet { min-height: 44px; }
    .empty button { min-height: 44px; }
  }
</style>
