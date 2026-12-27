// Fires guns the way the game does, on the audio clock so fast guns stay even.
//
// The game keeps the sound of automatic fire apart from the bullets. While the
// trigger is held, the sound starts again at a speed of its own, often twice as
// fast, and every start rings out over the next. Letting go adds an end and one
// echo for the whole burst. Other guns play a whole shot for every bullet.

import type { Game, GunInfo, Place, ShotPart, Spec } from '../../lib/api';
import { call } from '../../lib/call';
import { audioTime, fire as start, load } from '../../lib/player';
import { bandsOf } from './bands';

export type Mark = { at: number; text: string; big?: boolean };
/** A sound that was or will be heard, for the scope. */
export type Heard = { at: number; until: number; gain: number; bands: Float32Array };
export type Who = 'pack' | 'game';

/** In seconds. Sounds that the game does not play in this reload are missing. */
export type ReloadTimes = { length: number } & Partial<Record<(typeof RELOAD)[number], number>>;

/** Something to look at while it is heard. It is told a little before each moment, on the sound clock. */
export interface Watcher {
  /** `aim`: where a shot has to land, when it is part of a scene. */
  shot(at: number, bands: Float32Array, aim: 'head' | 'chest' | null): void;
  /** Null when the gun has no movement of its own. */
  reload(at: number, empty: boolean): ReloadTimes | null;
  theirs(at: number): void;
  /** Somebody runs up. True when their steps and their fall are heard as they are seen. */
  comes(at: number, seconds: number): boolean;
  stop(): void;
}

/** Automatic fire only decides on a bullet when it is due, so a quick tap is one. */
const SOON = 0.025;
const TAKES = 4;
/** Held-down fire has more, or one would hear them come round. */
const STARTS = 6;
/** The echo of a burst is not longer than this many starts. */
const ECHOES = 5;
/** The most starts that ring out at once. The game has a limit like this too. */
const RINGING = 18;
const RELOAD = ['mag_out', 'mag_in', 'action'] as const;
/** How far ahead shots are lined up, in seconds. */
const AHEAD = 0.08;

/** A short name for a pack's content, so its sounds are only made once. */
export function stamp(spec: Spec | null): string {
  if (!spec) return 'game';
  let h = 5381;
  for (const c of JSON.stringify(spec.changes)) h = ((h * 33) ^ c.charCodeAt(0)) >>> 0;
  return h.toString(36);
}

export class Shooter {
  ammo = 0;
  /** What happened, for the scope. */
  marks: Mark[] = [];
  heard: Heard[] = [];
  onChange = () => {};
  /** For the scope, which sleeps while there is nothing to show. */
  onSound = () => {};
  watcher: Watcher | null = null;
  private take = 0;
  private timer: ReturnType<typeof setInterval> | undefined;
  private next = 0;
  private ready = new Map<string, AudioBuffer>();
  private playing = new Set<() => void>();
  /** The last few shots, newest last. */
  private shots: { stop: () => void; heard: Heard }[] = [];
  /** When the sound of held-down fire starts next, and how often it did. */
  private nextSound = 0;
  private starts = 0;
  private last = -1;
  private bands: Float32Array | null = null;
  private later = new Set<ReturnType<typeof setTimeout>>();
  private busyUntil = 0;
  private loaded = false;
  /** Goes up when everything is stopped, so sounds that were still loading stay quiet. */
  private turn = 0;
  /** Shots since the trigger was pulled. */
  private burst = 0;

  constructor(public game: Game, public gun: GunInfo, public place: Place, public spec: Spec | null) {
    this.ammo = this.size;
  }
  get size() {
    return Math.max(1, Math.min(this.gun.clip_size || 1, 200));
  }
  private get key() {
    return stamp(this.spec);
  }
  /** Seconds between two bullets. */
  private get gap() {
    return Math.max(this.gun.seconds_between_shots, 0.02);
  }
  /** Seconds between two starts of the sound of held-down fire, for guns that have one. */
  private get every() {
    const { gun } = this;
    return (this.place === 'suppressed' ? gun.seconds_between_suppressed : gun.seconds_between_sounds) || null;
  }

