// Installing the app as a PWA: the browser's install prompt, or the Safari steps on iOS.

// `beforeinstallprompt` isn't in the DOM lib; minimal shape for what we use.
interface BeforeInstallPromptEvent extends Event {
  prompt: () => Promise<void>;
  userChoice: Promise<{ outcome: string }>;
}

const DISMISSED_KEY = 'soundome:install-dismissed';

function readDismissed(): boolean {
  try {
    return localStorage.getItem(DISMISSED_KEY) === '1';
  } catch {
    return false;
  }
}

function isStandalone(): boolean {
  // navigator.standalone is iOS-only and not in the TS lib.
  const nav = navigator as Navigator & { standalone?: boolean };
  return window.matchMedia?.('(display-mode: standalone)').matches === true || nav.standalone === true;
}

export const install = $state<{
  deferred: BeforeInstallPromptEvent | null;
  installed: boolean;
  ios: boolean;
  iosHint: boolean;
  /** Only hides the sidebar button; Help always offers installing. */
  dismissed: boolean;
}>({
  deferred: null,
  installed: isStandalone(),
  ios: !isStandalone() && /iphone|ipad|ipod/i.test(navigator.userAgent),
  iosHint: false,
  dismissed: readDismissed(),
});

/** Whether the app can be installed from here. */
export const canInstall = (): boolean => !install.installed && (install.deferred !== null || install.ios);

if (!install.installed) {
  window.addEventListener('beforeinstallprompt', (e) => {
    e.preventDefault();
    install.deferred = e as BeforeInstallPromptEvent;
  });
  window.addEventListener('appinstalled', () => {
    install.installed = true;
    install.deferred = null;
  });
}

export async function startInstall(): Promise<void> {
  if (install.deferred) {
    const prompt = install.deferred;
    await prompt.prompt();
    try {
      await prompt.userChoice;
    } catch {
      /* dismissed */
    }
    install.deferred = null;
  } else if (install.ios) {
    install.iosHint = !install.iosHint;
  }
}

export function dismissInstall(): void {
  install.dismissed = true;
  try {
    localStorage.setItem(DISMISSED_KEY, '1');
  } catch {
    // Dismissal then lasts until the next visit.
  }
}
