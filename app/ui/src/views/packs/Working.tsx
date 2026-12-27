// A box for one piece of work that starts by itself.

import { useEffect, type ReactNode } from 'react';
import { Btn, Dialog } from '../../ui/controls';
import { Again, Bar, Failed, useJob, Waiting } from '../job';

export function Working({ title, done, about, work, needsGameClosed = false, onClose }: {
  title: string; done: string; about: ReactNode; work: () => Promise<unknown>; needsGameClosed?: boolean; onClose: () => void;
}) {
  const { stage, progress, error, running, begin } = useJob(work, needsGameClosed);
  useEffect(begin, []); // eslint-disable-line react-hooks/exhaustive-deps
  const busy = stage === 'work' || stage === 'ask';

  return (
    <Dialog onClose={onClose} busy={busy} label={title}>
      {busy && <><h2>{title}</h2><Bar progress={progress} /></>}
      {stage === 'wait' && <Waiting running={running} />}
      {stage === 'failed' && error && <Failed error={error} />}
      {stage === 'done' && <><h2>{done}</h2><p className="dim">{about}</p></>}
      {!busy && (
        <div className="foot">
          <Btn look={stage === 'done' ? 'key' : undefined} onClick={onClose}>{stage === 'done' ? 'Done' : 'Cancel'}</Btn>
          {stage === 'failed' && <Again error={error} begin={begin} />}
        </div>
      )}
    </Dialog>
  );
}
