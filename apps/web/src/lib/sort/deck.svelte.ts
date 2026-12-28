import { SvelteMap } from 'svelte/reactivity';
import {
  answerBetterVersion, applyRemoteAuditName, approveSureMatches, approveValidation, cleanupOrphans, dismissRemoteAuditResult,
  getAlbum, getAlbumTracks, getAutoApprove, setAutoApprove, getArtist, getArtistTracks, getBestPart, getCopies, getDuplicateGroups, getIgnoredDuplicates, getOrphans,
  getPendingPage, getRemoteReferenceAudit, getSureMatches, getVersions, getBetterVersions,
  hasSample, ignoreDuplicatePair, keepCopy, lookUpMatches, mergeLater, originalAudio, removeCopies, versionAudio,
} from '../api';
import { artwork } from '../artwork';
import { settled } from '../connection.svelte';
import { answeredTracks, waiting } from '../outbox';
import { failure } from '../reasons';
import { toasts } from '../toasts.svelte';
import type {
  BetterVersionDto, CopyDto, MatchCandidateDto, OrphanedEntityDto, PatchValidationBody, PendingValidationDto,
  ReferenceAuditViewDto, ReviewGroup, SureMatchDto,
} from '../types';

/**
 * Everything Data quality has to ask, dealt as one stack of yes/no cards in
 * short rounds. An answer is held back while it can still be undone, then sent
 * in the background, so the next card never waits for the server.
 */

export const ROUND = 20;
/** Answers that can still be undone. Older ones have been sent. */
const HELD = 5;
/** Cards ready in the stack: the one on top, and the next ones loading under it. */
const AHEAD = 3;
const PAGE = 50;
/** Fewer certain matches than this are asked one by one. */
const SURE_MIN = 5;
const VERSIONS = 3;
/** Coming back after this long deals a fresh stack. */
const STALE_MS = 30 * 60_000;
const LATER_KEY = 'soundome.sort.later';
const OFFERED_KEY = 'soundome.sort.auto-offered';
/** This many matches in a row, each this certain, and it offers to do them itself. */
const STREAK = 3;
const CERTAIN = 0.9;
const EMPTY_KEY = 'soundome.sort.empty-kept';
const QUESTIONS_KEY = 'soundome.sort.questions';
/** Comparing files is quick, unless the server just started. Then the other cards are
 *  dealt first. */
const FILES_MS = 2_500;

/** `remove` is for a card about one song, whatever it asks. */
export type Answer = 'yes' | 'no' | 'later' | 'remove';
type Kind = 'artist' | 'album';

export interface Side {
  id: number;
  name: string;
  /** What helps to tell it apart: artist, album, how much there is of it. */
  detail: string;
}

export type Card =
  | { kind: 'match'; key: string; group: ReviewGroup; track: PendingValidationDto; candidate: MatchCandidateDto }
  | { kind: 'keep'; key: string; group: ReviewGroup; track: PendingValidationDto }
  | { kind: 'blocked'; key: string; group: ReviewGroup; track: PendingValidationDto; at: number }
  | { kind: 'pair'; key: string; type: Kind; sides: [Side, Side]; keep: number }
  /** One song, two files. The better one comes first. `song` has every copy: a third one
   *  gets a card of its own. */
  | { kind: 'copies'; key: string; song: CopyDto[]; sides: [CopyDto, CopyDto]; keep: number; official: number | null;
      /** Merging them takes a track out of review, so the card itself is not counted. */
      sorts: boolean }
  /** The artist gives away a better file of a library track. */
  | { kind: 'better'; key: string; offer: BetterVersionDto }
  | { kind: 'rename'; key: string; audit: ReferenceAuditViewDto }
  | { kind: 'sure'; key: string; items: SureMatchDto[] }
  | { kind: 'empty'; key: string; items: OrphanedEntityDto[] }
  /** An offer, not something to sort: it takes no place in the round. */
  | { kind: 'auto'; key: string; from: number };

export type Tally = 'added' | 'removed' | 'merged' | 'improved' | 'renamed' | 'kept apart' | 'left as is' | 'for later';

export interface Done {
  card: Card;
  answer: Answer;
  tally: Tally;
  /** How many things this one answer dealt with. */
  size: number;
  held: boolean;
  send?: () => Promise<void>;
  undo?: () => void;
}

const types: Record<Kind, 'artists' | 'albums'> = { artist: 'artists', album: 'albums' };
const count = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? '' : 's'}`;
export const names = (artists: { name: string }[]) => artists.map((a) => a.name).join(', ');
export const clock = (s: number | null | undefined) =>
  s ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}` : null;

