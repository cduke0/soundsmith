import { getCurrentWindow } from '@tauri-apps/api/window';
import { Copy, Minus, Redo2, Settings2, Square, Undo2, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { inApp } from '../lib/call';
import { go, redo, saveNow, undo, useApp, app, type View } from '../lib/store';
import { Btn } from '../ui/controls';
import { NewVersion } from './Update';

const PAGES: [View, string, string][] = [
  ['workbench', 'Workbench', 'Pick and shape the sounds in your pack'],
  ['range', 'Range', 'Fire your guns and hear the pack as the game plays it'],
  ['clips', 'Clips', 'Cut sounds out of a video'],
  ['forge', 'Forge', 'Make a new sound from scratch'],
  ['packs', 'Packs', 'Your packs, and packs from other people'],
];

export function Mark({ size = 20 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" strokeWidth="3.4" strokeLinecap="round">
      <path stroke="var(--lo)" d="M4 5.5v21M9.6 5.5v21" />
      <path stroke="var(--mid)" d="M15.2 6.6v18.8M20.8 9.4v13.2" />
      <path stroke="var(--hi)" d="M26.4 13.4v5.2" />
    </svg>
  );
}

export function TitleBar() {
  const view = useApp((s) => s.view);
  const ready = useApp((s) => s.ready && !!s.game);
  const past = useApp((s) => s.past.length > 0);
  const future = useApp((s) => s.future.length > 0);
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region><Mark /><span data-tauri-drag-region>Soundsmith</span></div>
      <nav aria-label="Pages">
        {ready && PAGES.map(([key, name, tip], i) => (
          <button key={key} aria-current={view === key ? 'page' : undefined} onClick={() => go(key)} data-tip={tip} data-keys={`Ctrl ${i + 1}`}>{name}</button>
        ))}
      </nav>
      <div className="grow" data-tauri-drag-region />
      <NewVersion />
      <div className="row" style={{ gap: 2 }}>
        {/* Only where the pack can be seen. */}
        {['workbench', 'range', 'packs'].includes(view) && (
          <>
            <Btn look="plain icon" tip="Undo" keys="Ctrl Z" disabled={!past} onClick={undo}><Undo2 size={16} /></Btn>
            <Btn look="plain icon" tip="Redo" keys="Ctrl Y" disabled={!future} onClick={redo}><Redo2 size={16} /></Btn>
          </>
        )}
        <Btn look="plain icon" tip="Settings" keys="Ctrl ," aria-pressed={view === 'settings'} onClick={() => go('settings')}><Settings2 size={16} /></Btn>
      </div>
      {inApp && <WindowButtons />}
    </header>
  );
}

function WindowButtons() {
  const [full, setFull] = useState(false);
  const me = getCurrentWindow();
  useEffect(() => {
    const look = () => void me.isMaximized().then(setFull);
    look();
    const off = me.onResized(look);
    return () => void off.then((f) => f());
  }, [me]);
  return (
    <div className="window-buttons">
      <button aria-label="Minimise" onClick={() => me.minimize()}><Minus size={15} /></button>
      <button aria-label={full ? 'Restore size' : 'Maximise'} onClick={() => me.toggleMaximize()}>{full ? <Copy size={12} /> : <Square size={12} />}</button>
      <button
        aria-label="Close" className="close"
        onClick={async () => {
          // The last change may not be on disk yet.
          if (app().saving) await saveNow();
          void me.close();
        }}
      ><X size={16} /></button>
    </div>
  );
}
