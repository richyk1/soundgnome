// How a round ends and the next one starts. The last card flies off, and the covers of
// the round are dealt from where the stack was; going on gathers them there again, and
// the new cards come up out of that pile.
import type { TransitionConfig } from 'svelte/transition';
import { duration } from '../motion';
import { deck, type Answer } from './deck.svelte';

const OUT = 'cubic-bezier(.16, 1, .3, 1)';
const IN = 'cubic-bezier(.5, 0, .75, 0)';
const GATHER = 'cubic-bezier(.6, 0, .3, 1)';
/** Covers in a pile don't lie straight. */
const tilt = (i: number) => ((i * 47) % 22) - 11;

/** Where a card goes for an answer, from 0 (where it is) to 1 (gone). */
export const flight = (answer: Answer, from: number) => (u: number) =>
  answer === 'later'
    ? `translate(${from}px, ${u * 60}px) scale(${1 - u * 0.06})`
    : answer === 'remove'
    ? `translate(${from}px, ${-u * window.innerHeight}px)`
    : `translate(${from + u * (answer === 'yes' ? 1 : -1) * (window.innerWidth / 2 + 260 - Math.abs(from))}px, ${u * 24}px) rotate(${from / 24 + u * (answer === 'yes' ? 10 : -10)}deg)`;

/** Plays `steps` on parts of a view as one Svelte transition. */
function choreograph(node: Element, leaving: boolean, ms: number, steps: (play: Play) => void): TransitionConfig {
  // Turned around halfway: what the other direction left in place goes first.
  for (const running of node.getAnimations({ subtree: true })) if (running.id === 'round') running.cancel();
  const total = duration(ms);
  if (total > 0) {
    steps((part, frames, options) => {
      part.animate(frames, { id: 'round', easing: leaving ? IN : OUT, fill: leaving ? 'forwards' : 'backwards', ...options });
    });
  }
  return { duration: total, css: () => (leaving ? 'pointer-events: none;' : '') };
}
type Play = (part: Element, frames: Keyframe[], options: KeyframeAnimationOptions) => void;

const around = (node: Element) => node.querySelectorAll('.round, .glow, .answers, .more');
const words = (node: Element) => node.querySelectorAll('h2, .sub, .end-actions');

/** From each cover to the middle of them all. */
function piled(node: Element): { cover: HTMLElement; at: string }[] {
  const wall = node.querySelector('.wall')?.getBoundingClientRect();
  if (!wall) return [];
  const covers = [...node.querySelectorAll<HTMLElement>('.wall li')];
  // Measured together, before anything moves.
  const places = covers.map((cover) => ({ x: cover.offsetLeft + cover.offsetWidth / 2, y: cover.offsetTop + cover.offsetHeight / 2 }));
  const list = node.querySelector<HTMLElement>('.wall')!;
  const middle = { x: list.offsetLeft + wall.width / 2, y: list.offsetTop + wall.height / 2 };
  return covers.map((cover, i) => ({
    cover,
    at: `translate(${middle.x - places[i].x}px, ${middle.y - places[i].y}px) rotate(${tilt(i)}deg) scale(2)`,
  }));
}

/** The stack goes: its top card like any other, the ones under it sink away. */
export const stackOut = (node: Element) =>
  choreograph(node, true, 300, (play) => {
    node.querySelectorAll<HTMLElement>('.card').forEach((card) => {
      const now = getComputedStyle(card).transform;
      if (card.ariaHidden === 'true') {
        play(card, [{ transform: now, opacity: 1 }, { transform: `${now} scale(.9)`, opacity: 0 }], { duration: 160 });
        return;
      }
      const to = flight(deck.exit, new DOMMatrix(now).m41)(1);
      play(card, [{ transform: now, opacity: 1 }, { opacity: 1, offset: 0.7 }, { transform: to, opacity: 0 }], { duration: 280 });
    });
    for (const part of around(node)) play(part, [{ opacity: getComputedStyle(part).opacity }, { opacity: 0 }], { duration: 200, easing: 'ease-out' });
  });

/** The covers are dealt, and then what was removed or set aside dims. */
export const wallIn = (node: Element) =>
  choreograph(node, false, 950, (play) => {
    piled(node).forEach(({ cover, at }, i) => {
      const delay = 110 + i * 20;
      play(cover, [{ transform: at, opacity: 0 }, { opacity: 1, offset: 0.25 }, { transform: 'none', opacity: 1 }], { duration: 520, delay });
      const art = cover.matches('.out') && cover.querySelector('.cover-art');
      if (art) play(art, [{ opacity: 1 }, { opacity: getComputedStyle(art).opacity }], { duration: 320, delay: delay + 300, easing: 'ease' });
    });
    words(node).forEach((part, i) => {
      play(part, [{ transform: 'translateY(10px)', opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 420, delay: 160 + i * 90 });
    });
  });

/** And gathered again, last one first. */
export const wallOut = (node: Element) =>
  choreograph(node, true, 400, (play) => {
    const all = piled(node);
    all.forEach(({ cover, at }, i) => {
      play(cover, [{ transform: 'none', opacity: 1 }, { opacity: 1, offset: 0.75 }, { transform: at, opacity: 0 }], { duration: 300, delay: (all.length - 1 - i) * 5, easing: GATHER });
    });
    for (const part of words(node)) play(part, [{ opacity: 1 }, { opacity: 0 }], { duration: 160, easing: 'ease-out' });
  });

/** New cards come up out of the pile. An undo brings the last one back from its side. */
export const stackIn = (node: Element) =>
  choreograph(node, false, 860, (play) => {
    const back = deck.returning;
    const cards = [...node.querySelectorAll<HTMLElement>('.card')];
    cards.forEach((card, i) => {
      const own = getComputedStyle(card).transform;
      const rest = own === 'none' ? 'translateY(0)' : own;
      const from = i === 0 && back ? flight(back, 0)(1) : `translateY(${26 + i * 10}px) rotate(${tilt(i + 3) / 3}deg) scale(.72)`;
      // The top one first and at once solid, or the others would shine through it.
      play(card, [{ transform: from, opacity: 0 }, { opacity: 1, offset: 0.12 }, { transform: rest, opacity: 1 }], { duration: 480, delay: 260 + i * 60 });
    });
    for (const part of around(node)) play(part, [{ opacity: 0 }, { opacity: getComputedStyle(part).opacity }], { duration: 300, delay: 320, easing: 'ease-out' });
  });
