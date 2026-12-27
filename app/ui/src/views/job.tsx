// Work that takes a while: its progress, waiting for the game to be closed,
// and what to say when it fails. Used by every box that writes files.

import { useEffect, useState } from 'react';
import type { Progress } from '../lib/api';
import { call, CallError } from '../lib/call';
import { list } from '../lib/format';
import { attempt, refreshPacks, refreshState, useApp } from '../lib/store';
import { Btn } from '../ui/controls';
import { ChooseOriginals } from './Originals';

/** The same list every time, or React would never stop drawing. */
const NONE: string[] = [];

export type Stage = 'ask' | 'wait' | 'work' | 'done' | 'failed';

/** Tells the window that it should not close now. */
const working = (by: 1 | -1) => useApp.setState((s) => ({ working: s.working + by }));

/** `game` is for work that needs the game to be closed. It waits for that. */
export function useJob<T>(work: () => Promise<T>, game = true) {
  const running = useApp((s) => s.state?.running ?? NONE);
  const [stage, setStage] = useState<Stage>('ask');
  const [progress, setProgress] = useState<Progress>({ text: null, done: 0 });
  const [result, setResult] = useState<T | null>(null);
  const [error, setError] = useState<CallError | null>(null);

  async function go() {
    setError(null);
    setProgress({ text: null, done: 0 });
    setStage('work');
    working(1);
    const poll = setInterval(() => void call('progress').then(setProgress, () => {}), 150);
    try {
      setResult(await work());
      setStage('done');
    } catch (e) {
      const error = e instanceof CallError ? e : new CallError((e as Error).message);
      setError(error);
      setStage(game && error.code === 'game_running' ? 'wait' : 'failed');
    } finally {
      clearInterval(poll);
      working(-1);
      void refreshState();
      void refreshPacks();
    }
  }

  // Closing the game is the last thing in the way, so carry on by itself.
  useEffect(() => {
    if (stage !== 'wait') return;
    const poll = setInterval(refreshState, 1000);
    return () => clearInterval(poll);
  }, [stage]);
  useEffect(() => {
    if (stage !== 'wait' || running.length) return;
    // Windows needs a moment to let go of the files.
    const timer = setTimeout(() => void go(), 800);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [stage, running.length]);

  return { stage, progress, result, error, running, begin: () => (game && running.length ? setStage('wait') : void go()) };
}

export function Waiting({ running }: { running: string[] }) {
  return (
    <>
      <h2>Close {list(running) || 'the game'} to carry on</h2>
      <p className="dim">The sound files cannot be changed while the game is using them. This continues by itself once it is closed.</p>
    </>
  );
}

export function Failed({ error }: { error: CallError }) {
  return (
    <div role="alert">
      <h2>That did not work</h2>
      <p style={{ userSelect: 'text' }}>{error.message}</p>
      {error.code === 'needs_admin' && <p className="dim">Windows protects this folder. Starting Soundsmith as administrator once lets it write there.</p>}
    </div>
  );
}

export function Bar({ progress }: { progress: Progress }) {
  return (
    <>
      <div className="bar" style={{ marginTop: 14 }} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress.done * 100)}><i style={{ transform: `scaleX(${progress.done})` }} /></div>
      <p className="small faint" style={{ marginTop: 8, minHeight: 18 }}>{progress.text}</p>
    </>
  );
}

/** What to press after a failure. */
export function Again({ error, begin }: { error: CallError | null; begin: () => void }) {
  if (error?.code === 'no_originals') return <ChooseOriginals look="key" onDone={begin} />;
  return error?.code === 'needs_admin'
    ? <Btn look="key" onClick={() => attempt(() => call('restart_as_admin'))}>Restart as administrator</Btn>
    : <Btn look="key" onClick={begin}>Try again</Btn>;
}
