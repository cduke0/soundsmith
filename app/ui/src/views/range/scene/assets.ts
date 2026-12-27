// Where models and movements come from. The app reads them out of the player's
// own game; nothing of the game is part of this program.

import type { AnimationClip, Group, Object3D } from 'three';
import type { Job } from './work';

export interface Tag {
  /** `Foot`, the name of a sound such as `clipin`, or of an event such as `CreateAmmoClip`. */
  name: string;
  /** When it happens, in seconds. */
  at: number;
}
export interface Move {
  clip: AnimationClip;
  tags: Tag[];
}

export interface Assets {
  /** A model with y up, in metres, with its bones as children. */
  model(name: string, job: Job, tint?: number): Promise<Group>;
  /** Many at once, which share their textures. Those that the game does not have are missing. */
  models(names: string[], job: Job, how?: (part: number) => void): Promise<Map<string, Group>>;
  /** Movements in a clip dictionary, by name: those of `names` that it has. `whose` says what each of them moves, because clips call bones by number. */
  clips(dictionary: string, names: string[], whose: Promise<(clip: string) => Object3D>, job: Job): Promise<Map<string, Move>>;
}
