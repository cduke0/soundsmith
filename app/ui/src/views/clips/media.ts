// The video or recording itself, for looking around in. Cuts are not played
// from here but made by the backend, so they sound the way they are saved.

import { create } from 'zustand';
import { SOUND_TYPES } from '../../lib/files';
import { stop } from '../../lib/player';
import { attempt } from '../../lib/store';

interface Media {
  time: number;
  playing: boolean;
  /** Whether the window can play this file at all. The backend reads more kinds. */
  can: boolean;
  picture: boolean;
}
const START: Media = { time: 0, playing: false, can: true, picture: true };
export const useMedia = create<Media>(() => START);
const set = useMedia.setState;

let el: HTMLVideoElement | null = null;

export function prepare(file: string) {
  set({ ...START, picture: !SOUND_TYPES.includes(file.split('.').pop()!.toLowerCase()) });
}

/** Follows a video element. Gives a way to let go of it. */
export function connect(video: HTMLVideoElement): () => void {
  el = video;
  let frame = 0;
  const follow = () => {
    set({ time: video.currentTime });
    if (!video.paused) frame = requestAnimationFrame(follow);
  };
  const on: Record<string, () => void> = {
    // The page may have been left and come back to, so carry on from the same place.
    loadedmetadata: () => {
      video.currentTime = useMedia.getState().time;
      if (!video.videoWidth) set({ picture: false });
    },
    play: () => {
      stop();
      set({ playing: true });
      follow();
    },
    pause: () => set({ playing: false }),
    error: () => set({ can: false, picture: false, playing: false }),
  };
  for (const [name, f] of Object.entries(on)) video.addEventListener(name, f);
  return () => {
    cancelAnimationFrame(frame);
    for (const [name, f] of Object.entries(on)) video.removeEventListener(name, f);
    video.pause();
    set({ playing: false });
    if (el === video) el = null;
  };
}

export function seek(time: number) {
  el?.pause();
  if (el?.readyState) el.currentTime = time;
  set({ time });
}
export const pause = () => el?.pause();
export function togglePlay() {
  if (!el || !useMedia.getState().can) return;
  const video = el;
  if (video.paused) void attempt(() => video.play());
  else video.pause();
}