function read<T>(key: string, fallback: T): T {
  try {
    return (JSON.parse(localStorage.getItem(key) ?? 'null') as T | null) ?? fallback;
  } catch {
    return fallback;
  }
}
function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage is blocked: it is only forgotten after a refresh.
  }
}

const patchFrom = (c: MatchCandidateDto): PatchValidationBody => ({
  title: c.title,
  artists: c.artists.map((a) => a.name),
  album_title: c.album?.title ?? undefined,
  genre: c.genre ?? undefined,
  date: c.date ?? undefined,
  track_number: c.track_number ?? undefined,
  disc_number: c.disc_number ?? undefined,
  label: c.label ?? undefined,
});

/** Of the same recording, one that lacks some high tones may not be the better file. */
export const isBetter = ({ yours, version, same_recording }: BetterVersionDto) =>
  same_recording && (version.highest_hz ?? 0) >= (yours.highest_hz ?? 0);

export const versionUrl = (c: MatchCandidateDto) =>
  c.references.find((r) => r.ref_type === 'Provider' && r.external_url)?.external_url ?? null;

/** One review group, read a page at a time. */
class Pool {
  cards: Card[] = [];
  /** How many there were at the start. */
  total = 0;
  private after: number | undefined;
  private more = true;
  private loading: Promise<void> | null = null;
  constructor(private group: ReviewGroup) {}

  get empty() { return this.cards.length === 0 && !this.more; }

  /** Loads until there is something to draw. */
  load(deck: Deck): Promise<void> {
    if (!this.more || this.cards.length >= 10) return Promise.resolve();
    return (this.loading ??= this.read(deck).finally(() => { this.loading = null; }));
  }

  private async read(deck: Deck) {
    while (this.more && this.cards.length < 10) {
      const page = await getPendingPage({ group: this.group, after: this.after, limit: PAGE });
      if (this.after === undefined) this.total = page.counts[this.group];
      this.after = page.items.at(-1)?.id ?? this.after;
      this.more = page.items.length === PAGE;
      const tracks = page.items.filter((t) => !deck.skips(t.id));
      const found = new Map<number, MatchCandidateDto>();
      if (this.group === 'possible' && tracks.length > 0) {
        for (const { id, candidates } of await lookUpMatches(tracks.map((t) => t.id))) {
          const best = candidates.toSorted((a, b) => b.score - a.score)[0];
          if (best) found.set(id, best);
        }
      }
      // The likeliest matches first: a run of quick answers.
      tracks.sort((a, b) => (found.get(b.id)?.score ?? 0) - (found.get(a.id)?.score ?? 0));
      for (const track of tracks) {
        const candidate = found.get(track.id);
        const key = `track:${track.id}`;
        const { group } = this;
        this.cards.push(
          candidate ? { kind: 'match', key, group, track, candidate }
            : this.group === 'blocked' ? { kind: 'blocked', key, group, track, at: 0 }
              : { kind: 'keep', key, group, track },
        );
      }
    }
  }
}

export class Deck {
  /** Top card first. */
  cards: Card[] = $state.raw([]);
  /** This round's answers, oldest first. */
  done: Done[] = $state.raw([]);
  /** Tracks in review, without those answered here. `null` until it is known. */
  private tracks: number | null = $state(null);
  /** Questions that are not about a track in review. Finding them takes a while, so
   *  until then it is as many as last time. */
  private questions = $state(read(QUESTIONS_KEY, 0));
  /** Those found so far. */
  private found = 0;
  loading = $state(true);
  /** The slow search for duplicates is still going. */
  scanning = $state(false);
  error: string | null = $state(null);
  sending = $state(0);
  /** Artwork and a few song names for the two sides of a pair. */
  about = new SvelteMap<string, { art: string | null; songs: string[] }>();
  versions = new SvelteMap<number, MatchCandidateDto[] | 'failed'>();
  /** Where to start a track, to hear quickly what it is. */
  bestParts = new Map<number, number | Promise<number>>();
  /** Whether there is a clip of a blocked track. */
  originals = new SvelteMap<number, boolean>();
  /** Which way the last card left, for its animation. */
  exit: Answer = 'later';
  /** Set while a card comes back, for its animation. */
  returning: Answer | null = null;
  onSaved: () => void = () => {};

