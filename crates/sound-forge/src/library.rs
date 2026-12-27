//! The sounds that come with the app, as slider settings. No audio is stored.

use crate::{models, Builtin, Recipe};
use sound_engine::Kind;

/// Name, what it sounds like, model, sound number, and every slider in percent,
/// in the order the model lists them.
pub struct Row(pub &'static str, &'static str, pub &'static str, u32, pub [u8; 10]);

pub struct Shelf {
    pub kind: Kind,
    group: Option<&'static str>,
    /// How many takes each sound has. Bodies and feet would sound like a machine with one.
    takes: u32,
    pub rows: &'static [Row],
}

impl Row {
    fn recipe(&self, take: u32) -> Recipe {
        let params = models::find(self.2).map_or(&[][..], |m| m.params);
        let values = params.iter().zip(self.4).map(|(p, v)| (p.key.to_string(), v as f32 / 100.0)).collect();
        Recipe { model: self.2.to_string(), seed: self.3 * 8 + take, values }
    }
}

pub fn build() -> Vec<Builtin> {
    let make = |s: &'static Shelf| {
        s.rows.iter().map(|r| Builtin {
            kind: s.kind,
            group: s.group,
            name: r.0,
            about: r.1,
            takes: (0..s.takes).map(|t| r.recipe(t)).collect(),
        })
    };
    SHELVES.iter().flat_map(make).collect()
}

const SHOT: &str = "gunshot";
const HUSH: &str = "suppressed";
const BEAM: &str = "energy";
const TUBE: &str = "launcher";
const HEAD: &str = "headshot";
const HIT: &str = "impact";
const FALL: &str = "ragdoll";
const STEP: &str = "footstep";
const MAG: &str = "mag";
const RACK: &str = "slide";
const PUMP: &str = "pump";

pub static SHELVES: &[Shelf] = &[
    Shelf { kind: Kind::Guns, group: Some("pistols"), takes: 1, rows: PISTOLS },
    Shelf { kind: Kind::Guns, group: Some("smgs"), takes: 1, rows: SMGS },
    Shelf { kind: Kind::Guns, group: Some("rifles"), takes: 1, rows: RIFLES },
    Shelf { kind: Kind::Guns, group: Some("shotguns"), takes: 1, rows: SHOTGUNS },
    Shelf { kind: Kind::Guns, group: Some("snipers"), takes: 1, rows: SNIPERS },
    Shelf { kind: Kind::Guns, group: Some("machine_guns"), takes: 1, rows: MACHINE_GUNS },
    Shelf { kind: Kind::Guns, group: Some("launchers"), takes: 1, rows: LAUNCHERS },
    Shelf { kind: Kind::Guns, group: Some("suppressed"), takes: 1, rows: SUPPRESSED },
    Shelf { kind: Kind::Guns, group: Some("energy"), takes: 1, rows: ENERGY },
    Shelf { kind: Kind::Headshots, group: None, takes: 1, rows: HEADSHOTS },
    Shelf { kind: Kind::Hits, group: None, takes: 3, rows: HITS },
    Shelf { kind: Kind::Ragdoll, group: None, takes: 3, rows: FALLS },
    Shelf { kind: Kind::Footsteps, group: None, takes: 6, rows: STEPS },
    Shelf { kind: Kind::Reloads, group: Some("magazines"), takes: 1, rows: MAGAZINES },
    Shelf { kind: Kind::Reloads, group: Some("bolts"), takes: 1, rows: BOLTS },
    Shelf { kind: Kind::Reloads, group: Some("pumps"), takes: 1, rows: PUMPS },
];

/// Size, crack, body, thump, mechanical, brightness, grit, room, tail, length.
/// The guns down to `MACHINE_GUNS` all have these.
#[rustfmt::skip]
const PISTOLS: &[Row] = &[
    Row("Clean Nine", "Everyday pistol, crisp and even", SHOT, 1001, [28, 62, 52, 42, 18, 52, 38, 12, 34, 34]),
    Row("Pocket Snap", "Tiny dry snap, gone at once", SHOT, 2, [4, 78, 30, 12, 6, 66, 30, 4, 0, 14]),
    Row("Street Nine", "Pistol shot bouncing off shopfronts", SHOT, 6003, [30, 64, 55, 44, 22, 50, 45, 22, 62, 46]),
    Row("Paper Cutter", "Thin and sharp, cuts through any mix", SHOT, 4, [10, 96, 18, 6, 3, 88, 28, 0, 4, 8]),
    Row("Brass Tap", "Light shot with a slide you can count", SHOT, 1005, [20, 48, 40, 26, 86, 56, 26, 8, 8, 28]),
    Row("Duty Carry", "Full, rounded service pistol", SHOT, 118, [38, 42, 78, 46, 24, 34, 42, 12, 40, 46]),
    Row("Hand Cannon", "Oversized pistol with a push in the chest", SHOT, 748, [58, 74, 78, 82, 34, 46, 66, 16, 58, 52]),
    Row("Old Revolver", "Round boom with no slide behind it", SHOT, 16142, [44, 48, 68, 74, 0, 26, 30, 8, 52, 64]),
    Row("Snub Nose", "Short barrel, all flash and bark", SHOT, 4941, [24, 88, 62, 34, 2, 74, 72, 14, 18, 26]),
    Row("Indoor Range", "Hard slap off concrete lanes", SHOT, 10, [30, 66, 52, 46, 26, 56, 42, 92, 4, 40]),
    Row("Stairwell", "Pistol with walls on every side", SHOT, 1914, [26, 54, 58, 40, 18, 42, 48, 74, 40, 66]),
    Row("Night Watch", "Dull service pistol two streets over", SHOT, 12, [34, 14, 56, 50, 4, 10, 22, 26, 70, 58]),
    Row("Tin Rattle", "Cheap gun with loose parts", SHOT, 2995, [14, 58, 34, 18, 94, 72, 58, 10, 10, 36]),
    Row("Chrome", "Polished snap with weight under it", SHOT, 1014, [32, 84, 60, 62, 40, 70, 34, 10, 26, 30]),
    Row("Velvet Nine", "Soft edges, easy on the ears", SHOT, 15, [26, 24, 58, 40, 8, 30, 10, 16, 20, 34]),
    Row("Gate Crash", "Blown-out pistol, nearly all distortion", SHOT, 2016, [30, 70, 82, 56, 20, 60, 100, 18, 22, 30]),
    Row("Night Stand", "Small pistol in a carpeted bedroom", SHOT, 3001, [16, 42, 44, 36, 26, 30, 24, 46, 0, 22]),
    Row("Parade Blank", "All flash, no weight", SHOT, 3002, [22, 82, 8, 2, 12, 68, 16, 6, 34, 24]),
    Row("Long Slide", "Target pistol, clean with a slow slide", SHOT, 3003, [34, 70, 34, 34, 72, 60, 12, 8, 30, 42]),
    Row("Rain Coat", "Damp, dark pistol in a downpour", SHOT, 6004, [32, 30, 48, 58, 10, 8, 34, 20, 46, 52]),
    Row("Subway Nine", "Pistol echoing down a tunnel", SHOT, 9005, [28, 58, 50, 52, 14, 38, 36, 88, 64, 82]),
    Row("Gold Plated", "Big, bright and showy", SHOT, 3006, [48, 92, 66, 60, 48, 86, 44, 18, 44, 46]),
    Row("Cracked Grip", "Worn pistol, rough through the middle", SHOT, 3007, [26, 46, 86, 28, 60, 42, 84, 12, 14, 32]),
    Row("Derringer", "Tiny barrel with a surprising thump", SHOT, 3008, [6, 72, 36, 88, 0, 40, 42, 6, 10, 16]),
    Row("Magnum Opus", "Revolver boom with a long roll", SHOT, 3009, [64, 66, 66, 88, 0, 32, 44, 6, 90, 80]),
    Row("Rooftop", "Pistol over the city, wide and open", SHOT, 5010, [24, 74, 32, 24, 16, 62, 24, 0, 88, 58]),
];

