import { lazy, Suspense, useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { filesChanged } from './lib/caches';
import { call, inApp } from './lib/call';
import { dropped, watchDrops } from './lib/files';
import { forPage } from './lib/page';
import { app, go, redo, refreshState, saveNow, start, undo, useApp, type View } from './lib/store';
import { stop, wake } from './lib/player';
import { followUpdates } from './lib/update';
import { ask, Questions } from './ui/ask';
import { Oops } from './ui/Oops';
import { Tips } from './ui/Tips';
import { Toasts } from './ui/Toasts';
import { BottomBar } from './views/BottomBar';
import { TitleBar } from './views/TitleBar';
import { Welcome } from './views/Welcome';
import { travel } from './views/forge/state';
import { Workbench } from './views/workbench/Workbench';

const Range = lazy(() => import('./views/Range'));
const Clips = lazy(() => import('./views/Clips'));
const Forge = lazy(() => import('./views/Forge'));
const Packs = lazy(() => import('./views/Packs'));
const Settings = lazy(() => import('./views/Settings'));

const VIEWS: Record<View, React.ComponentType> = { workbench: Workbench, range: Range, clips: Clips, forge: Forge, packs: Packs, settings: Settings };
const ORDER: View[] = ['workbench', 'range', 'clips', 'forge', 'packs'];

function useTheme() {
  const theme = useApp((s) => s.settings.theme);
  useEffect(() => {
    const light = matchMedia('(prefers-color-scheme: light)');
    const apply = () => (document.documentElement.dataset.theme = theme === 'system' ? (light.matches ? 'light' : 'dark') : theme);
    apply();
    light.addEventListener('change', apply);
    return () => light.removeEventListener('change', apply);
  }, [theme]);
}

/** What Ctrl+Z means depends on the page. It never changes a pack that is out of sight. */
function history(by: -1 | 1) {
  const { view } = app();
  if (view === 'forge') travel(by);
  else if (view !== 'clips' && view !== 'settings') by < 0 ? undo() : redo();
}

/** Whether the window may close: nothing is half done, and nothing gets lost. */
async function mayClose() {
  if (app().working && !(await ask('Close in the middle of this?', 'Soundsmith is still writing files. Closing now can leave them half finished.', 'Close anyway', true))) return false;
  // Closing right after a change must not lose it.
  if (!app().saving || (await saveNow())) return true;
  return ask('Close without saving?', 'Your last changes could not be saved, so they would be lost.', 'Close anyway', true);
}

export function App() {
  const ready = useApp((s) => s.ready);
  const game = useApp((s) => s.game);
  const view = useApp((s) => s.view);
  const [failed, setFailed] = useState<string | null>(null);
  const [dropping, setDropping] = useState(false);
  useTheme();

  // After an update of the game its models have to be found again, which takes a while. Better now than when somebody opens the Range.
  const folder = game?.folder;
  useEffect(() => {
    if (!folder) return;
    const timer = setTimeout(() => void call('gun_look', { gun: 'WEAPON_CARBINERIFLE' }).catch(() => {}), 8000);
    return () => clearTimeout(timer);
  }, [folder]);

  const begin = () => {
    setFailed(null);
    return start().catch((e: Error) => setFailed(e.message));
  };
  useEffect(() => {
    begin()
      .finally(async () => {
        if (!inApp) return;
        void getCurrentWindow().show();
        const given = await invoke<string | null>('opened_with').catch(() => null);
        if (given) void dropped([given], null);
      });
    // The window is not shown before the answer to that is here.
    wake();
    // The game or FiveM may be started or closed while this is open.
    const poll = setInterval(refreshState, 5000);
    // The player may have been in another program, changing the very sounds that are in use here.
    const back = () => {
      void refreshState();
      filesChanged();
    };
    addEventListener('focus', back);
    const closing = inApp ? getCurrentWindow().onCloseRequested(async (e) => {
      if (!(await mayClose())) e.preventDefault();
    }) : null;
    const off = inApp ? listen<string>('open-file', (e) => void dropped([e.payload], null)) : null;
    const unfollow = followUpdates();
    return () => {
      unfollow();
      clearInterval(poll);
      removeEventListener('focus', back);
      void off?.then((f) => f());
      void closing?.then((f) => f());
    };
  }, []);

  useEffect(() => {
    let last: HTMLElement | null = null;
    const off = watchDrops((el, on) => {
      if (el !== last) {
        last?.classList.remove('drop-on');
        el?.classList.add('drop-on');
        last = el;
      }
      setDropping(on);
    });
    return () => void off.then((f) => f());
  }, []);

  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (!forPage(e)) return;
      const key = e.key.toLowerCase();
      if (e.ctrlKey || e.metaKey) {
        if (key === 'z') history(e.shiftKey ? 1 : -1);
        else if (key === 'y') history(1);
        else if (ORDER[+key - 1]) go(ORDER[+key - 1]);
        else if (key === ',') go('settings');
        else return;
        e.preventDefault();
      } else if (key === 'escape') stop();
    };
    // The browser's own right-click menu makes no sense in an app.
    const menu = (e: Event) => !(e.target as Element).matches?.('input, textarea') && e.preventDefault();
    // A button clicked with the mouse lets go of the keyboard. Otherwise Space
    // would press it again instead of playing the sound.
    const letGo = (e: MouseEvent) => {
      const el = e.target as Element;
      if (e.detail > 0 && !el.closest?.('dialog, .menu')) el.closest?.('button')?.blur();
    };
    addEventListener('click', letGo);
    addEventListener('keydown', keys);
    addEventListener('contextmenu', menu);
    return () => {
      removeEventListener('click', letGo);
      removeEventListener('keydown', keys);
      removeEventListener('contextmenu', menu);
    };
  }, []);

  const Page = VIEWS[view];
  return (
    <div className="app">
      <TitleBar />
      {failed ? (
        <main className="page center">
          <h1>Soundsmith could not start</h1>
          <p className="dim">{failed}</p>
          <button className="btn key" onClick={() => void begin()}>Try again</button>
        </main>
      ) : !ready ? (
        <main className="page center" aria-busy="true"><p className="faint">Reading your game…</p></main>
      ) : !game && view !== 'settings' ? (
        <Welcome />
      ) : (
        <Oops key={view}><Suspense fallback={<main className="page" />}><Page /></Suspense></Oops>
      )}
      {ready && game && <BottomBar />}
      {dropping && <div className="dropping" aria-hidden="true">Drop a sound on a gun, or drop a pack, clip or .soundpack anywhere</div>}
      <Questions />
      <Toasts />
      <Tips />
    </div>
  );
}