  private pools: Record<ReviewGroup, Pool> = Deck.pools();
  private batches: Card[] = [];
  private others: Card[] = [];
  private later: Set<number> = new Set(read<number[]>(LATER_KEY, []));
  /** Tracks answered this session, whatever the server still lists. */
  private answered = answeredTracks();
  /** Tracks on a card about copies: which one stays comes before what it is. */
  private copied = new Set<number>();
  private merged = new Map<string, number>();
  /** Answers on their way, oldest first. They go one at a time. */
  private queue: (() => Promise<void>)[] = [];
  private working: Promise<void> | null = null;
  private openedAt = 0;

  private static pools() {
    return { possible: new Pool('possible'), no_match: new Pool('no_match'), blocked: new Pool('blocked') };
  }

  left = $derived((this.tracks ?? 0) + this.questions);
  /** Nothing is left to deal, apart from what was set aside. */
  drained = $state(false);
  finished = $derived(this.done.length >= ROUND || (this.cards.length === 0 && this.drained && this.done.length > 0));
  canUndo = $derived(this.done.at(-1)?.held ?? false);
  aside = $state(0);
  /** Matches from this certainty up are approved unasked. */
  auto: number | null = $state(null);
  /** What the last offer that was taken up set in motion. */
  started: { count: number; taskId: number } | null = $state(null);
  private streak = 0;

  skips = (id: number) => this.later.has(id) || this.answered.has(id) || this.copied.has(id);

  /** Takes over the server's number of tracks in review, once it knows every answer.
   *  `watched`: the page is open, where the number only goes down. */
  hear(tracks: number, watched: boolean) {
    if (this.tracks === null) this.tracks = Math.max(0, tracks - answeredTracks().size);
    else if (!this.loading && this.sending === 0 && !this.done.some((d) => d.held) && waiting().length === 0 && (!watched || tracks < this.tracks)) {
      this.tracks = tracks;
    }
  }

  private ask(n: number) {
    this.found += n;
    this.questions = Math.max(this.questions, this.found);
  }

  /** One less to go; the result takes it back. */
  private less(what: 'tracks' | 'questions', n = 1): () => void {
    const change = (by: number) => {
      if (what === 'tracks') { this.tracks = Math.max(0, (this.tracks ?? 0) + by); return; }
      this.found += by;
      this.questions = Math.max(0, this.questions + by);
      write(QUESTIONS_KEY, this.questions);
    };
    change(-n);
    return () => change(n);
  }

  // ── Loading ────────────────────────────────────────────────────────────────
  start() {
    this.started = null;
    // A failed start is tried again; anything else is still good.
    if (this.error) return void this.open();
    if (this.done.length > 0 || Date.now() - this.openedAt < STALE_MS) {
      this.fill();
      // It may have been changed in Tools.
      void getAutoApprove().then(({ from }) => { this.auto = from; }, () => {});
    }
    else void this.open();
  }

  /** Deals from the top again, with everything that was set aside. */
  async restart() {
    this.flush();
    this.later.clear();
    write(LATER_KEY, []);
    this.done = [];
    await this.working;
    await this.open();
  }

  private async open() {
    this.openedAt = Date.now();
    this.loading = true;
    this.drained = false;
    this.error = null;
    this.cards = [];
    this.batches = [];
    this.others = [];
    this.found = 0;
    this.pools = Deck.pools();
    this.aside = this.later.size;
    this.copied.clear();
    await settled();
    // Answers that couldn't be sent yet are not asked again either.
    for (const id of answeredTracks()) this.answered.add(id);
    const copies = this.findCopies();
    const better = this.findBetter(copies);
    await Promise.race([better, new Promise((done) => setTimeout(done, FILES_MS))]);
    try {
      const [sure, orphans, audits, auto] = await Promise.all([
        getSureMatches(), getOrphans(), getRemoteReferenceAudit(), getAutoApprove(),
        ...Object.values(this.pools).map((pool) => pool.load(this)),
      ]);
      this.auto = auto.from;
      this.tracks = Math.max(0, Object.values(this.pools).reduce((sum, pool) => sum + pool.total, 0) - answeredTracks().size);
      if (sure.running === null && sure.items.length >= SURE_MIN) {
        this.batches.push({ kind: 'sure', key: 'sure', items: sure.items });
      }
      // Asked again only once there is more to clear than what was left last time.
      if (orphans.length > read(EMPTY_KEY, 0)) {
        this.batches.push({ kind: 'empty', key: 'empty', items: orphans });
        this.ask(1);
      }
      const renames = audits.filter((a) => a.status === 'mismatch' && a.remote_name);
      this.others.push(...renames.map((audit): Card => ({ kind: 'rename', key: `rename:${audit.id}`, audit })));
      this.ask(renames.length);
    } catch {
      this.error = "Couldn't load what needs sorting.";
      this.openedAt = 0;
    }
    this.loading = false;
    this.fill();
    if (!this.error && !this.scanning) void this.scan(copies);
  }

