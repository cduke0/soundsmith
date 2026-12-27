import { memo, useMemo } from 'react';
import type { SoundId } from '../../lib/api';
import { list } from '../../lib/format';
import { outlineOf, useOutline } from '../../lib/outlines';
import type { Pack } from '../../lib/pack';
import { useApp } from '../../lib/store';
import { isSlot, targetName, targetOf } from '../../lib/targets';
import { Wave } from '../../ui/Wave';
import { forgeId, plain, recipeOf, withTake } from './recipe';
import { back, modelOf, nowOf, openInForge, pickModel, useForge } from './state';

/** Where the sound came from: the kinds there are, and every step so far. */
export function Past() {
  const models = useForge((s) => s.models)!;
  const made = useForge((s) => s.made);
  const at = useForge((s) => s.at);
  const model = useForge((s) => nowOf(s)?.recipe.model);
  const pack = useApp((s) => s.pack);
  const game = useApp((s) => s.game)!;
  const used = useMemo(() => forgedIn(pack), [pack]);
  const label = (key?: string) => models.find((m) => m.key === key)?.label ?? '';
  return (
    <nav className="panel rack" aria-label="Forge">
      <div className="rack-list">
        <h3 className="rack-title">What to make</h3>
        {models.map((m) => (
          <button key={m.key} type="button" className={`rack-row ${m.key === model ? 'on' : ''}`} aria-current={m.key === model || undefined} onClick={() => pickModel(m)}>
            <span className="grow cut">{m.label}</span>
            <Small id={forgeId(plain(m))} className="rack-wave" slices={20} />
          </button>
        ))}
        {used.length > 0 && (
          <>
            <h3 className="rack-title">In this pack</h3>
            {used.map(({ id, keys }) => {
              const names = list([...new Set(keys.map((k) => targetName(k, game)))], 2);
              return <Step key={id} id={id} text={names} about={label(recipeOf(id)?.model)} on={false} run={() => void openInForge(id, isSlot(keys[0]) ? keys[0] : targetOf(game, keys[0]))} />;
            })}
          </>
        )}
        <h3 className="rack-title">Recent</h3>
        {made.map((m) => <Step key={m.id} id={forgeId(m.recipe)} text={m.text} about={label(m.recipe.model)} on={m.id === at} run={() => back(m.id)} />)}
      </div>
    </nav>
  );
}

/** Every forged sound in the pack, with what it is on. The takes of one sound count as one. */
function forgedIn(pack: Pack) {
  const found = new Map<SoundId, { id: SoundId; keys: string[] }>();
  for (const [key, e] of Object.entries(pack.set)) {
    if (e.type !== 'sounds') continue;
    for (const { file } of e.voices.flatMap((v) => v.layers)) {
      const recipe = recipeOf(file);
      if (!recipe) continue;
      const sound = forgeId(withTake(recipe, 0));
      const have = found.get(sound);
      if (have) have.keys.push(key);
      else found.set(sound, { id: file, keys: [key] });
    }
  }
  return [...found.values()].filter(({ id }) => modelOf(useForge.getState(), recipeOf(id)!.model));
}

const Step = memo(function Step({ id, text, about, on, run }: { id: SoundId; text: string; about: string; on: boolean; run: () => void }) {
  return (
    <button type="button" className={`rack-row step ${on ? 'on' : ''}`} aria-current={on || undefined} onClick={run}>
      <Small id={id} className="step-wave" slices={32} />
      <span className="grow">
        <span className="cut step-name" title={text}>{text}</span>
        <span className="cut small faint step-name">{about}</span>
      </span>
    </button>
  );
});

function Small({ id, className, slices }: { id: SoundId; className: string; slices: number }) {
  const { outline } = useOutline(id, () => outlineOf(id, slices), 200);
  return <span className={className}><Wave outline={outline} bars /></span>;
}
