// Short messages over the page. One with an id replaces the one before it.

export interface Toast {
  id: string;
  kind: 'offline' | 'success' | 'error';
  text: string;
  detail?: string;
  /** What is left of it after a while, when it stays. */
  short?: string;
  shrunk?: boolean;
}

const SHOWN_MS = 5_000;

class Toasts {
  list: Toast[] = $state.raw([]);
  private timers = new Map<string, ReturnType<typeof setTimeout>>();

  /** `stays` until it is dismissed or replaced; the others leave by themselves. One
   *  with a `short` text shrinks to that instead, and stays small when it changes. */
  show(toast: Toast, stays = false) {
    clearTimeout(this.timers.get(toast.id));
    this.timers.delete(toast.id);
    const before = this.list.find((t) => t.id === toast.id);
    if (toast.short && before?.shrunk) toast = { ...toast, shrunk: true };
    this.list = before
      ? this.list.map((t) => (t.id === toast.id ? toast : t))
      : [...this.list, toast];
    if (!stays) this.timers.set(toast.id, setTimeout(() => this.dismiss(toast.id), SHOWN_MS));
    else if (toast.short && !toast.shrunk) this.timers.set(toast.id, setTimeout(() => this.shrink(toast.id), SHOWN_MS));
  }

  shrink(id: string) {
    this.list = this.list.map((t) => (t.id === id ? { ...t, shrunk: true } : t));
  }

  dismiss(id: string) {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.list = this.list.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();