#[rustfmt::skip]
const SMGS: &[Row] = &[
    Row("Stapler", "Dry, quick and mechanical", SHOT, 20, [16, 60, 36, 18, 78, 54, 36, 4, 0, 10]),
    Row("Zipper", "Light and fast with a bright edge", SHOT, 154, [12, 76, 42, 20, 14, 80, 44, 6, 6, 14]),
    Row("Little Hornet", "Small, angry and all midrange", SHOT, 22, [14, 56, 88, 14, 22, 58, 78, 6, 8, 20]),
    Row("Typewriter", "Old drum gun, chunky and even", SHOT, 852, [34, 30, 72, 40, 70, 22, 40, 20, 30, 38]),
    Row("Compact Rip", "Tight and fast with real weight", SHOT, 24, [36, 66, 84, 70, 24, 40, 70, 6, 10, 20]),
    Row("Hallway", "Close quarters, hard walls", SHOT, 1025, [26, 62, 56, 40, 28, 52, 50, 72, 8, 28]),
    Row("Back Alley", "Quick shot with a long alley behind it", SHOT, 149, [22, 60, 46, 48, 22, 44, 44, 30, 74, 34]),
    Row("Rubber Band", "Soft snap with almost no body", SHOT, 27, [18, 40, 14, 22, 10, 48, 12, 4, 4, 8]),
    Row("Sewing Machine", "All action, barely any bang", SHOT, 28, [10, 26, 22, 10, 100, 60, 20, 6, 0, 12]),
    Row("Nine Storm", "Dense wall of sound for fast guns", SHOT, 32, [26, 74, 90, 36, 44, 44, 88, 16, 32, 34]),
    Row("Low Rider", "Heavy, dark and slow for its size", SHOT, 153, [40, 36, 70, 84, 26, 20, 54, 10, 24, 40]),
    Row("Glass Rain", "Very bright, thin and sparkly", SHOT, 31, [8, 90, 26, 10, 20, 100, 40, 22, 18, 22]),
    Row("Popcorn", "Light little pops, very short", SHOT, 3011, [2, 52, 60, 16, 4, 44, 10, 2, 0, 6]),
    Row("Hot Rivet", "Hard pops with a loud bolt", SHOT, 3012, [28, 86, 54, 28, 92, 70, 66, 6, 4, 18]),
    Row("Cold Storage", "Submachine gun in a tiled room", SHOT, 3013, [18, 70, 40, 26, 26, 74, 32, 86, 0, 42]),
    Row("Soft Serve", "Round and gentle, made for long bursts", SHOT, 3014, [30, 20, 64, 56, 14, 24, 8, 10, 12, 28]),
    Row("Buzz Cut", "Bright, rough and very short", SHOT, 3015, [14, 80, 70, 8, 8, 90, 96, 2, 0, 8]),
    Row("Freight Lift", "Boxy burst inside a steel lift", SHOT, 7016, [32, 44, 80, 54, 54, 34, 58, 66, 0, 36]),
    Row("Side Street", "Small gun with a late echo", SHOT, 5017, [16, 66, 28, 34, 18, 56, 34, 10, 84, 48]),
];

#[rustfmt::skip]
const RIFLES: &[Row] = &[
    Row("Fieldman", "Balanced rifle that fits anywhere", SHOT, 1052, [50, 72, 58, 60, 30, 50, 46, 12, 56, 44]),
    Row("Dry Carbine", "Close, hard and free of echo", SHOT, 1032, [46, 82, 50, 62, 34, 58, 52, 6, 2, 18]),
    Row("Canyon", "Rifle rolling between far walls", SHOT, 861, [60, 84, 40, 68, 14, 58, 28, 6, 98, 76]),
    Row("Whip Crack", "Sharp snap with little behind it", SHOT, 43, [42, 100, 22, 24, 16, 76, 34, 4, 40, 26]),
    Row("Iron Lung", "Thick midrange and a long breath", SHOT, 2044, [56, 46, 92, 68, 20, 34, 60, 16, 40, 62]),
    Row("Desert Bark", "Hard, sandy and wide open", SHOT, 4907, [48, 92, 58, 70, 26, 84, 76, 2, 60, 44]),
    Row("Block War", "Rifle between tower blocks", SHOT, 1872, [46, 66, 66, 76, 22, 42, 60, 62, 84, 54]),
    Row("Punch Card", "Short and square, easy to count", SHOT, 47, [40, 64, 48, 72, 44, 44, 60, 4, 0, 12]),
    Row("Cold Steel", "Bright, clean and metallic", SHOT, 48, [50, 90, 30, 52, 76, 82, 22, 14, 36, 40]),
    Row("Basement Rifle", "Painfully close walls", SHOT, 911, [48, 74, 60, 64, 26, 50, 62, 96, 10, 46]),
    Row("Long Walk", "Rifle heard from far away", SHOT, 1122, [54, 10, 50, 62, 0, 12, 20, 14, 90, 70]),
    Row("Battle Worn", "Rough, overdriven and dirty", SHOT, 2070, [54, 66, 78, 62, 48, 54, 96, 14, 54, 42]),
    Row("Tall Grass", "Soft, open and natural", SHOT, 954, [48, 50, 42, 54, 12, 48, 10, 2, 62, 54]),
    Row("Marching Order", "Heavy rifle with a slow bolt", SHOT, 789, [54, 54, 40, 58, 100, 36, 20, 4, 60, 56]),
    Row("Short Fuse", "Stubby barrel, big flash", SHOT, 54, [44, 100, 84, 66, 12, 80, 92, 6, 40, 24]),
    Row("Deep Six", "Low, round and weighty", SHOT, 1091, [66, 50, 64, 92, 14, 24, 36, 8, 52, 50]),
    Row("Red Dot", "Tight, modern and sharp", SHOT, 7018, [44, 94, 62, 50, 38, 64, 44, 6, 14, 24]),
    Row("Timberline", "Rifle rolling through a forest", SHOT, 3019, [52, 56, 40, 64, 18, 34, 18, 24, 82, 88]),
    Row("Concrete Ear", "Rifle in a bare garage", SHOT, 3020, [52, 80, 44, 56, 20, 66, 48, 84, 36, 72]),
    Row("Rust Belt", "Loose old rifle, rough and loud", SHOT, 6021, [46, 60, 80, 58, 88, 40, 86, 8, 34, 40]),
    Row("Plain Bread", "Even and simple, nothing sticks out", SHOT, 3022, [44, 46, 48, 46, 34, 46, 26, 10, 22, 32]),
    Row("Blue Sky", "Open air, bright and light", SHOT, 3023, [42, 78, 24, 34, 20, 88, 8, 0, 72, 60]),
    Row("Warehouse", "Wide hall with a slap off the walls", SHOT, 3024, [50, 62, 54, 82, 30, 46, 38, 70, 58, 60]),
    Row("Monsoon", "Low end and wash, hardly any snap", SHOT, 3025, [60, 18, 62, 94, 6, 16, 48, 34, 76, 74]),
    Row("Nail Driver", "Hard, narrow and quick", SHOT, 3026, [36, 98, 40, 40, 58, 52, 74, 0, 0, 6]),
    Row("Frozen Lake", "Cold crack with a very long tail", SHOT, 4027, [56, 98, 12, 44, 8, 90, 12, 0, 100, 96]),
    Row("Tar Pit", "Thick, slow and dark", SHOT, 3028, [64, 22, 98, 80, 16, 10, 72, 14, 26, 66]),
    Row("First Light", "Soft rifle far across a field", SHOT, 3029, [40, 16, 26, 40, 0, 26, 4, 6, 86, 82]),
];