  private async findBetter(copies: Promise<boolean>) {
    try {
      const [better] = await Promise.all([getBetterVersions(), copies]);
      // Of a song you have twice, the copy that stays comes first.
      const offers = better.filter(({ yours }) => !this.copied.has(yours.track.id));
      this.others.unshift(...offers.map((offer): Card => ({ kind: 'better', key: `better:${offer.yours.track.id}`, offer })));
      this.ask(offers.length);
      this.fill();
    } catch {
      // The other cards don't depend on it; the next visit looks again.
    }
  }

  private async findCopies(): Promise<boolean> {
    try {
      for (const { official_secs, copies: song } of await getCopies()) {
        const [best, ...rest] = song;
        // Merging leaves one entry, in the library if any of them is.
        const reviewed = [best, ...rest].filter((copy) => !copy.in_library).length;
        const sorts = reviewed > rest.length ? reviewed - 1 : reviewed;
        for (const [i, other] of rest.entries()) {
          if (this.answered.has(other.track.id) || this.answered.has(best.track.id)) continue;
          this.others.unshift({
            kind: 'copies',
            key: `copies:${best.track.id}:${other.track.id}`,
            song,
            sides: [best, other],
            keep: best.track.id,
            official: official_secs,
            sorts: i < sorts,
          });
          if (i >= sorts) this.ask(1);
        }
        for (const { track } of [best, ...rest]) this.copied.add(track.id);
      }
      // It took too long and they were dealt already. The card on top stays put.
      const [top, ...under] = this.cards;
      if (top) this.cards = [top, ...under.filter((card) => !('track' in card) || !this.copied.has(card.track.id))];
      return true;
    } catch {
      // The other cards don't depend on it; the next visit looks again.
      return false;
    }
  }

  /** Comparing all names takes a while, so these cards join later. */
  private async scan(copies: Promise<boolean>) {
    this.scanning = true;
    const seen = new Set<string>();
    const add = (type: Kind, a: Side, b: Side) => {
      const key = `pair:${type}:${Math.min(a.id, b.id)}:${Math.max(a.id, b.id)}`;
      if (seen.has(key)) return;
      seen.add(key);
      this.others.push({ kind: 'pair', key, type, sides: [a, b], keep: a.id });
      this.ask(1);
      this.fill();
    };
    try {
      for (const type of ['artist', 'album'] as const) {
        const [groups, ignored] = await Promise.all([getDuplicateGroups(types[type]), getIgnoredDuplicates(types[type])]);
        for (const pair of ignored) seen.add(`pair:${type}:${Math.min(pair.id_a, pair.id_b)}:${Math.max(pair.id_a, pair.id_b)}`);
        for (const group of groups) {
          const sides = group.candidates.map((c): Side => ({
            id: c.id,
            name: c.name,
            detail: [type === 'album' && c.artists.join(', '), count(c.track_count, 'track')].filter(Boolean).join(' · '),
          }));
          const keep = sides.find((s) => s.id === group.suggested_target_id) ?? sides[0];
          for (const side of sides) if (side !== keep) add(type, keep, side);
        }
      }
      if (await copies) {
        this.questions = this.found;
        write(QUESTIONS_KEY, this.found);
      }
    } catch {
      // The other cards don't depend on it; the next visit looks again.
    }
    this.scanning = false;
    this.fill();
  }

  // ── Dealing ────────────────────────────────────────────────────────────────
  /** A round opens with the big wins and a few pairs, then keeps to tracks. */
  private draw(place: number): Card | undefined {
    const { possible, no_match, blocked } = this.pools;
    const order = place < 5
      ? [this.batches, this.others, possible.cards, no_match.cards, blocked.cards]
      : place < 13
        ? [this.batches, possible.cards, this.others, no_match.cards, blocked.cards]
        : place < 18
          ? [no_match.cards, possible.cards, this.others, blocked.cards]
          : [blocked.cards, no_match.cards, possible.cards, this.others];
    for (const cards of order) {
      let card: Card | undefined;
      while ((card = cards.shift())) {
        if (!('track' in card) || !this.skips(card.track.id)) return card;
      }
    }
    return undefined;
  }

