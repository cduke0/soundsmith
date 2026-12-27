// The places a gun can be fired in. Models are named, not included: they are
// read from the player's own game. Positions are the game's, in metres, z up.

import { Color, Vector3 } from 'three';
import type { Lamp } from './light';

export type Placed = [name: string, x: number, y: number, z: number, heading?: number];

export interface Setting {
  models: Placed[];
  /** Where the player stands: on the floor. */
  stand: [x: number, y: number, z: number];
  /** The direction they face, as the game counts it: 0 is north, 90 is west. */
  face: number;
  lamps: Lamp[];
  /** The box that is lit, seen from the player: right, up, back. */
  lit: { from: Vector3; size: Vector3; step: number; bounce: number };
  haze: Color;
  thick: [fade: number, glow: number];
  wet: number;
  /** Lamps with shadows, from the player: right, up, back. */
  spots: { at: Vector3; to: Vector3; colour: Color; power: number; angle: number; shadow: boolean; beam: number }[];
  /** How far away the target stands. */
  target: number;
  /** Under the open sky: ground, rain, and the light of the clouds from above and below. */
  open: { above: Color; below: Color; skyline: Placed | null } | null;
}

const WARM = new Color(1, 0.74, 0.48);
const COLD = new Color(0.62, 0.8, 1);

/** The shooting range under a bunker: a tunnel of rock, a hundred metres long. */
const POLES: [number, number, number][] = [
  [45.31, -34.26, 350], [37.5, -29.47, 293], [42.74, -50.14, 351], [33.13, -48.46, 294], [39.7, -69.38, 330], [30.38, -66.71, 315],
  [35.55, -90.36, 343], [26.4, -89.34, 315], [34.47, -107.52, 315], [23.2, -106.62, 315], [28.76, -124.22, 352], [19.18, -127.63, 315],
];
export const BUNKER: Setting = {
  models: [
    ['gr_bunker_shell', 43.44, 17.16, 3.4], ['gr_shooter_blends', 47.3, -66.96, 6.1], ['gr_lane_markings', 32.88, -80.8, 1.88], ['gr_grdlc_int_02_192', 35.77, -75.61, 4.22],
    ['gr_grdlc_int_02_203', 42.13, -26.16, 2.3], ['gr_shooter_bits', 41.41, -25.29, 1.88, 350], ['gr_gun_rocks', 37.24, -16.82, 2.05], ['gr_rock_angleshoot', 23.2, -130.24, 4.15],
    ['gr_elecbox_cradleshooter', 34.83, -103.59, 2.51, 79],
    ...POLES.flatMap(([x, y, h]): Placed[] => [['gr_lamps_floor025', x, y, 2.11, h], ['gr_lamps_ns034', x + 0.07, y - 0.07, 2.91, h]]),
  ],
  stand: [40.9, -29.6, 1.88],
  face: 170,
  lamps: POLES.map(([x, y], i) => ({ from: new Vector3(x + 0.07, y - 0.07, 2.4), to: new Vector3(x + 0.07, y - 0.07, 3.45), colour: i % 4 < 2 ? WARM : COLD, power: 26, reach: 26 })),
  lit: { from: new Vector3(-9, -0.4, -112), size: new Vector3(18, 6.4, 124), step: 0.42, bounce: 0.05 },
  haze: new Color(0.006, 0.0065, 0.0075),
  thick: [0.016, 0.02],
  wet: 1,
  spots: [
    // Over the target: the one bright place in the tunnel.
    { at: new Vector3(0.5, 3.05, -6.4), to: new Vector3(-0.05, 0, -8.1), colour: new Color(1, 0.93, 0.82), power: 70, angle: 0.6, shadow: true, beam: 0.16 },
    // Behind the player's shoulder: a shine on the gun.
    { at: new Vector3(1.5, 2.75, 0.7), to: new Vector3(0.05, 1.2, -0.9), colour: new Color(0.72, 0.86, 1), power: 30, angle: 0.5, shadow: false, beam: 0 },
    { at: new Vector3(-1.5, 2.3, -1.6), to: new Vector3(0.1, 1.35, -0.45), colour: new Color(1, 0.72, 0.45), power: 7, angle: 0.6, shadow: false, beam: 0 },
  ],
  target: 7.5,
  open: null,
};

