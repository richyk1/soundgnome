<script lang="ts">
  // One card in the stack. The top one follows the pointer and flies off in the
  // direction it was thrown; the ones under it wait, slightly smaller.
  import type { Snippet } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import type { TransitionConfig } from 'svelte/transition';
  import { duration } from '../motion';
  import type { Answer } from './deck.svelte';

  interface Props {
    /** 0 is the top card. */
    index: number;
    label: string;
    /** -1 to 1: how close the drag is to "no" or "yes". */
    pull: number;
    /** Whether letting go on that side would count. */
    allowed: (answer: Answer) => boolean;
    /** How it leaves, read at that moment. */
    exit: () => Answer;
    /** Set when an undo brings it back: the side it left by. */
    returning: Answer | null;
    onanswer: (answer: Answer) => void;
    children: Snippet;
  }
  let { index, label, pull = $bindable(), allowed, exit, returning, onanswer, children }: Props = $props();

  const REACH = 110;
  /** px per ms: a quick flick counts before it gets that far. */
  const FLICK = 0.5;

  let x = $state(0);
  let dragging = $state(false);
  let start: { x: number; y: number; id: number } | null = null;
  let last = { x: 0, t: 0 };
  let speed = 0;
  let moved = false;

  function down(event: PointerEvent) {
    moved = false;
    if (index !== 0 || event.button !== 0 ) return;
    start = { x: event.clientX, y: event.clientY, id: event.pointerId };
    last = { x: event.clientX, t: event.timeStamp };
    speed = 0;
  }

  function move(event: PointerEvent) {
    if (!start || event.pointerId !== start.id) return;
    const dx = event.clientX - start.x;
    if (!dragging) {
      if (Math.abs(event.clientY - start.y) > 10 && Math.abs(dx) < 10) { start = null; return; }
      if (Math.abs(dx) < 8) return;
      dragging = moved = true;
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
    }
    if (event.timeStamp > last.t) speed = (event.clientX - last.x) / (event.timeStamp - last.t);
    last = { x: event.clientX, t: event.timeStamp };
    // A side that doesn't count resists.
    x = allowed(dx > 0 ? 'yes' : 'no') ? dx : dx / 5;
    pull = Math.max(-1, Math.min(1, x / REACH));
  }

  function up(event: PointerEvent) {
    if (!start || event.pointerId !== start.id) return;
    start = null;
    if (!dragging) return;
    dragging = false;
    pull = 0;
    const answer: Answer = x > 0 ? 'yes' : 'no';
    const thrown = Math.abs(speed) > FLICK && Math.sign(speed) === Math.sign(x) && Math.abs(x) > 30;
    if (event.type === 'pointerup' && allowed(answer) && (Math.abs(x) >= REACH || thrown)) onanswer(answer);
    else x = 0;
  }

  /** A drag that ends on a link must not open it. */
  function click(event: MouseEvent) {
    if (moved) { event.preventDefault(); event.stopPropagation(); }
  }

  const path = (answer: Answer, from: number) => (u: number) =>
    answer === 'later'
      ? `translate(${from}px, ${u * 60}px) scale(${1 - u * 0.06})`
      : answer === 'remove'
      ? `translate(${from}px, ${-u * window.innerHeight}px)`
      : `translate(${from + u * (answer === 'yes' ? 1 : -1) * (window.innerWidth / 2 + 260 - Math.abs(from))}px, ${u * 24}px) rotate(${from / 24 + u * (answer === 'yes' ? 10 : -10)}deg)`;

  function leave(_node: Element): TransitionConfig {
    const answer = exit();
    const at = path(answer, x);
    return {
      duration: duration(answer === 'later' ? 200 : 280),
      easing: (t) => 1 - cubicOut(1 - t),
      css: (t, u) => `z-index: 20; pointer-events: none; transform: ${at(u)}; opacity: ${answer === 'later' ? t : Math.min(1, t * 3)};`,
    };
  }

  function arrive(_node: Element): TransitionConfig {
    if (!returning) return { duration: duration(180), css: (t) => `opacity: ${t};` };
    const at = path(returning, 0);
    return { duration: duration(280), easing: cubicOut, css: (t, u) => `transform: ${at(u)}; opacity: ${Math.min(1, t * 2)};` };
  }
</script>

<!-- The buttons under the stack do the same; this is the shortcut for a pointer. -->
<div
  class="card"
  class:dragging
  role="group"
  aria-label={label}
  aria-hidden={index !== 0}
  inert={index !== 0}
  style:z-index={10 - index}
  style:transform={index === 0 ? (x ? `translate(${x}px) rotate(${x / 24}deg)` : 'none') : `translateY(${index * 10}px) scale(${1 - index * 0.04})`}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onclickcapture={click}
  ondragstart={(e) => e.preventDefault()}
  in:arrive
  out:leave
>
  {@render children()}
</div>

<style>
  .card {
    grid-area: 1 / 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius-panel);
    background: linear-gradient(color-mix(in srgb, var(--accent) 9%, var(--bg)), var(--bg) 85%);
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
    cursor: grab;
    transition: transform var(--motion-normal) var(--ease-out);
  }
  .card.dragging { cursor: grabbing; transition: none; }
</style>