  private fill() {
    if (this.loading) return;
    const next = [...this.cards];
    while (next.length < AHEAD) {
      const card = this.draw((this.done.length + next.length) % ROUND);
      if (!card) break;
      this.prepare(card);
      next.push(card);
    }
    if (next.length !== this.cards.length) this.cards = next;
    const pools = Object.values(this.pools);
    this.drained = next.length === 0 && pools.every((pool) => pool.empty);
    for (const pool of pools) {
      if (pool.cards.length < 10 && !pool.empty) {
        void pool.load(this).then(() => { if (this.cards.length < AHEAD) this.fill(); }, () => {
          if (this.cards.length === 0) { this.error = "Couldn't load more."; this.openedAt = 0; }
        });
      }
    }
  }

  /** Fetches what a card shows while it is still under the stack. */
  private prepare(card: Card) {
    this.findBestPart(card);
    if (card.kind === 'pair') for (const side of card.sides) void this.describe(card.type, side.id);
    if (card.kind === 'blocked') {
      const { id } = card.track;
      if (!this.versions.has(id)) void this.findVersions(id);
      if (!this.originals.has(id)) void hasSample(originalAudio(id)).then((there) => this.originals.set(id, there));
    }
    if (card.kind === 'better' && card.offer.yours.track.cover) new Image().src = artwork(card.offer.yours.track.cover, 'large');
    if (card.kind === 'copies') void this.sharpen(card.sides.map((side) => side.track));
    const cover = card.kind === 'match' ? card.candidate.cover ?? card.track.cover : 'track' in card ? card.track.cover : null;
    if (cover) new Image().src = artwork(cover, 'large');
  }

  /** A copy with a tiny cover shows the other's, which is also what the song ends up with. */
  private async sharpen(tracks: PendingValidationDto[]) {
    const width = (src: string | null) => new Promise<number>((done) => {
      if (!src) return done(0);
      const img = new Image();
      img.onload = () => done(img.naturalWidth);
      img.onerror = () => done(0);
      img.src = artwork(src, 'large');
    });
    const [a, b] = await Promise.all(tracks.map((track) => width(track.cover)));
    const [small, sharp] = a < b ? [0, 1] : [1, 0];
    if (Math.min(a, b) < 300 && Math.max(a, b) > 0) {
      this.about.set(`track:${tracks[small].id}`, { art: tracks[sharp].cover, songs: [] });
    }
  }

  /** Two files of a song start at the same place, to compare them. */
  private findBestPart(card: Card) {
    const tracks = card.kind === 'copies' ? card.sides.map((s) => s.track) : card.kind === 'better' ? [card.offer.yours.track] : 'track' in card ? [card.track] : [];
    if (!tracks[0]?.file_path || this.bestParts.has(tracks[0].id)) return;
    const set = (start: number | Promise<number>) => { for (const track of tracks) this.bestParts.set(track.id, start); };
    set(getBestPart(tracks[0].id).catch(() => 0).then((start) => { set(start); return start; }));
  }

  private async describe(type: Kind, id: number) {
    const key = `${type}:${id}`;
    if (this.about.has(key)) return;
    this.about.set(key, { art: null, songs: [] });
    try {
      const [art, tracks] = await Promise.all(
        type === 'artist'
          ? [getArtist(id).then((a) => a.icon), getArtistTracks(id)]
          : [getAlbum(id).then((a) => a.cover), getAlbumTracks(id)],
      );
      this.about.set(key, {
        art: art ?? tracks.find((t) => t.cover)?.cover ?? null,
        songs: tracks.slice(0, 3).map((t) => t.title),
      });
    } catch {
      // The names alone still make the question answerable.
    }
  }

  private async findVersions(id: number) {
    try {
      const found = await getVersions(id);
      this.versions.set(id, found.toSorted((a, b) => b.score - a.score).filter(versionUrl).slice(0, VERSIONS));
      this.warm(id, 0);
    } catch {
      this.versions.set(id, 'failed');
    }
  }

  /** Has the server fetch a version, so that it plays right away. */
  private warm(id: number, at: number) {
    const found = this.versions.get(id);
    const url = Array.isArray(found) && found[at] ? versionUrl(found[at]) : null;
    if (url) void hasSample(versionAudio(url));
  }

  retryVersions(id: number) {
    this.versions.delete(id);
    void this.findVersions(id);
  }