#[rustfmt::skip]
const SHOTGUNS: &[Row] = &[
    Row("Barn Door", "Wide, heavy and honest", SHOT, 36, [74, 66, 76, 80, 8, 48, 56, 14, 56, 48]),
    Row("Sawn Short", "Loud mess from a short barrel", SHOT, 1204, [62, 84, 94, 76, 6, 66, 90, 16, 40, 40]),
    Row("Split Oak", "Dry crack and a deep thud", SHOT, 62, [70, 90, 48, 88, 8, 44, 40, 4, 8, 22]),
    Row("Farmhouse", "Old double barrel over open fields", SHOT, 120, [72, 48, 72, 68, 0, 30, 32, 4, 86, 62]),
    Row("Kickback", "All push, little snap", SHOT, 64, [78, 28, 74, 98, 12, 22, 52, 8, 36, 44]),
    Row("Lobby", "Shotgun in a marble hall", SHOT, 65, [64, 80, 60, 70, 8, 62, 44, 100, 30, 66]),
    Row("Riot Call", "Tight, modern and punchy", SHOT, 906, [58, 78, 70, 74, 36, 52, 66, 10, 16, 28]),
    Row("Gravel Throat", "Coarse and torn up", SHOT, 28067, [66, 60, 96, 70, 14, 58, 100, 12, 48, 46]),
    Row("Slug Line", "One hard, focused hit", SHOT, 69, [78, 96, 48, 96, 20, 30, 44, 6, 36, 32]),
    Row("Double Door", "Two barrels at once, all push", SHOT, 3030, [88, 60, 88, 94, 4, 36, 64, 10, 34, 54]),
    Row("Clay Pigeon", "Light sporting gun, short and bright", SHOT, 3031, [52, 88, 56, 48, 12, 78, 34, 4, 22, 24]),
    Row("Boat House", "Shotgun between wooden walls", SHOT, 3032, [68, 48, 66, 84, 10, 28, 38, 68, 16, 48]),
    Row("Demolition", "Everything turned up", SHOT, 40033, [92, 98, 98, 98, 28, 62, 98, 22, 60, 58]),
    Row("Cork Board", "Dull, dry thump", SHOT, 3034, [76, 12, 60, 86, 6, 12, 22, 2, 0, 20]),
    Row("Swamp Gun", "Dark boom over open water", SHOT, 3035, [80, 40, 58, 92, 0, 18, 28, 0, 94, 86]),
];

#[rustfmt::skip]
const SNIPERS: &[Row] = &[
    Row("Mile Marker", "Huge crack and a very long roll", SHOT, 1008, [82, 96, 62, 74, 10, 48, 44, 8, 100, 88]),
    Row("Ridge Line", "Clean shot over open hills", SHOT, 78, [72, 94, 36, 64, 24, 70, 14, 0, 84, 70]),
    Row("Cathedral", "Big rifle in a vast stone space", SHOT, 2160, [74, 70, 72, 62, 8, 32, 40, 92, 78, 94]),
    Row("Black Powder", "Old, smoky and slow", SHOT, 1283, [72, 10, 84, 76, 0, 14, 30, 6, 48, 82]),
    Row("Bolt Thrower", "Sharp shot with a heavy bolt", SHOT, 1162, [68, 84, 54, 64, 92, 48, 44, 8, 58, 44]),
    Row("Quiet Exit", "Long gun, short echo", SHOT, 75, [74, 90, 56, 72, 12, 46, 50, 6, 10, 24]),
    Row("Sky Splitter", "Enormous blast that shakes the floor", SHOT, 76, [100, 86, 86, 100, 10, 40, 78, 8, 78, 80]),
    Row("Thin Air", "High, cold and whip-like", SHOT, 77, [60, 100, 30, 42, 10, 78, 26, 0, 92, 70]),
    Row("Glacier", "Thin crack, then ages of echo", SHOT, 3036, [70, 88, 6, 30, 0, 56, 6, 0, 100, 100]),
    Row("Bell Tower", "Long rifle fired from inside stone", SHOT, 3037, [66, 78, 50, 58, 34, 60, 26, 76, 70, 76]),
    Row("Lead Weight", "Deep, dark and over quickly", SHOT, 3038, [92, 56, 78, 98, 14, 16, 46, 4, 6, 34]),
    Row("Paper Target", "Neat, dry and precise", SHOT, 3039, [62, 100, 34, 58, 32, 58, 18, 2, 6, 18]),
    Row("Storm Front", "Rough blast that rolls like thunder", SHOT, 3040, [94, 74, 80, 90, 4, 26, 88, 12, 96, 90]),
    Row("Steel Gate", "Loud bolt over a ringing crack", SHOT, 3041, [64, 92, 42, 46, 98, 84, 50, 22, 32, 48]),
];

#[rustfmt::skip]
const MACHINE_GUNS: &[Row] = &[
    Row("Chain Gang", "Steady, heavy and dirty", SHOT, 38965, [62, 56, 76, 72, 74, 36, 88, 10, 46, 34]),
    Row("Belt Drive", "Loud belt and bolt over a solid shot", SHOT, 813, [58, 52, 64, 62, 96, 50, 58, 8, 44, 34]),
    Row("Trench Line", "Old heavy gun in open mud", SHOT, 82, [68, 48, 76, 74, 40, 30, 60, 4, 78, 56]),
    Row("Pressure Cooker", "Tight, dense and relentless", SHOT, 117, [54, 70, 84, 66, 30, 52, 100, 10, 10, 22]),
    Row("Door Gunner", "Big gun inside a metal box", SHOT, 84, [66, 60, 58, 80, 46, 58, 60, 78, 42, 42]),
    Row("Iron Rain", "Bright and violent", SHOT, 85, [52, 98, 62, 64, 38, 94, 90, 10, 62, 36]),
    Row("Slow Grinder", "Low, thick and patient", SHOT, 13077, [80, 34, 84, 90, 66, 32, 76, 10, 50, 50]),
    Row("Bipod", "Clean, controlled and weighty", SHOT, 2106, [70, 72, 46, 76, 40, 40, 34, 4, 54, 36]),
    Row("Jackhammer", "Short, hard and mechanical", SHOT, 3042, [50, 78, 58, 80, 100, 44, 78, 2, 0, 12]),
    Row("Diesel", "Low, rough and steady", SHOT, 3043, [74, 26, 90, 78, 50, 18, 92, 6, 20, 36]),
    Row("Bunker", "Heavy gun in a concrete box", SHOT, 3044, [64, 68, 70, 86, 32, 38, 48, 94, 18, 56]),
    Row("Tin Roof", "Bright rattle over a thin shot", SHOT, 3045, [40, 70, 20, 26, 100, 100, 54, 16, 28, 28]),
    Row("Long Burst", "Smooth and even, made for holding down", SHOT, 3046, [56, 38, 56, 60, 28, 42, 20, 6, 30, 26]),
    Row("Hot Barrel", "Dirty and loud, short on bass", SHOT, 3047, [44, 84, 88, 20, 42, 72, 100, 4, 24, 26]),
];

