import type { Action } from 'svelte/action';
import { cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';

const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

/**
 * Pops the element when `state` changes after mount (a like, play/pause,
 * shuffle), confirming the toggle. It never plays on first render, so rows
 * scrolling into view stay still.
 */
export const pop: Action<HTMLElement, unknown> = (node, state) => {
  let last = state;
  return {
    update(next) {
      if (Object.is(next, last)) return;
      last = next;
      if (reducedMotion.matches) return;
      node.animate(
        [{ transform: 'scale(1)' }, { transform: 'scale(1.25)', offset: 0.35 }, { transform: 'scale(1)' }],
        { duration: 260, easing: 'cubic-bezier(.16, 1, .3, 1)' },
      );
    },
  };
};

/** A duration for Svelte transitions and animations: none when motion is reduced. */
export const duration = (ms: number): number => (reducedMotion.matches ? 0 : ms);

interface IndicatorOptions {
  active?: string;
  pseudo?: string;
  /** `y` for a mark that runs down the side of stacked rows. */
  axis?: 'x' | 'y';
}

/**
 * Slides the selection mark (a pseudo-element of the active child) from the old
 * child to the new one, showing where the selection went.
 */
export const slideIndicator: Action<HTMLElement, IndicatorOptions | undefined> = (
  node,
  { active = '.active', pseudo = '::after', axis = 'x' } = {},
) => {
  let last = node.querySelector<HTMLElement>(active);
  const [start, size] = axis === 'x' ? (['left', 'width'] as const) : (['top', 'height'] as const);
  const observer = new MutationObserver(() => {
    const next = node.querySelector<HTMLElement>(active);
    if (!next || next === last) return;
    const previous = last;
    last = next;
    if (!previous?.isConnected || reducedMotion.matches) return;
    const from = previous.getBoundingClientRect();
    const to = next.getBoundingClientRect();
    if (!from[size] || !to[size]) return;
    const shift = from[start] + from[size] / 2 - (to[start] + to[size] / 2);
    const [move, scale] = axis === 'x' ? ['translateX', 'scaleX'] : ['translateY', 'scaleY'];
    next.animate(
      [{ transform: `${move}(${shift}px) ${scale}(${from[size] / to[size]})` }, { transform: 'none' }],
      { duration: 220, easing: 'cubic-bezier(.16, 1, .3, 1)', pseudoElement: pseudo },
    );
  });
  observer.observe(node, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] });
  return { destroy: () => observer.disconnect() };
};

/** Marks a number that just changed with a short roll. Never plays on first render. */
export const roll: Action<HTMLElement, unknown> = (node, value) => {
  let last = value;
  return {
    update(next) {
      if (Object.is(next, last)) return;
      const up = Number(next) > Number(last);
      last = next;
      if (reducedMotion.matches) return;
      node.animate(
        [{ opacity: 0, transform: `translateY(${up ? 6 : -6}px)` }, { opacity: 1, transform: 'none' }],
        { duration: 180, easing: 'cubic-bezier(.16, 1, .3, 1)' },
      );
    },
  };
};

const shownImages = new Set<string>();

/** Fades an image in the first time it loads, so covers don't snap in one by one.
 *  Ones already seen show at once: recycled grid cells must not flicker. */
export const loadFade: Action<HTMLImageElement> = (node) => {
  if (node.complete || shownImages.has(node.src) || reducedMotion.matches) {
    shownImages.add(node.src);
    return;
  }
  node.style.opacity = '0';
  const show = () => {
    shownImages.add(node.src);
    node.style.opacity = '';
    node.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 180, easing: 'ease-out' });
  };
  node.addEventListener('load', show, { once: true });
  node.addEventListener('error', show, { once: true });
  return {
    destroy() {
      node.removeEventListener('load', show);
      node.removeEventListener('error', show);
    },
  };
};

/** Svelte `out:` transition for a list row the user just dealt with: it fades
 *  and closes the gap, so the next row moves up instead of jumping. */
export function collapse(node: HTMLElement, { ms = 200 }: { ms?: number } = {}): TransitionConfig {
  const style = getComputedStyle(node);
  const height = node.offsetHeight;
  const [top, bottom, padTop, padBottom] = [
    style.marginTop, style.marginBottom, style.paddingTop, style.paddingBottom,
  ].map(parseFloat);
  return {
    duration: duration(ms),
    easing: cubicOut,
    css: (t) => `overflow: hidden; opacity: ${t}; height: ${t * height}px; min-height: 0;
      margin-top: ${t * top}px; margin-bottom: ${t * bottom}px;
      padding-top: ${t * padTop}px; padding-bottom: ${t * padBottom}px;`,
  };
}
