// The scene behind the Range. It is read from the player's own game, so it can
// be missing; the page then shows the sound alone.

import { useEffect, useRef, useState, type RefObject } from 'react';
import type { GunInfo, Place } from '../../lib/api';
import type { Shooter } from './gunfire';
import { Loading, stepsTo } from './loading';
import type { Show } from './scene/show';

export type Shown = 'loading' | 'yes' | 'no';

/** There is one scene, so there is one of these. */
export const loading = new Loading();
/** A gun that is there sooner than this needs no word about it, in ms. */
const QUICK = 300;

let code: typeof import('./scene/show') | null = null;

export function useScene(host: RefObject<HTMLElement | null>, shooter: RefObject<Shooter | null>, gun: GunInfo, place: Place, stamp: string) {
  const show = useRef<Show | null>(null);
  const [state, setState] = useState<Shown>('loading');
  /** Whether the last gun is still shown because the next one is on its way. */
  const [waiting, setWaiting] = useState(false);
  const [ready, setReady] = useState(false);
  // Before the first picture of the page, so that the bar is on it.
  useState(() => {
    if (!code?.isKept() && !loading.busy) loading.begin(stepsTo(place === 'indoor' ? 'bunker' : 'docks', true));
  });

  useEffect(() => {
    let current = true;
    // The scene is large, so it is only fetched by those who come here.
    void import('./scene/show').then(async (module) => {
      code = module;
      const s = await module.showing(loading);
      if (!current) return;
      s.onLost = () => {
        module.drop(s);
        show.current = null;
        if (shooter.current) shooter.current.watcher = null;
        setState('no');
      };
      s.enter(host.current!);
      show.current = s;
      setReady(true);
    }).catch((e: unknown) => {
      console.warn('The scene could not start', e);
      if (current) setState('no');
    });
    return () => {
      current = false;
      show.current?.leave();
      show.current = null;
    };
  }, [host, shooter]);

  useEffect(() => {
    const s = show.current;
    if (!ready || !s) return;
    let current = true;
    if (!s.has(place)) setState('loading');
    const late = setTimeout(() => setWaiting(true), QUICK);
    s.show(place, gun).then(async () => {
      // The bar gets to its end before the picture takes its place.
      await loading.arrived();
      if (!current || show.current !== s) return;
      if (shooter.current) {
        shooter.current.watcher = s;
        s.shooter = shooter.current;
      }
      setState('yes');
    }).catch((e: unknown) => {
      if (!current) return;
      console.warn('The scene could not be read from the game', e);
      setState('no');
    }).finally(() => {
      clearTimeout(late);
      if (current) setWaiting(false);
    });
    return () => {
      current = false;
      clearTimeout(late);
      setWaiting(false);
    };
    // The shooter is a new one for every gun, place and pack.
  }, [ready, gun, place, stamp, shooter]);

  return { state, waiting: waiting && state === 'yes', show };
}
