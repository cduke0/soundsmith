import { useEffect, useState, useSyncExternalStore } from 'react';
import { playingId, progress, watch } from '../lib/player';

export const usePlaying = () => useSyncExternalStore(watch, playingId);

/** How far a sound is, 0 to 1, or null when it is not the one playing. */
export function usePlayhead(id: string): number | null {
  const on = usePlaying() === id;
  const [at, setAt] = useState<number | null>(null);
  useEffect(() => {
    if (!on) return setAt(null);
    let frame = requestAnimationFrame(function tick() {
      setAt(progress());
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  }, [on]);
  return at;
}

/** Remembers a small choice between visits. */
export function useKept<T>(key: string, start: T): [T, (v: T) => void] {
  const [value, set] = useState<T>(() => {
    try {
      const text = localStorage.getItem(key);
      return text ? (JSON.parse(text) as T) : start;
    } catch {
      return start;
    }
  });
  return [value, (v) => {
    set(v);
    try {
      localStorage.setItem(key, JSON.stringify(v));
    } catch {
      // It is only a convenience.
    }
  }];
}
