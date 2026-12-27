// Waveforms, asked for once and a few at a time so a long list cannot hold up a click.

import { useEffect, useState } from 'react';
import type { Outline, Source } from './api';
import { cache, useFresh } from './caches';
import { call } from './call';

const AT_ONCE = 5;
let active = 0;
const waiting: (() => void)[] = [];

function queued<T>(work: () => Promise<T>): Promise<T> {
  return new Promise((done, fail) => {
    waiting.push(() => {
      active++;
      work().then(done, fail).finally(() => {
        active--;
        waiting.shift()?.();
      });
    });
    if (active < AT_ONCE) waiting.shift()?.();
  });
}

const known = cache<Promise<Outline>>();
const MOST = 1500;

function cached(key: string, get: () => Promise<Outline>): Promise<Outline> {
  let have = known.get(key);
  if (!have) {
    have = queued(get);
    known.set(key, have);
    have.catch(() => known.get(key) === have && known.delete(key));
    if (known.size > MOST) known.delete(known.keys().next().value!);
  }
  return have;
}

export const outlineOf = (source: Source, slices: number, from?: number, to?: number) =>
  cached(`${JSON.stringify(source)}|${slices}|${from}|${to}`, () => call('outline', { source, slices, from, to }));
export const originalOutline = (target: string, slices: number) => cached(`original|${target}|${slices}`, () => call('original_outline', { target, slices }));

type State = { outline: Outline | null; error: string | null };
const EMPTY: State = { outline: null, error: null };

/** The last outline stays up until the next one is ready, so nothing blinks. */
export function useOutline(key: string | null, get: () => Promise<Outline>, wait = 0): State {
  const [state, set] = useState<State>(EMPTY);
  const fresh = useFresh();
  useEffect(() => {
    if (key === null) return set(EMPTY);
    let current = true;
    const timer = setTimeout(() => {
      get().then(
        (outline) => current && set((s) => (s.outline === outline && !s.error ? s : { outline, error: null })),
        (e: Error) => current && set({ outline: null, error: e.message }),
      );
    }, wait);
    return () => {
      current = false;
      clearTimeout(timer);
    };
    // `get` changes on every render; `key` says when it means something else.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, fresh]);
  return state;
}
