// In-app parametric equalizer built on the Web Audio API — the same technique
// browser EQ extensions (e.g. Ears) use: the <audio> element is routed through a
// chain of BiquadFilters, one per band, plus a preamp gain.
//
// Each band is fully parametric (frequency + gain + Q), which is what lets a
// calibrated device-correction curve (e.g. AirPods Pro 2, exported from Ears) be
// reproduced faithfully rather than approximated onto fixed graphic bands.
//
// The graph is built when EQ or normalization is enabled. iOS playback bypasses
// this class entirely to retain native background audio; its UI makes that
// processing limitation explicit. Routing requires same-origin/CORS-enabled
// media — library files (`/api/tracks/<id>/audio`) are same-origin.

export interface Band {
  /** Defaults to 'peaking'. */
  type?: 'peaking' | 'lowshelf' | 'highshelf';
  freq: number;
  /** dB */
  gain: number;
  /** Peaking only: Web Audio shelves have a fixed slope (Q = 0.707). */
  q: number;
}

/** Fixed layout for the manual graphic EQ (Custom mode). */
export const GRAPHIC_FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;
export const GRAPHIC_Q = 1.0;
export const EQ_MIN_DB = -12;
export const EQ_MAX_DB = 12;

/** Manual graphic presets: name -> per-band gain (dB), aligned to GRAPHIC_FREQS. */
export const GRAPHIC_PRESETS: Record<string, number[]> = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  'Bass boost': [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
  'Treble boost': [0, 0, 0, 0, 0, 1, 2, 4, 5, 6],
  Vocal: [-2, -1, 0, 2, 4, 4, 3, 1, 0, -1],
  Loudness: [5, 4, 2, 0, -1, 0, 1, 3, 4, 5],
  Podcast: [-4, -3, 0, 2, 3, 3, 2, 1, -1, -3],
};

/** oratory1990's AirPods Max correction to the Harman target, original earpads
 *  (via OPRA, CC BY-SA 4.0). Its 105 Hz low shelf is the bass-to-taste control. */
const AIRPODS_MAX: Band[] = [
  { freq: 17, gain: -2.8, q: 0.8 },
  { freq: 210, gain: -1.5, q: 1.5 },
  { freq: 1200, gain: -2.4, q: 1.4 },
  { type: 'highshelf', freq: 1300, gain: 4.5, q: Math.SQRT1_2 },
  { freq: 2900, gain: -0.8, q: 5 },
  { freq: 4920, gain: -2.5, q: 6 },
  { freq: 6300, gain: -1, q: 6 },
  { freq: 8450, gain: -2, q: 7 },
  { type: 'highshelf', freq: 11000, gain: -9, q: Math.SQRT1_2 },
];

/**
 * Calibrated device-correction curves (parametric), applied verbatim. AirPods
 * Pro 2 is the curve from the Ears preset export (oratory1990-style correction).
 */
export const DEVICE_PRESETS: Record<string, Band[]> = {
  'AirPods Pro 2': [
    { freq: 24, gain: -0.76, q: 1.165 },
    { freq: 62, gain: 2.11, q: 1.042 },
    { freq: 84, gain: 1.28, q: 1.348 },
    { freq: 428, gain: -1.6, q: 1.796 },
    { freq: 3781, gain: 6.49, q: 0.4 },
    { freq: 6268, gain: -2.28, q: 3.972 },
    { freq: 7202, gain: -3.1, q: 3.008 },
    { freq: 9965, gain: 5.36, q: 1.292 },
    { freq: 16000, gain: 2.59, q: 0.917 },
    { freq: 16000, gain: 2.06, q: 1.737 },
  ],
  'AirPods Max': AIRPODS_MAX,
  'AirPods Max + bass': [
    { type: 'lowshelf', freq: 105, gain: 3, q: Math.SQRT1_2 },
    ...AIRPODS_MAX,
  ],
};

/** Preamp (dB) a device curve needs so its boosts cannot clip. */
const DEVICE_PREAMP: Record<string, number> = {
  'AirPods Max': -4,
  'AirPods Max + bass': -4,
};

/** Preamp after switching presets: a curve's own preamp comes and goes with it;
 *  one the user set by hand stays. */
export function preampFor(state: EqState, next: PresetName): number {
  const own = DEVICE_PREAMP[next];
  if (own !== undefined) return own;
  return state.preamp === DEVICE_PREAMP[state.preset] ? 0 : state.preamp;
}

/** 'custom' = manual graphic sliders; otherwise a preset name. */
export type PresetName = 'custom' | string;

