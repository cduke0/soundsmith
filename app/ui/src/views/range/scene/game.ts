// Models and movements out of the player's own game, through the backend.

import type { Object3D } from 'three';
import type { GunClass, GunInfo } from '../../../lib/api';
import { call } from '../../../lib/call';
import type { Assets } from './assets';
import type { Feel } from './scene';
import { readClips, readModel, readScene } from './wire';

/** The names of a model's bones by their number. */
function bonesOf(model: Object3D) {
  const bones = new Map<number, string>();
  model.traverse((o) => {
    const { tag } = o.userData as { tag?: number };
    if (tag !== undefined && !bones.has(tag)) bones.set(tag, o.name);
  });
  return bones;
}

export const game: Assets = {
  model: async (name, job, tint = 0) => job.run(readModel(await call('model', { name, largest: 2048 }), tint)),
  models: async (names, job, how) => job.run(readScene(await call('scene', { names, largest: 1024 })), how),
  clips: async (dictionary, names, whose, job) => {
    const [data, of] = await Promise.all([call('clips', { dictionary, names }), whose]);
    const known = new Map<Object3D, Map<number, string>>();
    return job.run(readClips(data, (clip, tag) => {
      const model = of(clip);
      if (!known.has(model)) known.set(model, bonesOf(model));
      return known.get(model)!.get(tag) ?? null;
    }));
  },
};

const FEEL: Record<GunClass, Feel> = {
  pistols: { kick: 0.75, flash: 0.7, power: 0.25, pellets: 1, brass: 0.0095 },
  smgs: { kick: 0.55, flash: 0.75, power: 0.18, pellets: 1, brass: 0.0095 },
  rifles: { kick: 0.85, flash: 1, power: 0.24, pellets: 1, brass: 0.0105 },
  shotguns: { kick: 2, flash: 1.5, power: 0.16, pellets: 8, brass: 0.02 },
  snipers: { kick: 2.4, flash: 1.6, power: 1.2, pellets: 1, brass: 0.014 },
  machine_guns: { kick: 0.8, flash: 1.25, power: 0.3, pellets: 1, brass: 0.0125 },
  heavy: { kick: 2, flash: 1.9, power: 1.5, pellets: 1, brass: 0 },
};
/** Slow guns kick harder than fast ones of the same kind. */
export const feelOf = (gun: GunInfo): Feel => {
  const f = FEEL[gun.class];
  const slow = Math.min(1.5, Math.max(0.8, Math.sqrt(gun.seconds_between_shots / 0.12)));
  return { ...f, kick: f.kick * (gun.class === 'snipers' ? 1 : slow) };
};