/// Size, tube pop, blast, rocket, roar, thump, mechanical, brightness, tail, length.
#[rustfmt::skip]
const LAUNCHERS: &[Row] = &[
    Row("Rocket Rush", "Hollow pop, then a rocket tearing off", TUBE, 90, [62, 62, 60, 88, 66, 64, 20, 52, 52, 66]),
    Row("Tube Pop", "Grenade tube with a round, hollow note", TUBE, 91, [36, 96, 22, 0, 0, 56, 34, 34, 24, 24]),
    Row("Thunder Pipe", "Deep launch with a long rumble", TUBE, 92, [88, 70, 78, 40, 92, 96, 14, 26, 74, 78]),
    Row("Sky Flare", "Light pop and a fizzing climb", TUBE, 93, [14, 66, 14, 82, 4, 14, 10, 88, 20, 70]),
    Row("Mortar Pit", "Low thud from a wide barrel", TUBE, 94, [96, 84, 66, 0, 10, 100, 26, 14, 58, 46]),
    Row("Back Blast", "Hot air first, everything else after", TUBE, 718, [58, 22, 100, 52, 48, 62, 12, 62, 44, 36]),
    Row("Drum Launcher", "Quick pop with a heavy action", TUBE, 96, [44, 82, 44, 0, 0, 62, 94, 46, 14, 16]),
    Row("Party Popper", "Small round pop, nothing after it", TUBE, 3048, [4, 88, 30, 0, 0, 20, 8, 84, 0, 6]),
    Row("Harbour Gun", "Deep tube over open water", TUBE, 3049, [84, 60, 48, 0, 26, 84, 6, 18, 100, 88]),
    Row("Cold Launch", "Air first, then the motor lights", TUBE, 3050, [40, 40, 84, 64, 10, 28, 30, 70, 30, 80]),
    Row("Tracer Climb", "Thin rocket racing upwards", TUBE, 3051, [26, 30, 26, 100, 18, 26, 0, 74, 62, 54]),
    Row("Bank Vault", "Big steel parts around a dull thump", TUBE, 3052, [76, 46, 38, 0, 14, 78, 100, 30, 22, 32]),
];

/// Size, pop, hiss, thump, mechanical, can ring, bullet crack, brightness, room, length.
#[rustfmt::skip]
const SUPPRESSED: &[Row] = &[
    Row("Whisper", "Barely more than a breath", HUSH, 100, [14, 10, 40, 12, 12, 10, 0, 36, 6, 22]),
    Row("Library Card", "Soft pop and a polite click", HUSH, 1247, [22, 34, 26, 30, 58, 16, 0, 44, 12, 24]),
    Row("Pillow Talk", "Muffled thud with no edge", HUSH, 102, [34, 62, 8, 66, 10, 4, 0, 8, 14, 36]),
    Row("Steam Valve", "More gas than gun", HUSH, 103, [30, 26, 100, 24, 20, 22, 8, 72, 14, 56]),
    Row("Tin Can", "Hollow tube ringing after each shot", HUSH, 104, [26, 50, 30, 34, 30, 96, 6, 54, 16, 44]),
    Row("Night Shift", "Quiet rifle, bullet still cracking", HUSH, 105, [62, 58, 44, 58, 40, 26, 78, 52, 48, 46]),
    Row("Black Van", "Tight, heavy and very close", HUSH, 106, [46, 84, 34, 84, 46, 20, 24, 38, 4, 26]),
    Row("Silent Bolt", "Quiet shot, loud hands", HUSH, 150, [40, 24, 22, 30, 100, 14, 4, 62, 18, 30]),
    Row("Velvet Rope", "Round and smooth, hardly any gas", HUSH, 3053, [28, 48, 12, 48, 6, 8, 0, 24, 22, 40]),
    Row("Paper Bag", "Dry, hollow pop", HUSH, 3054, [18, 78, 52, 16, 4, 0, 0, 66, 0, 14]),
    Row("Cold Can", "Bright metal ring over a small shot", HUSH, 4055, [36, 40, 46, 22, 22, 88, 12, 88, 8, 34]),
    Row("Ghost Rifle", "Bullet snapping past, gun nowhere", HUSH, 3056, [70, 16, 24, 30, 10, 10, 100, 60, 64, 60]),
    Row("Air Rifle", "Puff and click, no more", HUSH, 3057, [8, 30, 74, 4, 44, 26, 0, 80, 2, 10]),
    Row("Wet Towel", "Heavy, soft and flat", HUSH, 3058, [56, 70, 18, 92, 14, 0, 6, 2, 10, 30]),
    Row("Subsonic", "Slow, heavy bullet with a deep push", HUSH, 4059, [80, 54, 34, 78, 28, 36, 0, 30, 34, 58]),
    Row("Machine Shop", "Parts working hard around a small pop", HUSH, 3060, [42, 36, 62, 40, 90, 60, 18, 50, 40, 42]),
];

/// Pitch, sweep, buzz, crack, thump, sparks, flutter, grit, tail, length.
#[rustfmt::skip]
const ENERGY: &[Row] = &[
    Row("Ion Slap", "Short falling zap with a real snap", BEAM, 110, [44, 62, 30, 62, 52, 34, 10, 40, 16, 22]),
    Row("Coil Whip", "Fast bright drop, sparks flying", BEAM, 111, [72, 84, 44, 40, 22, 78, 20, 36, 22, 26]),
    Row("Plasma Cough", "Low, thick and fuzzy", BEAM, 112, [18, 44, 92, 26, 76, 46, 14, 82, 20, 40]),
    Row("Star Dock", "Slow fall with a wide echo", BEAM, 113, [50, 100, 16, 8, 34, 40, 72, 14, 70, 84]),
    Row("Bug Zapper", "Crackling and nasty", BEAM, 114, [60, 30, 100, 30, 14, 100, 62, 66, 10, 30]),
    Row("Rail Song", "Massive crack around a deep tone", BEAM, 115, [8, 78, 40, 96, 100, 56, 24, 70, 66, 62]),
    Row("Laser Tag", "Light toy zap", BEAM, 4061, [82, 70, 8, 4, 6, 10, 0, 6, 4, 14]),
    Row("Arc Welder", "Loud electric tearing", BEAM, 3062, [40, 14, 88, 48, 30, 100, 28, 94, 14, 44]),
    Row("Deep Space", "Very low note falling for ages", BEAM, 3063, [6, 92, 24, 4, 68, 16, 8, 22, 92, 100]),
    Row("Power Drill", "Fast repeats on a rough note", BEAM, 3064, [34, 24, 74, 22, 42, 40, 100, 58, 6, 36]),
    Row("Bubble Gun", "Soft, round and wobbly", BEAM, 3065, [64, 48, 0, 0, 26, 0, 84, 0, 18, 30]),
    Row("Static Shock", "One dry electric snap", BEAM, 3066, [90, 40, 66, 76, 10, 86, 0, 60, 0, 2]),
    Row("Hover Cannon", "Big slow pulse with real weight", BEAM, 3067, [22, 64, 56, 52, 94, 26, 46, 44, 48, 54]),
    Row("Dial Tone", "Steady note, hardly any fall", BEAM, 5068, [56, 2, 34, 16, 20, 6, 38, 30, 12, 48]),
];