/** The docks at night, in the rain. Put together from the game's own containers and cranes. */
const STACKS: Placed[] = [
  // On the left.
  ['prop_container_01c', -5.6, 1.2, 0], ['prop_container_01e', -5.6, 1.2, 2.82], ['prop_container_01a', -5.55, 13.7, 0, 180], ['prop_container_01d', -5.75, 13.9, 2.82], ['prop_container_01f', -5.5, 14.2, 5.64],
  ['prop_container_03a', -5.6, 23.8, 0], ['prop_container_01b', -5.7, 34.4, 0], ['prop_container_01e', -5.6, 34.2, 2.82, 180], ['prop_container_01d', -5.6, 47.2, 0], ['prop_container_01a', -5.6, 47, 2.82],
  // On the right.
  ['prop_container_01d', 5.6, -1.25, 0], ['prop_container_01b', 5.65, -1.2, 2.82, 180], ['prop_container_03b', 5.6, 8.4, 0], ['prop_container_01f', 5.6, 18.6, 0], ['prop_container_01c', 5.5, 18.4, 2.82, 180], ['prop_container_01a', 5.75, 18.7, 5.64],
  ['prop_container_01e', 5.6, 31.2, 0, 180], ['prop_container_01d', 5.6, 43.8, 0], ['prop_container_01c', 5.7, 44, 2.82],
  // Across the end.
  ['prop_container_01b', 1.2, 62, 0, 90], ['prop_container_01f', 0.6, 62, 2.82, 90],
];
export const DOCKS: Setting = {
  models: [
    ...STACKS,
    ['prop_dock_rtg_01', 0.4, 54, 0, 90], ['prop_dock_crane_02', -48, 128, 0, 60], ['prop_dock_crane_02', 34, 150, 0, 110], ['prop_dock_crane_02', 92, 170, 0, 80],
    ['prop_generator_03b', -3.1, 11.2, 0, 205], ['prop_worklight_03b', 3.3, 14.2, 0.08, 215], ['prop_worklight_03b', -3.5, 27.5, 0.08, 150],
    ['prop_pallet_pile_02', 3.55, 11.2, 0.06, 12], ['prop_barrel_pile_03', -3.4, 7.7, 0, 40], ['prop_barrel_01a', 3.6, 6.3, 0.43], ['prop_barrel_01a', 3.75, 5.5, 0.43, 70],
    ['prop_barrier_work06a', 2.2, 23, 0, 8], ['prop_barrier_work06a', -1.4, 23.4, 0, 176],
    ['prop_ind_light_02b', -9, 24, 0], ['prop_ind_light_02b', 9.4, 38, 0], ['prop_ind_light_01a', 24, 84, 0], ['prop_ind_light_01a', -26, 96, 0],
  ],
  stand: [0, 0, 0],
  face: 0,
  lamps: [
    // The two work lights, the generator's mast, and the tall lamps over the rows.
    { from: new Vector3(3.2, 13.9, 2.75), to: new Vector3(3.2, 13.9, 2.75), colour: COLD, power: 34, reach: 20 },
    { from: new Vector3(-3.4, 27.2, 2.75), to: new Vector3(-3.4, 27.2, 2.75), colour: COLD, power: 40, reach: 24 },
    { from: new Vector3(-3.1, 11.2, 4.1), to: new Vector3(-3.1, 11.2, 4.1), colour: new Color(1, 0.88, 0.7), power: 26, reach: 20 },
    { from: new Vector3(-9, 24, 14.6), to: new Vector3(-9, 24, 14.6), colour: WARM, power: 150, reach: 46 },
    { from: new Vector3(9.4, 38, 14.6), to: new Vector3(9.4, 38, 14.6), colour: WARM, power: 170, reach: 46 },
    { from: new Vector3(0, 60, 9), to: new Vector3(0, 60, 9), colour: WARM, power: 90, reach: 40 },
    { from: new Vector3(24, 84, 27), to: new Vector3(24, 84, 27), colour: COLD, power: 260, reach: 60 },
    { from: new Vector3(-26, 96, 27), to: new Vector3(-26, 96, 27), colour: WARM, power: 260, reach: 60 },
  ],
  lit: { from: new Vector3(-13, -0.4, -70), size: new Vector3(26, 17, 82), step: 0.62, bounce: 0.08 },
  haze: new Color(0.011, 0.015, 0.024),
  thick: [0.0062, 0.011],
  wet: 1,
  spots: [
    { at: new Vector3(3.9, 5.2, -2.6), to: new Vector3(-0.3, 0.7, -7.7), colour: new Color(0.82, 0.9, 1), power: 90, angle: 0.42, shadow: true, beam: 0 },
    { at: new Vector3(1.9, 3.4, 1.2), to: new Vector3(0.1, 1.2, -0.9), colour: new Color(0.7, 0.84, 1), power: 62, angle: 0.5, shadow: false, beam: 0 },
    { at: new Vector3(-3.1, 4.1, -11.2), to: new Vector3(0, 0.9, -7), colour: new Color(1, 0.86, 0.66), power: 90, angle: 0.55, shadow: false, beam: 0.05 },
  ],
  target: 7.5,
  open: { above: new Color(0.05, 0.062, 0.09), below: new Color(0.016, 0.015, 0.014), skyline: ['dt1_lod_slod3', 60, 1050, 120, 0] },
};
