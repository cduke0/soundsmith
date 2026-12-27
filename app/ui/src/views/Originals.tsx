import { FolderSearch } from 'lucide-react';
import { useState } from 'react';
import { pickFolder } from '../lib/files';
import { attempt, takeOriginals, toast } from '../lib/store';
import { Btn } from '../ui/controls';

/** For a game that was changed before Soundsmith saw it: takes the original files from another folder. */
export function ChooseOriginals({ look, onDone }: { look?: 'key' | 'tiny'; onDone?: () => void }) {
  const [busy, setBusy] = useState(false);
  async function choose() {
    const folder = await pickFolder('Choose a folder with the original game files');
    if (!folder) return;
    setBusy(true);
    await attempt(async () => {
      await takeOriginals(folder);
      toast('The original sounds are safe now');
      onDone?.();
    });
    setBusy(false);
  }
  return <Btn look={look} disabled={busy} onClick={choose}><FolderSearch size={14} />{busy ? 'Checking…' : 'Choose folder'}</Btn>;
}