/// Ding, pitch, metal, crunch, wet, punch, snap, room, grit, length.
#[rustfmt::skip]
const HEADSHOTS: &[Row] = &[
    Row("Dink", "Short bright metal tick", HEAD, 10304, [74, 64, 46, 10, 0, 28, 58, 6, 22, 18]),
    Row("Coin Toss", "A coin hitting stone", HEAD, 1561, [86, 82, 50, 0, 0, 8, 46, 12, 12, 36]),
    Row("Chapel", "Low bell with a long ring", HEAD, 4202, [92, 10, 4, 4, 0, 40, 26, 40, 20, 92]),
    Row("Helmet Pop", "Steel shell taking the hit", HEAD, 203, [62, 34, 78, 44, 0, 66, 52, 14, 44, 30]),
    Row("Wine Glass", "Clear, high and fragile", HEAD, 204, [90, 92, 8, 6, 0, 0, 30, 18, 6, 62]),
    Row("Walnut", "Dry crack, nothing else", HEAD, 1324, [0, 40, 40, 100, 0, 26, 64, 6, 40, 12]),
    Row("Wet Crunch", "Bone and everything behind it", HEAD, 3206, [4, 30, 50, 82, 86, 58, 30, 8, 42, 44]),
    Row("Melon", "Soft, heavy and wet", HEAD, 1207, [0, 20, 50, 26, 100, 88, 14, 6, 36, 46]),
    Row("Anvil", "Hard clang with weight", HEAD, 4501, [84, 22, 92, 14, 0, 78, 60, 16, 56, 44]),
    Row("Spark Plug", "Tiny electric tick", HEAD, 2209, [40, 100, 84, 12, 0, 0, 100, 2, 52, 4]),
    Row("Crown", "Bright ring with a crack on top", HEAD, 10392, [78, 58, 28, 58, 0, 30, 60, 16, 26, 50]),
    Row("Frying Pan", "Flat, loud and a bit silly", HEAD, 211, [88, 26, 66, 2, 0, 52, 70, 10, 48, 52]),
    Row("Bottle Cap", "Light tinny flick", HEAD, 24526, [66, 78, 72, 18, 0, 4, 52, 4, 30, 10]),
    Row("Knuckle", "Blunt knock with a small snap", HEAD, 213, [0, 50, 50, 34, 0, 96, 34, 4, 50, 16]),
    Row("High Score", "Clean, friendly ding", HEAD, 1595, [96, 70, 0, 0, 0, 10, 10, 20, 0, 46]),
    Row("Broken Plate", "Smash of hard pieces", HEAD, 5422, [36, 74, 96, 94, 0, 14, 72, 14, 30, 38]),
    Row("Deep Bell", "Dark bell under a heavy knock", HEAD, 1216, [80, 0, 20, 10, 0, 90, 22, 26, 34, 70]),
    Row("Hammer Nail", "Sharp iron on iron", HEAD, 1363, [70, 48, 86, 20, 0, 44, 96, 6, 66, 14]),
    Row("Eggshell", "Light crackle, very short", HEAD, 1478, [0, 80, 40, 66, 6, 0, 40, 2, 10, 6]),
    Row("Big Gong", "Wide, rough shimmer", HEAD, 219, [94, 14, 82, 12, 0, 46, 40, 50, 30, 100]),
    Row("Silver Tap", "Soft high ring, easy to hear", HEAD, 11220, [70, 98, 12, 0, 0, 22, 14, 10, 4, 20]),
    Row("Skull Drum", "Hollow knock, then crumbs", HEAD, 4221, [14, 12, 60, 72, 14, 82, 44, 20, 46, 34]),
    Row("Skipping Round", "Ringing skip off a hard edge", HEAD, 9222, [82, 66, 100, 8, 0, 6, 78, 36, 38, 66]),
    Row("Final Word", "Ring, crack and thud at once", HEAD, 223, [70, 44, 56, 74, 34, 84, 78, 24, 86, 56]),
    Row("Triangle", "Thin, pure ring that hangs around", HEAD, 3069, [84, 100, 2, 0, 0, 0, 20, 24, 0, 88]),
    Row("Cash Drawer", "Bright ring and a rattle of bits", HEAD, 3070, [80, 72, 60, 48, 0, 16, 42, 8, 34, 32]),
    Row("Door Knock", "Knuckles on hard wood", HEAD, 4071, [2, 24, 36, 22, 0, 78, 60, 12, 18, 18]),
    Row("Cracked Bell", "Low ring that does not sit right", HEAD, 3072, [78, 30, 74, 38, 0, 30, 38, 22, 48, 74]),
    Row("Porcelain", "High, brittle and quick", HEAD, 8073, [48, 90, 30, 80, 0, 0, 66, 8, 14, 20]),
    Row("Railway Spike", "Heavy iron hit in the open", HEAD, 3074, [72, 36, 90, 24, 0, 92, 88, 32, 60, 28]),
    Row("Cherry Pop", "Wet snap, over at once", HEAD, 4075, [0, 66, 44, 48, 64, 18, 80, 0, 26, 6]),
    Row("Pinball", "Springy, bright and busy", HEAD, 8076, [90, 60, 52, 6, 0, 34, 90, 26, 28, 24]),
    Row("Hard Hat", "Dull plastic knock", HEAD, 4077, [16, 44, 60, 50, 0, 60, 48, 4, 34, 10]),
    Row("Manhole", "Big iron lid dropping shut", HEAD, 3078, [76, 6, 88, 30, 0, 100, 50, 38, 66, 60]),
    Row("Snow Bell", "Soft bell with no attack", HEAD, 3079, [74, 84, 6, 0, 0, 6, 0, 34, 0, 72]),
    Row("Thin Ice", "Fine cracks spreading out", HEAD, 3080, [10, 96, 20, 96, 4, 0, 34, 28, 6, 40]),
    Row("Tuning Fork", "One steady middle note", HEAD, 3081, [100, 46, 0, 0, 0, 4, 6, 4, 0, 80]),
    Row("Belt Buckle", "Short clink with some weight", HEAD, 3082, [56, 56, 82, 14, 0, 48, 64, 2, 40, 8]),
    Row("Pumpkin", "Hollow, soft and messy", HEAD, 8083, [0, 10, 40, 58, 74, 64, 26, 14, 22, 56]),
    Row("Circuit", "Sharp electronic blip", HEAD, 3084, [68, 88, 0, 4, 0, 0, 96, 0, 62, 2]),
    Row("Church Door", "Heavy knock in a stone hall", HEAD, 3085, [8, 18, 48, 30, 0, 88, 36, 100, 24, 70]),
    Row("Loose Change", "A handful of coins landing", HEAD, 3086, [72, 80, 64, 70, 0, 0, 26, 18, 20, 42]),
    Row("Gravestone", "Stone cracking under a hammer", HEAD, 3087, [6, 28, 54, 92, 0, 74, 92, 18, 72, 30]),
    Row("Lucky Shot", "Bright ring that cuts through a fight", HEAD, 3088, [88, 40, 26, 0, 0, 24, 30, 14, 10, 40]),
    Row("Sour Note", "Rough ring with a bite", HEAD, 4089, [82, 52, 100, 0, 0, 12, 32, 6, 90, 34]),
    Row("Raw Steak", "All slap and squelch", HEAD, 3090, [0, 38, 50, 6, 96, 52, 72, 0, 58, 24]),
    Row("Jackpot", "Huge ding that fills the mix", HEAD, 3091, [100, 34, 38, 20, 0, 58, 74, 44, 76, 58]),
    Row("Tooth Pick", "Tiny dry tick", HEAD, 3092, [0, 100, 60, 40, 0, 0, 72, 0, 0, 0]),
    Row("Copper Pot", "Round metal bong", HEAD, 3093, [86, 18, 44, 0, 0, 34, 12, 12, 14, 54]),
    Row("Last Orders", "Bar bell with a glass behind it", HEAD, 3094, [94, 64, 18, 36, 0, 14, 50, 30, 18, 78]),
];