  versionOf(card: Card & { kind: 'blocked' }): MatchCandidateDto | null | undefined {
    const found = this.versions.get(card.track.id);
    return found === undefined ? undefined : found === 'failed' ? null : found[card.at] ?? null;
  }

  // ── Answering ──────────────────────────────────────────────────────────────
  /** Changes which side of a pair stays. */
  keepSide(id: number) {
    const [top, ...rest] = this.cards;
    if (top?.kind === 'pair' || top?.kind === 'copies') this.cards = [{ ...top, keep: id }, ...rest];
  }

  /** Whether this answer means anything right now. */
  canSay(card: Card, answer: Answer): boolean {
    if (answer === 'remove') return 'track' in card || card.kind === 'copies' || card.kind === 'better';
    return answer === 'later' || card.kind !== 'blocked' || this.versionOf(card) !== undefined;
  }

  answer(answer: Answer) {
    const [card, ...rest] = this.cards;
    if (!card || this.done.length >= ROUND || !this.canSay(card, answer)) return;
    this.exit = answer;
    this.returning = null;
    if (card.kind === 'auto') {
      this.cards = rest;
      write(OFFERED_KEY, true);
      if (answer === 'yes') void this.approveFrom(card.from);
      this.fill();
      return;
    }
    this.started = null;
    // Without a version to download, keeping it means asking again another time.
    if (card.kind === 'blocked' && answer === 'yes' && !this.versionOf(card)) answer = 'later';

    // Another version of the same track is still the same question.
    if (card.kind === 'blocked' && answer === 'no') {
      const found = this.versions.get(card.track.id);
      if (Array.isArray(found) && card.at + 1 < found.length) {
        this.cards = [{ ...card, key: `track:${card.track.id}:${card.at + 1}`, at: card.at + 1 }, ...rest];
        this.warm(card.track.id, card.at + 1);
        return;
      }
    }

    this.cards = rest;
    const entry: Done = { card, answer, size: 1, held: true, ...this.effect(card, answer) };
    this.done = [...this.done, entry];
    const held = this.done.filter((d) => d.held);
    if (held.length > HELD) this.release(held[0]);
    this.offer(card, answer);
    this.fill();
  }

  /** Several certain matches in a row: the rest could go without asking. */
  private offer(card: Card, answer: Answer) {
    const certain = card.kind === 'match' && answer === 'yes' && card.candidate.score >= CERTAIN;
    this.streak = certain ? this.streak + 1 : 0;
    if (this.streak < STREAK || this.auto !== null || this.finished || read(OFFERED_KEY, false)) return;
    this.streak = 0;
    this.cards = [{ kind: 'auto', key: 'auto', from: CERTAIN }, ...this.cards];
  }

  /** Changes the limit on the offer. */
  setLimit(from: number) {
    const [top, ...rest] = this.cards;
    if (top?.kind === 'auto') this.cards = [{ ...top, from }, ...rest];
  }

  private async approveFrom(from: number) {
    // Your own answers first, so none of them is overruled.
    this.flush();
    await this.working;
    try {
      const { task_id, track_ids } = await setAutoApprove(from);
      this.auto = from;
      if (task_id === null) return;
      this.started = { count: track_ids.length, taskId: task_id };
      this.less('tracks', track_ids.length);
      for (const id of track_ids) this.answered.add(id);
      // The card being looked at stays; the ones under it make way.
      const [top, ...rest] = this.cards;
      this.cards = top ? [top, ...rest.filter((c) => !('track' in c) || !this.answered.has(c.track.id))] : [];
      this.fill();
    } catch {
      toasts.show({ id: 'auto', kind: 'error', text: "Couldn't turn on auto approve", detail: 'Nothing was changed.' });
    }
  }

  /** Counts something as dealt with; the result takes it back. */
  private settle(card: Card): () => void {
    if (!('track' in card)) return this.less('questions');
    const back = this.less('tracks');
    this.answered.add(card.track.id);
    return () => {
      back();
      this.answered.delete(card.track.id);
    };
  }

  /** The copies of a song that are still there. */
  copiesLeft(card: Card & { kind: 'copies' }): CopyDto[] {
    return card.song.filter((copy) => !this.answered.has(copy.track.id));
  }

