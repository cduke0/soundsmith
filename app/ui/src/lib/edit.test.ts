import { describe, expect, test } from 'vitest';
import type { Edit, Source } from './api';
import { dropLayer, isPlain, isStacked, PLAIN, plainEdit, slim, toSource, toVoice, voiceOf } from './edit';

const json = (x: unknown) => JSON.parse(JSON.stringify(x));

describe('slim', () => {
  test('nothing changed is nothing to write', () => expect(slim(plainEdit())).toBeUndefined());
  test('keeps only what differs', () => expect(slim({ ...PLAIN, pitch: -3, reverse: true })).toEqual({ pitch: -3, reverse: true }));
  test('knows a zero that is not the default', () => {
    // `end` and `loudness_db` are off when they are null, so 0 means something.
    expect(slim({ ...PLAIN, end: 0, loudness_db: 0 })).toEqual({ end: 0, loudness_db: 0 });
  });
});

describe('plain', () => {
  test('each copy is its own', () => {
    const e = plainEdit();
    e.pitch = 5;
    expect(PLAIN.pitch).toBe(0);
    expect(isPlain(e)).toBe(false);
    expect(isPlain(plainEdit())).toBe(true);
  });
});

describe('a source and back', () => {
  const same: [string, Source][] = [
    ['a sound alone', 'builtin:guns/Deep'],
    ['a forged sound', 'forge:{"model":"gunshot","seed":8,"values":{"crack":0.5}}'],
    ['a sound with settings', { file: 'a.wav', edit: { start: 0.2, volume_db: -3 } }],
    ['layers', { layers: [{ file: 'a.wav' }, { file: 'b.wav', at: 0.1, edit: { pitch: 2 } }] }],
    ['layers shaped as one', { layers: [{ file: 'a.wav' }, { file: 'b.wav' }], edit: { room: 0.5 } }],
    ['one layer that starts late', { layers: [{ file: 'a.wav', at: 0.3 }] }],
    ['one layer with settings for the whole', { layers: [{ file: 'a.wav', edit: { pitch: 1 } }], edit: { pitch: 1 } }],
  ];
  test.each(same)('%s', (_, source) => expect(json(toSource(toVoice(source)))).toEqual(source));

  test('is as short as it can be', () => {
    expect(toSource(toVoice({ file: 'a.wav', edit: { pitch: 0 } }))).toBe('a.wav');
    expect(toSource(toVoice({ layers: [{ file: 'a.wav', at: 0 }], edit: {} }))).toBe('a.wav');
    expect(toSource(toVoice({ layers: [{ file: 'a.wav', edit: { drive: 0.4 } }] }))).toEqual({ file: 'a.wav', edit: { drive: 0.4 } });
  });
});

describe('taking a layer out', () => {
  const two = (own: Partial<Edit>, whole: Partial<Edit>, at = 0) => toVoice({ layers: [{ file: 'a.wav' }, { file: 'b.wav', at, edit: own }], edit: whole });
  const left = (own: Partial<Edit>, whole: Partial<Edit>, at = 0) => {
    const v = two(own, whole, at);
    dropLayer(v, 0);
    expect(isStacked(v)).toBe(false);
    expect([v.layers.length, v.layers[0].file]).toEqual([1, 'b.wav']);
    return slim(v.layers[0].edit) ?? {};
  };
  test('leaves no delay that nothing shows', () => expect(left({}, {}, 0.3)).toEqual({}));
  test('gives the settings of the whole to the last one', () => expect(left({}, { room: 0.3, pitch: -2, fade_out: 0.1 })).toEqual({ room: 0.3, pitch: -2, fade_out: 0.1 }));
  test('keeps what the last one had', () => expect(left({ start: 0.1, end: 0.4, drive: 0.2 }, {})).toEqual({ start: 0.1, end: 0.4, drive: 0.2 }));
  test('adds up what adds up, as far as the knobs go', () => {
    expect(left({ volume_db: -3, bass_db: 12, drive: 0.2 }, { volume_db: -4, bass_db: 12, drive: 0.6, punch: 0.5 })).toEqual({ volume_db: -7, bass_db: 18, drive: 0.2, punch: 0.5 });
    expect(left({ pitch: -8 }, { pitch: 8 })).toEqual({});
  });
  test('backwards twice is forwards', () => {
    expect(left({ reverse: true }, { reverse: true })).toEqual({});
    expect(left({ reverse: true }, {})).toEqual({ reverse: true });
  });
  test('volume before matching the loudness does not count', () => expect(left({ volume_db: 9 }, { loudness_db: -14, volume_db: 1 })).toEqual({ loudness_db: -14, volume_db: 1 }));
  test('drops a trim of the whole, which could leave nothing', () => expect(left({}, { start: 1.2, end: 1.5 })).toEqual({}));

  test('changes nothing else while several are left', () => {
    const v = toVoice({ layers: [{ file: 'a.wav' }, { file: 'b.wav' }, { file: 'c.wav', at: 0.2 }], edit: { room: 0.3 } });
    dropLayer(v, 1);
    expect(json(toSource(v))).toEqual({ layers: [{ file: 'a.wav' }, { file: 'c.wav', at: 0.2 }], edit: { room: 0.3 } });
  });
  test('never takes the last one, or one that is not there', () => {
    const v = voiceOf('a.wav');
    dropLayer(v, 0);
    expect(v.layers).toHaveLength(1);
    const w = two({}, {});
    dropLayer(w, 5);
    expect(w.layers).toHaveLength(2);
  });
});

test('knows when only the list of layers shows everything', () => {
  const stacked = (s: Source) => isStacked(toVoice(s));
  expect([stacked('a.wav'), stacked({ file: 'a.wav', edit: { pitch: 1 } })]).toEqual([false, false]);
  expect([stacked({ layers: [{ file: 'a.wav' }, { file: 'b.wav' }] }), stacked({ layers: [{ file: 'a.wav', at: 0.1 }] }), stacked({ layers: [{ file: 'a.wav' }], edit: { room: 0.1 } })]).toEqual([true, true, true]);
});

test('a voice fills in every setting', () => {
  const v = voiceOf('a.wav', { bass_db: 4 });
  expect(v.layers).toEqual([{ file: 'a.wav', at: 0, edit: { ...PLAIN, bass_db: 4 } }]);
  expect(isPlain(v.edit)).toBe(true);
});