  /** Gets everything ready, so the first shot has no delay. */
  async prepare(): Promise<true> {
    const some = (part: ShotPart, count: number) => Array.from({ length: count }, (_, i) => this.shot(part, i));
    const shots = this.every ? [...some('first', TAKES), ...some('later', STARTS), ...some('end', ECHOES)] : some('shot', TAKES);
    // For a single shot from the keyboard or in a fight.
    if (this.every) void Promise.allSettled(some('shot', TAKES));
    const rest = ['headshot', 'effect/body_hits', 'ragdoll', 'footsteps', `others/${this.gun.class}`, ...this.reloadSlots()].flatMap((s) => (this.has(s) ? [this.event(s, 0), this.event(s, 1)] : []));
    void Promise.allSettled(rest);
    await Promise.all(shots);
    this.loaded = true;
    return true;
  }
  private has(slot: string) {
    const { game } = this;
    if (slot.startsWith('effect/')) return game.effects.some((e) => e.slot === slot);
    if (slot.startsWith('others/')) return game.others.some((o) => o.slot === slot);
    return true;
  }
  private reloadSlots() {
    return this.game.reloads.filter((r) => r.class === this.gun.class).map((r) => r.slot);
  }
  private async keep(key: string, get: () => Promise<ArrayBuffer>) {
    const buffer = await load(key, get);
    this.ready.set(key, buffer);
    bandsOf(buffer);
    return buffer;
  }
  private shotKey = (part: ShotPart, take: number) => `range|${this.key}|${this.gun.id}|${this.place}|${part}|${take}`;
  private eventKey = (slot: string, take: number) => `range|${this.key}|${slot}|${take}`;
  private shot(part: ShotPart, take: number) {
    // Each take of the end is the echo of one start more.
    const starts = part === 'end' ? take + 1 : undefined;
    return this.keep(this.shotKey(part, take), () => call('shot', { spec: this.spec, gun: this.gun.id, place: this.place, take, part, starts }));
  }
  private event(slot: string, take: number) {
    return this.keep(this.eventKey(slot, take), () => call('event', { spec: this.spec, slot, take }));
  }

  private sound(buffer: AudioBuffer, at: number, gain = 1) {
    const stop = start(buffer, at, gain);
    this.playing.add(stop);
    const heard = { at, until: at + buffer.duration, gain, bands: bandsOf(buffer) };
    this.heard.push(heard);
    this.onSound();
    setTimeout(() => this.playing.delete(stop), (buffer.duration + Math.max(0, at - audioTime())) * 1000 + 200);
    return { stop, heard };
  }

  // ---- Firing ----

  hold() {
    if (this.timer || !this.loaded) return;
    const now = audioTime();
    if (now < this.busyUntil) return;
    this.next = Math.max(now, this.next);
    this.nextSound = this.next;
    this.burst = this.starts = 0;
    this.pull();
    this.timer = setInterval(() => this.pull(), 20);
  }
  release() {
    if (this.timer && this.every) this.letGo(this.every);
    clearInterval(this.timer);
    this.timer = undefined;
  }
  /** Takes back what is lined up but not heard yet, and lets the burst end. */
  private letGo(every: number) {
    const now = audioTime();
    while (this.starts > 1 && this.shots.length && this.shots.at(-1)!.heard.at > now) {
      const { stop, heard } = this.shots.pop()!;
      stop();
      this.heard = this.heard.filter((h) => h !== heard);
      this.starts--;
      this.nextSound -= every;
    }
    this.end(Math.max(now, this.nextSound));
  }
  /** The end of a burst with its echo, which is longer after more starts. */
  private end(at: number) {
    const buffer = this.starts && this.ready.get(this.shotKey('end', Math.min(this.starts, ECHOES) - 1));
    if (buffer && buffer.duration > 0.05) this.sound(buffer, at);
    this.starts = 0;
  }
  private pull() {
    const { every } = this;
    const now = audioTime();
    // The last bullet is heard until the next one would have come.
    const empty = this.next + this.ammo * this.gap - 0.005;
    while (every && this.nextSound < Math.min(now + (this.starts ? AHEAD : SOON), empty)) {
      this.start(this.nextSound);
      this.nextSound += every;
    }
    while (this.next < now + (every ? SOON : AHEAD)) {
      if (this.ammo <= 0) {
        // What is lined up is still heard.
        if (this.next > now) return;
        this.release();
        void this.reload();
        return;
      }
      if (every) this.bullet(this.next, null);
      else this.one(this.next);
      this.next += this.gap;
      // A single pull of a launcher or sniper is one shot.
      if (this.size === 1) return this.release();
    }
  }
  /** Starts the sound of held-down fire once more. */
  private start(at: number) {
    const [part, count]: [ShotPart, number] = this.starts++ ? ['later', STARTS] : ['first', TAKES];
    let take = Math.floor(Math.random() * count);
    // The same one twice in a row sounds like a machine.
    if (take === this.last) take = (take + 1) % count;
    this.last = take;
    const buffer = this.ready.get(this.shotKey(part, take)) ?? this.ready.get(this.shotKey('first', 0));
    if (!buffer) return;
    this.bands = bandsOf(buffer);
    this.ring(this.sound(buffer, at), RINGING);
  }
  /** Keeps so many shots going and lets the oldest fade. */
  private ring(shot: { stop: () => void; heard: Heard }, most: number) {
    this.shots.push(shot);
    if (this.shots.length <= most) return;
    const old = this.shots.shift()!;
    if (old.heard.until > audioTime()) {
      old.stop();
      old.heard.until = audioTime() + 0.02;
    }
  }
  /** With `aim`, the sounds of the hit are lined up already. */
  private one(at: number, aim: 'head' | 'chest' | null = null) {
    const buffer = this.ready.get(this.shotKey('shot', this.take++ % TAKES)) ?? this.ready.get(this.shotKey('shot', 0));
    if (buffer) {
      this.bands = bandsOf(buffer);
      // Every shot brings its echo. In fast fire those would pile up into a roar.
      this.ring(this.sound(buffer, at), 3);
    }
    this.bullet(at, aim);
  }
  /** What is seen of a shot. */
  private bullet(at: number, aim: 'head' | 'chest' | null) {
    this.burst++;
    if (this.bands) this.watcher?.shot(at, this.bands, aim);
    this.ammo--;
    this.marks.push({ at, text: '' });
    this.onChange();
  }

