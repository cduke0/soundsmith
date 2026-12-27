import { convertFileSrc } from '@tauri-apps/api/core';
import { useEffect, useRef } from 'react';
import { inApp } from '../../lib/call';
import { useApp } from '../../lib/store';
import { connect, togglePlay, useMedia } from './media';
import { follow } from './state';

const address = (file: string) => (inApp ? convertFileSrc(file) : `http://127.0.0.1:7878/file?path=${encodeURIComponent(file)}`);

/** The video. It stays on the page without a picture, because it also plays the sound. */
export function Picture({ file }: { file: string }) {
  const ref = useRef<HTMLVideoElement>(null);
  const picture = useMedia((s) => s.picture);
  const volume = useApp((s) => s.settings.volume);
  useEffect(() => connect(ref.current!), [file]);
  useEffect(() => void (ref.current!.volume = volume), [volume]);
  useEffect(() => useMedia.subscribe((now, before) => {
    if (now.playing && now.time !== before.time) follow(now.time);
  }), []);
  return (
    <div className="screen clip-picture" hidden={!picture}>
      <video ref={ref} src={address(file)} preload="auto" disablePictureInPicture onClick={togglePlay} />
    </div>
  );
}
