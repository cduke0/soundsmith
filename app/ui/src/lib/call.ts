// How the screens reach the backend: through Tauri in the app, or through
// `tools/dev-bridge` when the page is open in a normal browser.

import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Commands } from './api';

export const inApp = isTauri();
const BRIDGE = 'http://127.0.0.1:7878';

export class CallError extends Error {
  code: string | null;
  constructor(message: string, code: string | null = null) {
    super(message);
    this.code = code;
  }
}

function asError(e: unknown): CallError {
  if (e instanceof CallError) return e;
  const from = typeof e === 'string' ? tryJson(e) : e;
  const { message, code } = (from ?? {}) as { message?: string; code?: string | null };
  const text = message ?? String(e);
  return new CallError(text.charAt(0).toUpperCase() + text.slice(1), code ?? null);
}

function tryJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return { message: text };
  }
}

export async function call<C extends keyof Commands>(command: C, ...rest: {} extends Commands[C][0] ? [] : [Commands[C][0]]): Promise<Commands[C][1]> {
  const args = rest[0] ?? {};
  try {
    if (inApp) return await invoke<Commands[C][1]>('call', { command, args });
    const reply = await fetch(`${BRIDGE}/call/${command}`, { method: 'POST', body: JSON.stringify(args) });
    if (!reply.ok) throw asError(await reply.text());
    if (!reply.headers.get('content-type')?.startsWith('application/json')) return (await reply.arrayBuffer()) as Commands[C][1];
    return (await reply.json()) as Commands[C][1];
  } catch (e) {
    if (e instanceof TypeError && !inApp) throw new CallError('The development bridge is not running. Start it with: cargo run -p dev-bridge');
    throw asError(e);
  }
}
