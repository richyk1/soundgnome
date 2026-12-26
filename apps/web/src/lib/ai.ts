// AI connection settings (see apps/server/src/routes/ai.rs).

export type AiProvider = 'openrouter' | 'custom' | 'ollama';

export interface AiStatusDto {
  /** Where the connection comes from: this page, the server configuration, or nowhere. */
  source: 'app' | 'server' | 'none';
  enabled: boolean;
  provider: AiProvider | null;
  base_url: string | null;
  model: string | null;
  default_model: string;
  has_key: boolean;
  key_hint: string | null;
  clean_soundcloud: boolean;
  clean_unmatched: boolean;
  has_server_config: boolean;
  last_error: string | null;
}

export interface AiConnection {
  provider: AiProvider;
  /** Leave out to keep the saved key. */
  api_key?: string;
  base_url?: string;
  model?: string;
}

export interface AiModelDto {
  id: string;
  name: string | null;
  /** When the provider added it, in Unix seconds. */
  created: number | null;
  /** US dollars per million tokens. */
  input_price: number | null;
  output_price: number | null;
}

export interface AiUsageDto {
  usage_monthly: number;
  limit_remaining: number | null;
}

/** Prices run from under a cent to tens of dollars; a third decimal shows only when it counts. */
export function modelPrice(value: number): string {
  return `$${value >= 0.1 ? value.toFixed(2) : value.toFixed(3).replace(/0$/, '')}`;
}

async function request<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  const res = await fetch(`/api/ai${path}`, {
    method,
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ message: res.statusText }));
    throw new Error(err.message ?? res.statusText);
  }
  return res.json();
}

export const getAiStatus = () => request<AiStatusDto>('');
export const saveAiConnection = (connection: AiConnection) =>
  request<AiStatusDto>('', 'PUT', connection);
export const updateAiOptions = (
  options: Partial<Pick<AiStatusDto, 'enabled' | 'clean_soundcloud' | 'clean_unmatched'>>,
) => request<AiStatusDto>('', 'PATCH', options);
export const removeAiConnection = () => request<AiStatusDto>('', 'DELETE');
export const listAiModels = (connection: AiConnection) =>
  request<AiModelDto[]>('/models', 'POST', connection);
export const getAiUsage = () => request<AiUsageDto | null>('/usage');

// ── OpenRouter sign-in ───────────────────────────────────────────────────────

const RETURN_PARAM = 'ai';

/** Whether this page load is OpenRouter sending the user back. */
export function returningFromOpenRouter(): boolean {
  return new URLSearchParams(location.search).get(RETURN_PARAM) === 'openrouter';
}

export interface OpenRouterLogin {
  url: string;
  state: string;
}

export interface OpenRouterResult {
  status: AiStatusDto;
  warning: string | null;
}

/** OpenRouter only documents returning to https addresses and localhost. From any
 *  other address, such as a LAN name, it shows a code to paste instead: this then
 *  resolves to the login to finish with `exchangeOpenRouterCode`. */
export async function connectOpenRouter(): Promise<OpenRouterLogin | null> {
  const canReturn = location.protocol === 'https:' || location.hostname === 'localhost';
  const login = await request<OpenRouterLogin>('/openrouter/start', 'POST', {
    callback_url: canReturn ? `${location.origin}/?${RETURN_PARAM}=openrouter` : undefined,
    label: document.title,
  });
  if (!canReturn) return login;
  location.assign(login.url);
  return null;
}

export const exchangeOpenRouterCode = (code: string, state: string) =>
  request<OpenRouterResult>('/openrouter/finish', 'POST', { code, state });

/** Finish a sign-in this page load returned from. `null` when there is none, or
 *  when the user declined. The code works once, so it leaves the address first. */
export async function finishOpenRouter(): Promise<OpenRouterResult | null> {
  if (!returningFromOpenRouter()) return null;
  const params = new URLSearchParams(location.search);
  const code = params.get('code');
  const state = params.get('state');
  history.replaceState(null, '', location.pathname + location.hash);
  if (!code || !state) return null;
  return exchangeOpenRouterCode(code, state);
}