/// Size, thud, slap, bone, wet, cloth, bounce, brightness, grit, length.
#[rustfmt::skip]
const HITS: &[Row] = &[
    Row("Body Shot", "Solid hit to the chest", HIT, 300, [48, 72, 46, 10, 4, 30, 0, 44, 38, 34]),
    Row("Vest Plate", "Hard plate under cloth", HIT, 1301, [40, 46, 84, 26, 0, 46, 0, 70, 60, 22]),
    Row("Open Palm", "Sharp slap on bare skin", HIT, 302, [16, 10, 100, 0, 4, 4, 0, 74, 26, 14]),
    Row("Meat Locker", "Heavy side of beef", HIT, 303, [84, 94, 36, 0, 30, 8, 0, 22, 34, 52]),
    Row("Rib Cage", "Thud with something giving way", HIT, 1671, [52, 64, 36, 92, 6, 18, 0, 46, 44, 36]),
    Row("Sandbag", "Dull, dry and dead", HIT, 305, [66, 88, 8, 0, 0, 36, 0, 8, 10, 28]),
    Row("Wet Work", "Close and nasty", HIT, 306, [44, 40, 40, 34, 100, 6, 0, 50, 42, 48]),
    Row("Jacket", "Mostly cloth, little weight", HIT, 307, [24, 20, 22, 0, 0, 100, 0, 62, 14, 46]),
    Row("Gut Punch", "Low hit that takes the air out", HIT, 1601, [72, 100, 26, 0, 12, 22, 0, 26, 78, 40]),
    Row("Dry Branch", "Snap first, thud after", HIT, 309, [30, 30, 30, 100, 0, 4, 0, 68, 30, 12]),
    Row("Double Knock", "Two hits in a row", HIT, 310, [42, 60, 56, 8, 0, 20, 92, 50, 40, 24]),
    Row("Pin Prick", "Small tick, easy to hear", HIT, 3625, [0, 0, 52, 46, 0, 0, 0, 100, 40, 0]),
    Row("Heavy Bag", "Deep punch with a leather smack", HIT, 4095, [78, 82, 62, 0, 0, 10, 0, 34, 48, 32]),
    Row("Raincoat Tap", "Light flick on wet cloth", HIT, 3096, [10, 14, 60, 0, 38, 76, 0, 84, 10, 18]),
    Row("Kneecap", "Hard little knock and a crack", HIT, 3097, [22, 34, 70, 74, 0, 6, 0, 58, 54, 10]),
    Row("Mud Wall", "Thick, slow and wet", HIT, 3098, [90, 76, 10, 0, 72, 14, 0, 14, 26, 64]),
    Row("Helmet Graze", "Quick scrape, hardly a hit", HIT, 3099, [28, 6, 38, 12, 0, 68, 0, 92, 62, 28]),
    Row("Drum Skin", "Round, tight and bouncy", HIT, 3100, [58, 90, 54, 0, 0, 0, 40, 40, 4, 58]),
    Row("Cut of Beef", "Slap, squelch and weight at once", HIT, 3101, [68, 58, 92, 16, 58, 0, 0, 38, 56, 40]),
    Row("Soft Pillow", "Barely a touch", HIT, 3102, [34, 48, 4, 0, 0, 54, 0, 16, 0, 24]),
    Row("Car Door", "Big flat slam", HIT, 3103, [100, 70, 78, 8, 0, 26, 24, 48, 70, 36]),
    Row("Snap Pea", "Quick crisp break", HIT, 4104, [4, 12, 14, 82, 14, 0, 0, 90, 12, 6]),
    Row("Three Piece", "Cloth, bone and a second knock", HIT, 3105, [46, 50, 44, 56, 6, 82, 72, 54, 36, 44]),
    Row("Boot Heel", "Hard stamp with a dry end", HIT, 3106, [62, 100, 74, 14, 0, 12, 0, 60, 24, 8]),
    Row("Bruiser", "Dirty, close and loud", HIT, 3107, [74, 68, 88, 30, 18, 16, 0, 30, 100, 44]),
    Row("Finger Flick", "Smallest tap there is", HIT, 3108, [0, 24, 40, 0, 0, 14, 0, 76, 0, 4]),
    Row("Leather Coat", "Creaking hide around a dull hit", HIT, 3109, [50, 38, 24, 4, 0, 96, 18, 34, 44, 60]),
    Row("Tenderiser", "Fast double smack", HIT, 3110, [36, 40, 96, 20, 24, 0, 100, 66, 66, 16]),
];

