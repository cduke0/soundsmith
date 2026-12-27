// New versions of the app itself. The window finds them and puts them in, see
// app/src-tauri/src/update.rs. In a normal browser there is nothing to ask.

import { listen } from '@tauri-apps/api/event';
import type { Update } from './api';
import { call, inApp } from './call';
import { app, attempt, savedFirst, toast, useApp } from './store';

/** Keeps `update` in the store right, until the result is called. */
export function followUpdates(): () => void {
  if (!inApp) return () => {};
  const off = listen<Update>('update', (e) => useApp.setState({ update: e.payload }));
  // One from an earlier day is there before anybody listens.
  void off.then(() => call('update')).then((update) => useApp.setState({ update }), () => {});
  return () => void off.then((f) => f());
}

/** The app ends while this runs. It only comes back when something is in the way, and has said so. */
export async function restartToUpdate() {
  if (app().working) toast('Soundsmith is still writing files. Restart it when that is done.', { bad: true });
  else if (await savedFirst('so Soundsmith did not restart')) await attempt(() => call('install_update'));
}

export interface NewsLine {
  kind: 'title' | 'point' | 'text';
  text: string;
}

/** What is new, line by line. It is written for GitHub, with signs that mean nothing here. */
export function newsLines(notes: string): NewsLine[] {
  return notes.split('\n').flatMap((line) => {
    const [, sign, rest] = /^\s*(?:(#+|[-*])\s+)?(.*)$/.exec(line.trimEnd())!;
    const text = rest.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/\*\*|`/g, '').trim();
    return text ? [{ kind: !sign ? 'text' : sign.startsWith('#') ? 'title' : 'point', text }] : [];
  });
}
