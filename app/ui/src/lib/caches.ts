// What was loaded from sounds, kept so it is only done once. Files can change
// behind the app's back, so all of it can be let go of from here.

import { create } from 'zustand';

const caches: Map<string, unknown>[] = [];
export function cache<T>(): Map<string, T> {
  const made = new Map<string, T>();
  caches.push(made);
  return made;
}

/** Goes up when something was let go of, so that what is on screen asks for it again. */
export const useFresh = create<number>(() => 0);

function forget(gone: (key: string) => boolean) {
  for (const c of caches) for (const key of c.keys()) if (gone(key)) c.delete(key);
  useFresh.setState((n) => n + 1);
}

/** The start of a file's id in a JSON text: `my:`, a drive, or a folder on the network. */
const FILE = /"(my:|[a-z]:[\\/]|\\\\\\\\)/i;
/** Whether a file of the player is in it. Built-in, forged and game sounds never change. */
export const hasFiles = (json: string) => FILE.test(json);
/** The Range names a pack by a stamp, which does not say what is in its files. */
const mayChange = (key: string) => hasFiles(key) || (key.startsWith('range|') && !key.startsWith('range|game|'));

/** For when the player's files may be different now. */
export const filesChanged = () => forget(mayChange);
/** For another game, or other originals. */
export const gameChanged = () => forget(() => true);
