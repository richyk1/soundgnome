import { runNavigation } from '../navigation-motion';

const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');

/**
 * Opens an album, artist or playlist from a card. Only the clicked card's cover is
 * named for the view transition while the old page is captured; when the page
 * switches, the name moves to the detail cover (see Library.svelte), so the name
 * is never on two elements at once and the cover grows into the page.
 * Falls back to the plain route transition when covers can't morph.
 */
export function openFromCard(e: Event, update: () => void | Promise<void>): void {
  const cover = (e.currentTarget as HTMLElement | null)?.querySelector<HTMLElement>('.cover-wrap');
  const root = document.documentElement;
  if (!cover || reduced.matches || typeof document.startViewTransition !== 'function') {
    void runNavigation(update);
    return;
  }
  cover.style.viewTransitionName = 'cover-hero';
  const clear = () => {
    cover.style.viewTransitionName = '';
    delete root.dataset.coverMorph;
  };
  setTimeout(clear, 600);
  void runNavigation(async () => {
    cover.style.viewTransitionName = '';
    root.dataset.coverMorph = '';
    await update();
  });
}
