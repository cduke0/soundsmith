// Where a shot is heard from. The workbench and the Range share it.

import { create } from 'zustand';
import type { Place } from './api';

export const PLACES: [Place, string, string][] = [
  ['close', 'Outdoors', 'You fire, outside'],
  ['indoor', 'Indoors', 'You fire, inside a building'],
  ['far', 'Far away', 'The far-off part of the shot'],
  ['suppressed', 'Suppressed', 'You fire with a suppressor on'],
];

export const usePlace = create<{ place: Place }>(() => ({ place: 'close' }));
export const setPlace = (place: Place) => usePlace.setState({ place });
export const placeName = (place: Place) => PLACES.find((p) => p[0] === place)![1];