  /** Every copy goes, so the other cards about this song go too. */
  private removeSong(card: Card & { kind: 'copies' }): Pick<Done, 'tally' | 'send' | 'undo'> & { size: number } {
    const copies = this.copiesLeft(card);
    const ids = copies.map((copy) => copy.track.id);
    const same = (c: Card) => c.kind === 'copies' && c.song === card.song;
    const dropped = [...this.cards, ...this.others].filter(same);
    this.cards = this.cards.filter((c) => !same(c));
    this.others = this.others.filter((c) => !same(c));
    const back = [
      this.less('tracks', copies.filter((copy) => !copy.in_library).length),
      this.less('questions', [card, ...dropped].filter((c) => c.kind === 'copies' && !c.sorts).length),
    ];
    for (const id of ids) this.answered.add(id);
    return {
      tally: 'removed',
      size: ids.length,
      undo: () => {
        for (const undo of back) undo();
        for (const id of ids) this.answered.delete(id);
        this.others.unshift(...dropped);
      },
      send: () => removeCopies([...new Set(ids.map((id) => this.root('track', id)))]),
    };
  }

  private effect(card: Exclude<Card, { kind: 'auto' }>, answer: Answer): Pick<Done, 'tally' | 'send' | 'undo'> & { size?: number } {
    if (answer === 'later') {
      if (!('track' in card)) return { tally: 'for later' };
      const { id } = card.track;
      const note = () => { write(LATER_KEY, [...this.later]); this.aside = this.later.size; };
      this.later.add(id);
      note();
      return { tally: 'for later', undo: () => { this.later.delete(id); note(); } };
    }
    if (answer === 'remove' && 'track' in card) {
      return { tally: 'removed', undo: this.settle(card), send: () => removeCopies([card.track.id]) };
    }
    if (answer === 'remove' && card.kind === 'copies') return this.removeSong(card);
    if (card.kind === 'better') {
      const { id } = card.offer.yours.track;
      if (answer === 'remove') return { tally: 'removed', undo: this.settle(card), send: () => removeCopies([id]) };
      return {
        tally: answer === 'yes' ? 'improved' : 'left as is',
        undo: this.settle(card),
        send: () => answerBetterVersion(id, answer === 'yes'),
      };
    }
    const yes = answer === 'yes';
    switch (card.kind) {
      case 'match':
        return { tally: 'added', undo: this.settle(card), send: () => this.approve(card.track.id, yes ? patchFrom(card.candidate) : {}) };
      case 'keep':
        return {
          tally: yes ? 'added' : 'removed',
          undo: this.settle(card),
          send: () => (yes ? this.approve(card.track.id, {}) : removeCopies([card.track.id])),
        };
      case 'blocked': {
        const version = this.versionOf(card);
        const url = version && versionUrl(version);
        return {
          tally: yes ? 'added' : 'removed',
          undo: this.settle(card),
          send: () => (yes && url ? this.approve(card.track.id, { provider_url: url }) : removeCopies([card.track.id])),
        };
      }
      case 'pair': {
        const [a, b] = card.sides;
        const gone = card.keep === a.id ? b.id : a.id;
        return {
          tally: yes ? 'merged' : 'kept apart',
          undo: this.settle(card),
          send: () => (yes ? this.merge(card.type, gone, card.keep) : ignoreDuplicatePair(types[card.type], a.id, b.id)),
        };
      }
      case 'copies': {
        const [a, b] = card.sides.map((side) => side.track.id);
        const gone = card.keep === a ? b : a;
        // Kept both: each still gets its own question.
        const back = !card.sorts ? this.less('questions') : yes ? this.less('tracks') : () => {};
        if (yes) this.answered.add(gone);
        return {
          tally: yes ? 'merged' : 'kept apart',
          undo: () => { back(); this.answered.delete(gone); },
          send: async () => {
            if (!yes) return ignoreDuplicatePair('tracks', a, b);
            const [keep, remove] = [this.root('track', card.keep), this.root('track', gone)];
            if (keep === remove) return;
            const kept = await keepCopy(keep, remove);
            // While it waits, the outbox keeps track of which entry stays.
            if (kept) this.merged.set(`track:${kept.id === keep ? remove : keep}`, kept.id);
          },
        };
      }
      case 'rename':
        return {
          tally: yes ? 'renamed' : 'left as is',
          undo: this.settle(card),
          send: () => (yes ? applyRemoteAuditName(card.audit.id) : dismissRemoteAuditResult(card.audit.id)),
        };
      case 'empty': {
        const before = read(EMPTY_KEY, 0);
        const back = this.settle(card);
        write(EMPTY_KEY, yes ? 0 : card.items.length);
        return {
          tally: yes ? 'removed' : 'left as is',
          size: yes ? card.items.length : 1,
          undo: () => { back(); write(EMPTY_KEY, before); },
          send: yes ? async () => { await cleanupOrphans(); } : undefined,
        };
      }
      case 'sure': {
        // "No" only means one by one: they are still in the stack.
        if (!yes) return { tally: 'left as is' };
        const ids = card.items.map((i) => i.track.id);
        const waiting = this.cards;
        const back = this.less('tracks', ids.length);
        for (const id of ids) this.answered.add(id);
        const dropped = waiting.filter((c) => 'track' in c && this.answered.has(c.track.id));
        this.cards = waiting.filter((c) => !dropped.includes(c));
        return {
          tally: 'added',
          size: ids.length,
          undo: () => {
            back();
            for (const id of ids) this.answered.delete(id);
            this.pools.possible.cards.unshift(...dropped);
          },
          send: async () => { await approveSureMatches(ids); },
        };
      }
    }
  }