  /** Plays an event once, some seconds from now. */
  async cue(slot: string, text = '', wait = 0, gain = 1) {
    if (!this.has(slot)) return;
    const at = audioTime() + wait;
    const { turn } = this;
    const buffer = await this.event(slot, Math.floor(Math.random() * 3));
    if (turn !== this.turn) return;
    this.sound(buffer, Math.max(at, audioTime()), gain);
    if (text) this.marks.push({ at: Math.max(at, audioTime()), text, big: true });
  }
  async headshot() {
    if (!this.loaded) return;
    if (this.ammo <= 0) return this.reload();
    this.burst = 0;
    // The gun needs a moment to get there.
    const wait = this.watcher ? 0.13 : 0;
    this.one(audioTime() + wait, 'head');
    await this.cue('headshot', 'Headshot', wait + 0.03);
  }
  /** A shot of the player's own landed. */
  struck(zone: 'head' | 'body' | 'limb') {
    void (zone === 'head' ? this.cue('headshot', 'Headshot') : this.cue('effect/body_hits', 'Hit'));
  }
  theirs() {
    this.watcher?.theirs(audioTime());
    return this.cue(`others/${this.gun.class}`, 'Their gun');
  }
  async reload() {
    const now = audioTime();
    if (now < this.busyUntil) return;
    this.release();
    const seen = this.watcher?.reload(now, this.ammo <= 0);
    const length = seen?.length ?? 1.6;
    const usual = [0, 0.47 * length, 0.84 * length];
    this.busyUntil = now + length;
    RELOAD.forEach((part, i) => {
      const slot = `reload/${this.gun.class}/${part}`;
      if (this.reloadSlots().includes(slot)) void this.cue(slot, i ? '' : 'Reload', seen?.[part] ?? usual[i]);
    });
    this.after(length - 0.1, () => {
      this.ammo = this.size;
      this.onChange();
    });
  }
  private after(seconds: number, run: () => void) {
    const t = setTimeout(() => {
      this.later.delete(t);
      run();
    }, seconds * 1000);
    this.later.add(t);
  }

  // ---- Scenes ----

  magDump() {
    this.stop();
    this.ammo = this.size;
    this.hold();
  }
  /** Someone runs up, shoots first, and loses. */
  duel() {
    this.stop();
    this.burst = 0;
    this.ammo = this.size;
    this.onChange();
    const { every } = this;
    const gap = Math.max(this.gap, 0.05);
    const seen = this.watcher?.comes(audioTime(), 1.7) ?? false;
    this.watcher?.theirs(audioTime() + 1.8);
    if (!seen) for (let i = 0; i < 6; i++) void this.cue('footsteps', i ? '' : 'Footsteps', i * 0.29, 0.5 + i * 0.1);
    for (let i = 0; i < 3; i++) void this.cue(`others/${this.gun.class}`, i ? '' : 'Their gun', 1.8 + i * Math.max(gap, 0.12), 0.8);
    const shots = Math.min(this.size, 5);
    if (every) this.after(2.45, () => this.volley(audioTime() + 0.05, shots * gap, every));
    for (let i = 0; i < shots; i++) {
      const at = 2.5 + i * gap;
      const aim = i < shots - 1 ? 'chest' : 'head';
      this.after(at - 0.05, () => (every ? this.bullet(audioTime() + 0.05, aim) : this.one(audioTime() + 0.05, aim)));
      if (i < shots - 1) void this.cue('effect/body_hits', i ? '' : 'Hit', at + 0.03);
    }
    const last = 2.5 + (shots - 1) * gap;
    void this.cue('headshot', 'Headshot', last + 0.03);
    if (!seen) void this.cue('ragdoll', 'Down', last + 0.75);
  }

  /** Automatic fire for a set time, with its end. */
  private volley(at: number, seconds: number, every: number) {
    this.starts = 0;
    for (this.nextSound = at; this.nextSound < at + seconds - 0.005; this.nextSound += every) this.start(this.nextSound);
    this.end(this.nextSound);
  }

  /** Silence, right away. */
  stop() {
    this.turn++;
    this.watcher?.stop();
    this.burst = this.starts = 0;
    this.release();
    const now = audioTime();
    this.marks = this.marks.filter((m) => m.at <= now);
    this.heard = this.heard.filter((h) => h.at <= now);
    for (const h of this.heard) h.until = Math.min(h.until, now);
    this.later.forEach(clearTimeout);
    this.later.clear();
    this.playing.forEach((s) => s());
    this.playing.clear();
    this.busyUntil = 0;
    this.next = 0;
  }
}
