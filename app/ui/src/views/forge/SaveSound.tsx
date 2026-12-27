import { useState } from 'react';
import type { ForgeModel, Kind, Recipe } from '../../lib/api';
import { call } from '../../lib/call';
import { attempt, kindName, refreshLibrary, toast } from '../../lib/store';
import { Btn, Dialog, Segmented } from '../../ui/controls';
import { COUNTS, forgeId, takesFrom, usualCount, type Count } from './recipe';

/** Keeps the sound as a file in the library, or several takes of it as one set. */
export function SaveSound({ model, recipe, onClose }: { model: ForgeModel; recipe: Recipe; onClose: () => void }) {
  const [name, setName] = useState(model.label);
  const [kind, setKind] = useState<Kind>(model.kind);
  const [count, setCount] = useState<Count>(usualCount(model.kind));
  const [busy, setBusy] = useState(false);
  const several = kind !== 'guns';

  async function save() {
    setBusy(true);
    const item = await attempt(() => call('save_sound', { kind, name: name.trim(), sources: takesFrom(recipe, several ? +count : 1).map(forgeId) }));
    setBusy(false);
    if (!item) return;
    onClose();
    toast(`${item.name} is in your library`);
    void refreshLibrary();
  }

  return (
    <Dialog onClose={onClose} busy={busy} label="Save to your library">
      <form className="save-sound" onSubmit={(e) => { e.preventDefault(); if (name.trim() && !busy) void save(); }}>
        <h2>Save to your library</h2>
        <p className="dim">You can use it in every pack from there.</p>
        <div className="row save-line">
          <input className="field grow" value={name} maxLength={60} spellCheck={false} aria-label="Name" autoFocus onFocus={(e) => e.target.select()} onChange={(e) => setName(e.target.value)} />
          <select className="field" value={kind} aria-label="Kind" onChange={(e) => setKind(e.target.value as Kind)}>
            {Object.entries(kindName).map(([k, text]) => <option key={k} value={k}>{text}</option>)}
          </select>
        </div>
        {several && (
          <div className="row save-line">
            <Segmented label="How many" value={count} options={COUNTS} onChange={setCount} />
            <span className="small faint">Takes are saved as one set.</span>
          </div>
        )}
        <div className="foot">
          <Btn disabled={busy} onClick={onClose}>Cancel</Btn>
          <button type="submit" className="btn key" disabled={!name.trim() || busy}>{busy ? 'Saving…' : 'Save'}</button>
        </div>
      </form>
    </Dialog>
  );
}