export interface EqState {
  enabled: boolean;
  /** dB makeup gain applied before the bands. */
  preamp: number;
  preset: PresetName;
  /** Graphic-band gains (dB), used when preset is 'custom' or a graphic preset. */
  gains: number[];
}

const STORAGE_KEY = 'soundome:eq:v2';

export function flatGains(): number[] {
  return GRAPHIC_FREQS.map(() => 0);
}

export function defaultEqState(): EqState {
  return { enabled: false, preamp: 0, preset: 'custom', gains: flatGains() };
}

export function isDevicePreset(preset: PresetName): boolean {
  return preset !== 'custom' && preset in DEVICE_PRESETS;
}

/** The parametric bands currently in effect for a state. */
export function activeBands(state: EqState): Band[] {
  const device = DEVICE_PRESETS[state.preset];
  if (device) return device;
  return GRAPHIC_FREQS.map((freq, i) => ({
    freq,
    gain: clampDb(state.gains[i] ?? 0),
    q: GRAPHIC_Q,
  }));
}

export function loadEqState(): EqState {
  if (typeof localStorage === 'undefined') return defaultEqState();
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaultEqState();
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null) return defaultEqState();

    const enabled = 'enabled' in parsed && !!parsed.enabled;
    const preamp = 'preamp' in parsed ? clampDb(Number(parsed.preamp) || 0) : 0;
    const presetRaw =
      'preset' in parsed && typeof parsed.preset === 'string' ? parsed.preset : 'custom';
    const preset =
      presetRaw === 'custom' || presetRaw in GRAPHIC_PRESETS || presetRaw in DEVICE_PRESETS
        ? presetRaw
        : 'custom';
    const gainsRaw = 'gains' in parsed && Array.isArray(parsed.gains) ? parsed.gains : [];
    return {
      enabled,
      preamp,
      preset,
      gains: GRAPHIC_FREQS.map((_, i) => clampDb(Number(gainsRaw[i]) || 0)),
    };
  } catch {
    return defaultEqState();
  }
}

export function saveEqState(state: EqState): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    /* storage unavailable — non-fatal */
  }
}

export function clampDb(db: number): number {
  if (!Number.isFinite(db)) return 0;
  return Math.max(EQ_MIN_DB, Math.min(EQ_MAX_DB, db));
}

function dbToGain(db: number): number {
  return Math.pow(10, db / 20);
}

// ── Frequency-response curve (display; independent of the live graph) ─────────

/** Magnitude (dB) of a single RBJ biquad (what Web Audio uses) at frequency `f`. */
function bandMagDb(f: number, band: Band, fs: number): number {
  if (band.gain === 0) return 0;
  const A = Math.pow(10, band.gain / 40);
  const w0 = (2 * Math.PI * band.freq) / fs;
  const cw0 = Math.cos(w0);
  let b0: number, b1: number, b2: number, a0: number, a1: number, a2: number;
  if (band.type === 'lowshelf' || band.type === 'highshelf') {
    // The high shelf is the low shelf mirrored: the cosine terms change sign.
    const m = band.type === 'lowshelf' ? 1 : -1;
    const c = m * cw0;
    const slope = Math.sqrt(2 * A) * Math.sin(w0);
    b0 = A * (A + 1 - (A - 1) * c + slope);
    b1 = 2 * m * A * (A - 1 - (A + 1) * c);
    b2 = A * (A + 1 - (A - 1) * c - slope);
    a0 = A + 1 + (A - 1) * c + slope;
    a1 = -2 * m * (A - 1 + (A + 1) * c);
    a2 = A + 1 + (A - 1) * c - slope;
  } else {
    const alpha = Math.sin(w0) / (2 * band.q);
    b0 = 1 + alpha * A;
    b1 = -2 * cw0;
    b2 = 1 - alpha * A;
    a0 = 1 + alpha / A;
    a1 = -2 * cw0;
    a2 = 1 - alpha / A;
  }
  const w = (2 * Math.PI * f) / fs;
  const cw = Math.cos(w);
  const c2w = Math.cos(2 * w);
  const num = b0 * b0 + b1 * b1 + b2 * b2 + 2 * (b0 * b1 + b1 * b2) * cw + 2 * b0 * b2 * c2w;
  const den = a0 * a0 + a1 * a1 + a2 * a2 + 2 * (a0 * a1 + a1 * a2) * cw + 2 * a0 * a2 * c2w;
  return 10 * Math.log10(num / den);
}

/** Combined response (dB) of the bands + preamp at each frequency in `freqs`. */
export function responseCurveDb(
  bands: Band[],
  freqs: number[],
  preampDb = 0,
  fs = 44100,
): number[] {
  return freqs.map(
    (f) => preampDb + bands.reduce((sum, b) => sum + bandMagDb(f, b, fs), 0),
  );
}