  undo() {
    const last = this.done.at(-1);
    if (!last?.held) return;
    last.undo?.();
    this.returning = last.answer;
    this.done = this.done.slice(0, -1);
    this.streak = 0;
    this.cards = [last.card, ...this.cards.filter((c) => c.kind !== 'auto')];
  }

  /** The top card was dealt with somewhere else: the edit window. */
  drop(tally: 'added' | 'removed') {
    const [card, ...rest] = this.cards;
    if (!card || !('track' in card)) return;
    this.settle(card);
    const answer = tally === 'added' ? 'yes' : 'no';
    this.exit = answer;
    this.returning = null;
    this.cards = rest;
    this.done = [...this.done, { card, answer, tally, size: 1, held: false }];
    this.fill();
    this.onSaved();
  }

  nextRound() {
    this.flush();
    this.done = [];
    this.fill();
  }

  // ── Sending ────────────────────────────────────────────────────────────────
  private async approve(id: number, patch: PatchValidationBody) {
    await approveValidation(id, patch);
  }

  private root(type: Kind | 'track', id: number): number {
    const into = this.merged.get(`${type}:${id}`);
    return into === undefined ? id : this.root(type, into);
  }

  /** Merges run one after another, so either side may have moved by now. */
  private async merge(type: Kind, from: number, to: number) {
    const [gone, keep] = [this.root(type, from), this.root(type, to)];
    if (gone === keep) return;
    await mergeLater(types[type], [gone], keep);
    this.merged.set(`${type}:${gone}`, keep);
  }

  /** Sends everything that could still be undone. */
  flush() {
    for (const entry of this.done) if (entry.held) this.release(entry);
  }

  /** The tab is closing: there is no time to take turns. */
  flushNow() {
    this.flush();
    for (const run of this.queue.splice(0)) void run();
  }

  private async work() {
    let run: (() => Promise<void>) | undefined;
    while ((run = this.queue.shift())) await run();
    this.working = null;
  }

  private release(entry: Done) {
    entry.held = false;
    this.done = [...this.done];
    const { send, card } = entry;
    if (!send) return;
    this.sending += 1;
    const run = async () => {
      try {
        await send();
        this.onSaved();
      } catch (e: unknown) {
        entry.undo?.();
        toasts.show({ id: 'answer', kind: 'error', text: failure(`save your answer for ${nameOf(card)}`, e, false), detail: "It's back in the stack." });
        this.done = this.done.filter((d) => d !== entry);
        // Never swap the card someone is looking at.
        this.cards = this.cards.length > 0 ? [this.cards[0], card, ...this.cards.slice(1)] : [card];
      } finally {
        this.sending -= 1;
      }
    };
    // A download takes long, and nothing else depends on it.
    if (card.kind === 'blocked') return void run();
    this.queue.push(run);
    this.working ??= this.work();
  }
}

export function nameOf(card: Card): string {
  switch (card.kind) {
    case 'match':
    case 'keep':
    case 'blocked': return `“${card.track.title}”`;
    case 'pair': return `“${card.sides[0].name}” and “${card.sides[1].name}”`;
    case 'copies': return `“${card.sides[0].track.title}”`;
    case 'better': return `“${card.offer.yours.track.title}”`;
    case 'rename': return `“${card.audit.local_name}”`;
    case 'sure': return 'the sure matches';
    case 'empty': return 'the empty artists and albums';
    case 'auto': return 'auto approve';
  }
}

export const deck = new Deck();
