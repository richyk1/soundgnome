/** Where you are in the app. It lives in the address, so a refresh, a bookmark
 *  and the back button all land on the same page: `#albums/12`, `#tools/providers`. */

const PAGES = ['download', 'tasks', 'tools', 'ingest', 'likes', 'search', 'data-quality', 'ai'] as const;
export type Page = (typeof PAGES)[number] | 'library';

const LAST_PLACE_KEY = 'soundome.last-place';

/** The address after `#`, split at the slashes. */
export function placeParts(): string[] {
  return location.hash.slice(1).split('/');
}

/** The page the address names. The library's own tabs, and anything unknown, are the library. */
export function currentPage(): Page {
  const [name] = placeParts();
  return PAGES.find((page) => page === name) ?? 'library';
}

export function pushPage(page: Exclude<Page, 'library'>, section?: string) {
  const hash = section ? `#${page}/${section}` : `#${page}`;
  if (location.hash !== hash) history.pushState(null, '', hash);
}

/** The item open inside the current page, like `42` in `#tasks/42`. */
export function currentItem(): number | null {
  return parseInt(placeParts()[1]) || null;
}

/** The tab open inside the current page, or the first one. */
export function currentSection<T extends string>(sections: readonly T[]): T {
  const name = placeParts()[1];
  return sections.find((section) => section === name) ?? sections[0];
}

/** Switching tabs inside a page is not a step for the back button. */
export function replaceSection(section: string) {
  history.replaceState(null, '', `${location.search}#${placeParts()[0]}/${section}`);
}

// The bare address, which is also how the installed app opens, continues where you
// left off. This runs on import, before any page reads the address.
try {
  const last = localStorage.getItem(LAST_PLACE_KEY);
  if (!location.hash && last) history.replaceState(null, '', location.search + last);
  const remember = () => localStorage.setItem(LAST_PLACE_KEY, location.hash);
  window.addEventListener('pagehide', remember);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) remember();
  });
} catch {
  // Storage is blocked: the address alone still survives a refresh.
}