/** Log-spaced frequency samples from 20 Hz to 20 kHz for the curve. */
export function curveFreqs(points = 96): number[] {
  const lo = Math.log10(20);
  const hi = Math.log10(20000);
  return Array.from({ length: points }, (_, i) => Math.pow(10, lo + ((hi - lo) * i) / (points - 1)));
}

/**
 * Owns the Web Audio graph. Built once (lazily) from the shared <audio> element;
 * `createMediaElementSource` can only be called once per element. The filter
 * segment is rebuilt when the band topology (types/frequencies/Qs) changes; gain-only
 * changes update the existing nodes in place (no clicks while dragging a slider).
 */
export class Equalizer {
  private ctx: AudioContext | null = null;
  private source: MediaElementAudioSourceNode | null = null;
  private preampNode: GainNode | null = null;
  private normNode: GainNode | null = null;
  private limiter: DynamicsCompressorNode | null = null;
  private filters: BiquadFilterNode[] = [];
  private sig: string | null = null;
  private built = false;

  get isBuilt(): boolean {
    return this.built;
  }

  attach(el: HTMLAudioElement, state: EqState): void {
    if (this.built) return;
    // Safari exposes the constructor under a legacy prefix the DOM lib doesn't declare.
    const win: { AudioContext?: typeof AudioContext; webkitAudioContext?: typeof AudioContext } =
      window;
    const Ctor = win.AudioContext ?? win.webkitAudioContext;
    if (!Ctor) return;

    el.crossOrigin = 'anonymous';
    this.ctx = new Ctor();
    this.source = this.ctx.createMediaElementSource(el);
    this.normNode = this.ctx.createGain();
    this.preampNode = this.ctx.createGain();
    // Safety limiter so boosting a quiet track can never clip; effectively
    // transparent on already-loud (attenuated) tracks since it only acts near 0 dBFS.
    this.limiter = this.ctx.createDynamicsCompressor();
    this.limiter.threshold.value = -1;
    this.limiter.knee.value = 0;
    this.limiter.ratio.value = 20;
    this.limiter.attack.value = 0.003;
    this.limiter.release.value = 0.25;
    this.source.connect(this.normNode);
    this.normNode.connect(this.preampNode);
    this.limiter.connect(this.ctx.destination);
    this.built = true;
    this.apply(state);
  }

  /** AudioContexts start suspended; resume after a user gesture (play/click). */
  async resume(): Promise<void> {
    if (this.ctx && this.ctx.state !== 'running' && this.ctx.state !== 'closed') {
      await this.ctx.resume();
    }
  }

  /** Push the full state onto the graph. Disabled === no bands (transparent). */
  apply(state: EqState): void {
    if (!this.built || !this.ctx || !this.preampNode) return;
    const bands = state.enabled ? activeBands(state) : [];
    this.preampNode.gain.value = state.enabled ? dbToGain(clampDb(state.preamp)) : 1;

    const sig = bands.map((b) => `${b.type}:${b.freq}:${b.q}`).join(',');
    if (sig === this.sig) {
      // Same topology — just update gains (smooth, no reconnection clicks).
      bands.forEach((b, i) => {
        if (this.filters[i]) this.filters[i].gain.value = b.gain;
      });
      return;
    }

    // Topology changed — rebuild the filter segment: preamp -> f0 -> ... -> dest.
    this.preampNode.disconnect();
    this.filters.forEach((f) => f.disconnect());
    this.filters = bands.map((b) => {
      const filter = this.ctx!.createBiquadFilter();
      filter.type = b.type ?? 'peaking';
      filter.frequency.value = b.freq;
      filter.Q.value = b.q;
      filter.gain.value = b.gain;
      return filter;
    });
    let node: AudioNode = this.preampNode;
    for (const filter of this.filters) {
      node.connect(filter);
      node = filter;
    }
    node.connect(this.limiter!);
    this.sig = sig;
  }

  /** Per-track normalization gain in dB (0 = unity). Applied ahead of the EQ, so
   *  it works whether or not the equalizer bands are enabled. */
  setNormalization(gainDb: number): void {
    if (this.normNode) this.normNode.gain.value = dbToGain(gainDb);
  }

  async destroy(): Promise<void> {
    this.source?.disconnect();
    this.normNode?.disconnect();
    this.preampNode?.disconnect();
    this.filters.forEach((filter) => filter.disconnect());
    this.limiter?.disconnect();
    if (this.ctx && this.ctx.state !== 'closed') await this.ctx.close();
  }
}