/// Weight, limbs, hard floor, cloth, gear, bone, spread, brightness, grit, length.
#[rustfmt::skip]
const FALLS: &[Row] = &[
    Row("Flour Sack", "Falls once and stays there", FALL, 400, [62, 10, 22, 30, 0, 0, 6, 26, 24, 40]),
    Row("Full Kit", "Armour and buckles hitting the floor", FALL, 401, [70, 56, 66, 40, 92, 4, 50, 56, 44, 36]),
    Row("Marble Floor", "Hard slap on polished stone", FALL, 8402, [44, 44, 100, 12, 8, 14, 34, 78, 36, 22]),
    Row("Long Tumble", "Keeps rolling after the first hit", FALL, 2709, [48, 94, 52, 56, 24, 10, 100, 48, 36, 34]),
    Row("Soft Landing", "Grass and thick cloth", FALL, 404, [46, 30, 4, 84, 4, 0, 44, 30, 8, 56]),
    Row("Dead Weight", "Very heavy, very short", FALL, 5405, [100, 16, 44, 14, 6, 4, 14, 18, 62, 48]),
    Row("Loose Limbs", "Light body, busy arms", FALL, 1745, [16, 100, 46, 44, 10, 8, 58, 62, 26, 18]),
    Row("Bone Yard", "Cracks on the way down", FALL, 3407, [46, 52, 56, 14, 4, 100, 40, 52, 44, 30]),
    Row("Empty Coat", "Hardly any body in it", FALL, 1689, [6, 22, 14, 100, 0, 0, 52, 58, 6, 40]),
    Row("Stair Fall", "Knock after knock", FALL, 3409, [58, 100, 82, 22, 36, 30, 88, 44, 64, 26]),
    Row("Curtain Call", "One clean, polite thud", FALL, 410, [36, 0, 30, 10, 0, 0, 0, 40, 18, 20]),
    Row("Crash Mat", "Big, boomy and padded", FALL, 411, [90, 40, 0, 50, 0, 0, 26, 8, 40, 88]),
    Row("Sack of Tools", "More metal than body", FALL, 12111, [40, 40, 78, 6, 100, 0, 60, 80, 54, 24]),
    Row("Slow Slump", "Slides down a wall and settles", FALL, 3112, [54, 24, 20, 92, 12, 0, 82, 22, 16, 72]),
    Row("Trapdoor", "Straight down onto hollow wood", FALL, 3113, [80, 12, 62, 8, 0, 10, 4, 34, 50, 70]),
    Row("Rag Doll", "Soft, floppy and light", FALL, 3114, [10, 76, 8, 60, 0, 0, 40, 38, 4, 28]),
    Row("Car Park", "Hard concrete, everything lands twice", FALL, 3115, [64, 72, 94, 28, 30, 18, 62, 60, 60, 40]),
    Row("Gym Floor", "Bright slap and a small bounce", FALL, 3116, [30, 60, 80, 4, 0, 0, 28, 90, 20, 14]),
    Row("Broken Chair", "Splintering on the way to the floor", FALL, 19117, [34, 88, 70, 18, 20, 86, 68, 70, 40, 20]),
    Row("Wet Laundry", "Heavy cloth dropping in a pile", FALL, 3118, [72, 34, 6, 100, 0, 0, 14, 12, 28, 50]),
    Row("Knight", "Plate armour going over", FALL, 20119, [94, 64, 90, 10, 86, 8, 76, 42, 70, 46]),
    Row("Quick Exit", "Gone before you notice", FALL, 3120, [22, 6, 54, 22, 6, 0, 0, 64, 30, 4]),
    Row("Landslide", "Low, rough and long", FALL, 3121, [88, 84, 34, 36, 40, 24, 94, 16, 82, 66]),
    Row("Paper Man", "Thin, dry and crackly", FALL, 3122, [0, 48, 38, 66, 14, 28, 20, 100, 22, 10]),
    Row("Bar Fight", "Body, glasses and furniture", FALL, 6123, [56, 66, 74, 34, 64, 60, 90, 74, 76, 30]),
    Row("Snow Drift", "Muffled drop, no edges at all", FALL, 3124, [60, 18, 0, 58, 0, 0, 32, 0, 0, 42]),
];

/// Heel, toe, hard floor, weight, loose ground, hollow, metal, rubber, brightness, roll.
#[rustfmt::skip]
const STEPS: &[Row] = &[
    Row("Clean Click", "Short hard heel, nothing else", STEP, 500, [84, 24, 96, 12, 0, 4, 0, 0, 70, 28]),
    Row("Combat Boots", "Heavy rubber on concrete", STEP, 501, [88, 56, 66, 74, 10, 14, 4, 34, 42, 48]),
    Row("Sneakers", "Light rubber on pavement", STEP, 1502, [46, 62, 42, 16, 6, 0, 0, 72, 60, 34]),
    Row("Gravel Path", "Loose stones under every step", STEP, 1778, [52, 62, 40, 40, 96, 0, 0, 18, 50, 62]),
    Row("Steel Stairs", "Grate ringing under boots", STEP, 504, [74, 58, 82, 44, 4, 10, 88, 8, 58, 40]),
    Row("Floorboards", "Hollow wood in an empty room", STEP, 505, [78, 48, 60, 56, 4, 96, 0, 14, 34, 52]),
    Row("Carpet Sneak", "Barely there", STEP, 3765, [36, 34, 0, 20, 0, 8, 0, 84, 22, 64]),
    Row("Dirt Road", "Dry earth and small stones", STEP, 507, [62, 52, 26, 48, 54, 4, 0, 40, 44, 56]),
    Row("Tap Shoes", "Two bright ticks", STEP, 508, [72, 92, 100, 0, 0, 2, 4, 0, 96, 22]),
    Row("Tile Walk", "Hard sole in a clean corridor", STEP, 2509, [70, 44, 88, 30, 0, 18, 0, 10, 56, 72]),
    Row("Big Guy", "You feel him coming", STEP, 510, [100, 40, 48, 100, 12, 40, 0, 24, 24, 44]),
    Row("Dry Leaves", "Crackle with every step", STEP, 511, [22, 34, 8, 12, 100, 0, 0, 60, 78, 84]),
    Row("Dress Shoes", "Neat leather sole on marble", STEP, 3125, [64, 66, 98, 22, 0, 8, 0, 4, 72, 58]),
    Row("Wet Pavement", "Soft slap with a splashy edge", STEP, 3126, [40, 80, 54, 26, 48, 0, 0, 48, 80, 46]),
    Row("Catwalk", "Thin metal walkway high up", STEP, 3127, [56, 74, 70, 24, 0, 34, 62, 20, 76, 54]),
    Row("Snow Boots", "Packed crunch with weight behind it", STEP, 3128, [66, 60, 6, 70, 78, 0, 0, 76, 18, 74]),
    Row("Attic", "Old boards about to give", STEP, 3129, [60, 70, 40, 34, 18, 78, 6, 28, 26, 86]),
    Row("Ladder", "Quick ring on each rung", STEP, 3130, [90, 6, 90, 10, 0, 0, 100, 0, 82, 6]),
    Row("Bare Feet", "Soft skin on a hard floor", STEP, 3131, [50, 36, 72, 8, 0, 0, 0, 66, 36, 18]),
    Row("Marching Band", "Hard, even and loud", STEP, 3132, [100, 88, 84, 62, 4, 6, 0, 6, 48, 30]),
    Row("Sandals", "Light slap, heel last", STEP, 4133, [18, 96, 58, 6, 10, 10, 0, 42, 68, 38]),
    Row("Mud Track", "Heavy, slow and dull", STEP, 3134, [72, 44, 10, 90, 34, 0, 0, 58, 6, 90]),
    Row("Shipping Box", "Boots on a hollow steel box", STEP, 3135, [80, 50, 66, 82, 0, 72, 48, 12, 30, 44]),
    Row("Library Floor", "Careful step on old wood", STEP, 8136, [30, 26, 46, 28, 0, 54, 0, 54, 48, 66]),
    Row("Gravel Drive", "Heavy boots on thick gravel", STEP, 3137, [84, 78, 52, 86, 84, 6, 0, 22, 36, 50]),
    Row("Pin Drop", "One tiny clear tick", STEP, 3138, [58, 0, 100, 0, 0, 0, 0, 0, 100, 0]),
    Row("Rooftop Run", "Fast grip on rough tar", STEP, 3139, [54, 86, 34, 44, 60, 14, 0, 50, 56, 10]),
    Row("Heavy Metal", "Big boots on thick steel", STEP, 4140, [96, 64, 94, 96, 6, 24, 80, 0, 20, 62]),
];

