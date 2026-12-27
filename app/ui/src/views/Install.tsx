import { Check, CircleDashed, LoaderCircle } from 'lucide-react';
import { useEffect, useState } from 'react';
import { call, CallError } from '../lib/call';
import { app, saveNow, toast } from '../lib/store';
import { Btn, Dialog } from '../ui/controls';
import { Again, Bar, Failed, useJob, Waiting } from './job';

const STEPS = ['Make the sounds', 'Write the game files', 'Check every sound', 'Put them in the game'];

export function InstallDialog({ onClose }: { onClose: () => void }) {
  // The pack that was open when the box appeared, whatever happens behind it.
  const [{ packId: id, pack: { name } }] = useState(app);
  const { stage, progress, result: notes, error, running, begin } = useJob(async () => {
    if (!(await saveNow())) throw new CallError('Your pack could not be saved, so it was not installed.');
    return call('install', { id });
  });
  const at = Math.min(Math.floor(progress.done * STEPS.length), STEPS.length - 1);

  // There is nothing to decide, so the box starts by itself.
  useEffect(begin, []); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <Dialog onClose={onClose} busy={stage === 'work'} label="Install the pack">
      {(stage === 'ask' || stage === 'work') && (
        <>
          <h2>Installing {name}</h2>
          <ol className="steps">
            {STEPS.map((s, i) => (
              <li key={s} className={i < at ? 'done' : i === at ? 'now' : ''}>
                {i < at ? <Check size={16} /> : i === at ? <LoaderCircle size={16} className="spin" /> : <CircleDashed size={16} />}{s}
              </li>
            ))}
          </ol>
          <Bar progress={progress} />
        </>
      )}
      {stage === 'wait' && <Waiting running={running} />}
      {stage === 'failed' && error && <Failed error={error} />}
      {stage === 'done' && (
        <>
          <h2>{name} is in the game</h2>
          <p className="dim">Start FiveM and join a server to hear it. Restore original puts GTA's own sounds back at any time.</p>
          {!!notes?.length && <ul className="notes">{notes.map((n, i) => <li key={i}>{n.text}</li>)}</ul>}
        </>
      )}
      {stage !== 'work' && stage !== 'ask' && (
        <div className="foot">
          <Btn look={stage === 'done' ? 'key' : undefined} onClick={onClose}>{stage === 'done' ? 'Done' : 'Cancel'}</Btn>
          {stage === 'failed' && <Again error={error} begin={begin} />}
        </div>
      )}
    </Dialog>
  );
}

export function RestoreDialog({ onClose }: { onClose: () => void }) {
  const { stage, result, error, running, begin } = useJob(async () => {
    const left = await call('restore');
    if (left) return left;
    toast("GTA's own sounds are back");
    onClose();
    return null;
  });
  return (
    <Dialog onClose={onClose} busy={stage === 'work'} label="Restore the original sounds">
      {stage === 'done' && result ? <><h2>Almost everything is back</h2><p className="dim">{result}</p></> : stage === 'wait' ? <Waiting running={running} /> : stage === 'failed' && error ? <Failed error={error} /> : (
        <>
          <h2>Put GTA's own sounds back?</h2>
          <p className="dim">This takes the pack out of the game. The pack itself stays here, so you can install it again later.</p>
        </>
      )}
      <div className="foot">
        <Btn look={stage === 'done' ? 'key' : undefined} disabled={stage === 'work'} onClick={onClose}>{stage === 'done' ? 'Done' : 'Cancel'}</Btn>
        {stage === 'failed' ? <Again error={error} begin={begin} />
          : stage !== 'wait' && stage !== 'done' && <Btn look="key" disabled={stage === 'work'} onClick={begin}>{stage === 'work' ? 'Restoring…' : 'Restore original'}</Btn>}
      </div>
    </Dialog>
  );
}
