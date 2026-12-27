// Going to a new version. The button is in the title bar and in the settings.

import { useState } from 'react';
import { call } from '../lib/call';
import { attempt, useApp } from '../lib/store';
import { restartToUpdate } from '../lib/update';
import { Btn, Dialog, type BtnProps } from '../ui/controls';

export function RestartButton(props: BtnProps) {
  const [busy, setBusy] = useState(false);
  async function restart() {
    setBusy(true);
    await restartToUpdate();
    setBusy(false);
  }
  return (
    <>
      <Btn {...props} onClick={restart} />
      {/* Nothing can be changed any more after the pack was saved. */}
      {busy && (
        <Dialog busy label="Restarting" onClose={() => {}}>
          <h2>Restarting…</h2>
          <p className="dim">Soundsmith opens again by itself with the new version.</p>
        </Dialog>
      )}
    </>
  );
}

export const DownloadButton = (props: BtnProps) => <Btn {...props} onClick={() => attempt(() => call('open_download'))} />;

/** Only there when the player can do something about a new version. */
export function NewVersion() {
  const update = useApp((s) => s.update);
  if (!update?.found) return null;
  const { version, ready } = update.found;
  if (ready) return <RestartButton look="tiny" tip="Your pack is saved first">Restart to update to {version}</RestartButton>;
  return update.installed ? null : <DownloadButton look="tiny" tip="Opens the download page">Version {version} is out</DownloadButton>;
}