/// Out or in, size, metal, catch, slide, knock, rattle, brightness, grit, time.
#[rustfmt::skip]
const MAGAZINES: &[Row] = &[
    Row("Clean Pull", "Quick, neat magazine release", MAG, 600, [0, 28, 46, 78, 26, 36, 6, 62, 28, 24]),
    Row("Clean Seat", "Firm push and a crisp catch", MAG, 601, [100, 28, 46, 66, 22, 78, 6, 60, 32, 24]),
    Row("Polymer Drop", "Light plastic sliding free", MAG, 602, [0, 22, 2, 48, 48, 30, 20, 54, 14, 30]),
    Row("Polymer Slap", "Plastic knocked home with a palm", MAG, 603, [100, 24, 4, 30, 14, 96, 10, 50, 50, 18]),
    Row("Steel Drag", "Long steel magazine coming out slowly", MAG, 604, [6, 52, 88, 56, 88, 40, 26, 46, 38, 78]),
    Row("Steel Lock", "Heavy magazine that bites shut", MAG, 605, [100, 54, 90, 92, 40, 84, 16, 50, 56, 42]),
    Row("Ammo Box Off", "Big box lifted away", MAG, 606, [4, 94, 62, 44, 50, 74, 70, 26, 40, 62]),
    Row("Ammo Box On", "Big box dropped in, rounds shaking", MAG, 607, [96, 96, 58, 50, 34, 100, 82, 24, 48, 54]),
    Row("Shell In", "Single shell pushed into the tube", MAG, 1608, [92, 40, 26, 88, 58, 42, 0, 46, 24, 46]),
    Row("Tube Unload", "Something heavy sliding out", MAG, 1856, [10, 100, 36, 12, 100, 58, 8, 14, 26, 100]),
    Row("Tube Load", "Heavy round sliding home", MAG, 610, [88, 100, 40, 40, 86, 88, 4, 18, 34, 90]),
    Row("Dry Click Out", "Just the catch letting go", MAG, 3141, [0, 14, 34, 100, 0, 8, 0, 76, 10, 10]),
    Row("Dry Click In", "Just the catch biting", MAG, 4142, [100, 16, 30, 100, 0, 28, 0, 72, 12, 12]),
    Row("Gravel Mag Out", "Dirty magazine that has to be pulled", MAG, 3143, [2, 40, 40, 34, 100, 24, 48, 38, 80, 56]),
    Row("Gravel Mag In", "Dirty magazine shoved home", MAG, 3144, [98, 42, 44, 46, 76, 90, 54, 36, 86, 48]),
    Row("Drum Off", "Round drum twisted free", MAG, 3145, [8, 78, 74, 82, 36, 34, 60, 40, 30, 50]),
    Row("Drum On", "Round drum locking on", MAG, 3146, [94, 76, 78, 76, 28, 68, 66, 38, 44, 38]),
    Row("Silk Pull", "Smooth slide, hardly a click", MAG, 3147, [0, 34, 14, 22, 60, 6, 0, 30, 0, 44]),
    Row("Silk Seat", "Smooth push with a soft end", MAG, 4148, [100, 36, 12, 40, 54, 34, 0, 28, 4, 40]),
    Row("Hand Loaded", "Rounds rattling as it goes in", MAG, 3149, [90, 32, 66, 24, 44, 52, 100, 66, 36, 60]),
    Row("Fast Hands Out", "Flicked away in no time", MAG, 3150, [0, 30, 60, 60, 16, 88, 16, 70, 54, 0]),
    Row("Fast Hands In", "Slammed in without looking", MAG, 3151, [100, 32, 62, 54, 4, 100, 20, 68, 64, 0]),
    Row("Pocket Click Out", "Tiny, high and quick", MAG, 611, [0, 2, 58, 90, 8, 22, 0, 92, 22, 4]),
    Row("Pocket Click In", "Tiny tick-tack", MAG, 2612, [100, 2, 56, 96, 6, 58, 0, 94, 26, 8]),
];

/// Time, back, home, size, metal, spring, body, rattle, brightness, grit.
#[rustfmt::skip]
const BOLTS: &[Row] = &[
    Row("Quick Rack", "Short pistol slide, snappy", RACK, 620, [14, 58, 92, 18, 44, 22, 30, 8, 68, 36]),
    Row("Spring Loaded", "You can hear the spring working", RACK, 4621, [44, 44, 78, 26, 56, 100, 26, 14, 58, 26]),
    Row("Hard Rack", "Slide thrown back and let go", RACK, 622, [30, 88, 100, 36, 62, 40, 66, 22, 54, 72]),
    Row("Rifle Charge", "Charging handle pulled and released", RACK, 1828, [38, 66, 90, 52, 40, 58, 54, 30, 48, 48]),
    Row("Bolt Throw", "Slow, heavy rifle bolt", RACK, 1781, [88, 72, 84, 72, 78, 30, 46, 6, 44, 34]),
    Row("Iron Handle", "Machine gun handle, all iron", RACK, 625, [62, 80, 96, 92, 82, 62, 84, 48, 34, 66]),
    Row("Glass Snap", "One bright click", RACK, 626, [0, 6, 90, 6, 72, 0, 4, 0, 100, 20]),
    Row("Soft Release", "Slide eased forward by hand", RACK, 3152, [66, 38, 40, 24, 30, 54, 28, 4, 38, 10]),
    Row("Tin Slide", "Light, loose and rattly", RACK, 3153, [20, 64, 72, 10, 50, 30, 14, 92, 76, 44]),
    Row("Vault Bolt", "Huge bolt turning over", RACK, 3154, [100, 86, 96, 100, 94, 24, 92, 18, 22, 54]),
    Row("Lever Gun", "Two quick wooden clacks", RACK, 3155, [40, 94, 88, 46, 12, 8, 88, 10, 42, 40]),
    Row("Dry Fire", "Small click and nothing else", RACK, 3156, [0, 0, 72, 28, 14, 0, 18, 0, 72, 6]),
    Row("Belt Feed", "Cover, belt and handle", RACK, 3157, [80, 52, 82, 78, 58, 72, 70, 100, 46, 78]),
];

/// Time, back, forward, size, metal, rail, shell, body, brightness, grit.
#[rustfmt::skip]
const PUMPS: &[Row] = &[
    Row("Short Pump", "Fast and light", PUMP, 630, [10, 78, 92, 34, 36, 22, 8, 40, 62, 44]),
    Row("Farm Pump", "Old, loose and wooden", PUMP, 631, [56, 70, 80, 62, 16, 66, 46, 86, 26, 34]),
    Row("Cinema Pump", "Big slow pump with a shell falling out", PUMP, 632, [82, 90, 100, 76, 66, 52, 84, 72, 48, 68]),
    Row("Tight Pump", "Modern and dry", PUMP, 633, [30, 84, 96, 50, 54, 36, 0, 54, 74, 56]),
    Row("Street Pump", "Rough, quick and loud", PUMP, 3158, [22, 96, 100, 58, 72, 48, 24, 58, 60, 92]),
    Row("Rubber Pump", "Soft grip, muffled strokes", PUMP, 3159, [46, 54, 62, 44, 6, 78, 0, 30, 20, 12]),
    Row("Empty Tube", "Hollow pump with nothing left in it", PUMP, 3160, [64, 76, 84, 68, 40, 14, 0, 100, 38, 22]),
];
