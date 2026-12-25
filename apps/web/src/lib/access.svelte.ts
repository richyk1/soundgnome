// Account and session state when the app sits behind Cloudflare Access.
// Everywhere else (local network, development) the probe finds nothing and the
// account UI stays hidden.

export interface Account {
  email: string;
  /** Login method Access reports, e.g. `google`, `passkeys`, `onetimepin`. */
  method: string | null;
}

const PROBE = '/cdn-cgi/access/get-identity';
const RELOADED_AT = 'soundome:access-reload';

export const MANAGE_PASSKEYS_URL = '/cdn-cgi/access/passkeys/manage';

export const access: { account: Account | null; signedOut: boolean } = $state({
  account: null,
  signedOut: false,
});

export function signOut(): void {
  window.location.assign(`/cdn-cgi/access/logout?returnTo=${encodeURIComponent(window.location.origin)}`);
}

/** Load the app from the network, which makes Access show its login page. */
export function signIn(): void {
  window.location.reload();
}

/** Refresh the account, and go to the login page once the session has ended. */
export async function checkAccess(): Promise<void> {
  let res: Response;
  try {
    res = await fetch(PROBE, { cache: 'no-store' });
  } catch {
    return; // Offline: says nothing about the session.
  }

  const body = await res.json().catch(() => null);
  if (res.ok && typeof body?.email === 'string') {
    access.account = { email: body.email, method: body.idp?.type ?? null };
    access.signedOut = false;
    return;
  }

  // Access answers 400 `{"err": "no app token set"}` without a session. A 404 or
  // an HTML page means Access is not in front of the app at all.
  const sessionEnded = [400, 401, 403].includes(res.status) && typeof body?.err === 'string';
  if (!sessionEnded) return;

  access.account = null;
  access.signedOut = true;

  // Reload once. If that brings the app back instead of the login page, stop
  // and leave the sign-in button to the user.
  const last = Number(sessionStorage.getItem(RELOADED_AT) ?? 0);
  if (Date.now() - last < 60_000) return;
  sessionStorage.setItem(RELOADED_AT, String(Date.now()));
  signIn();
}
