//! Whole packs to start from, each with one clear idea.

use crate::Kit;

/// The order of guns and reloads in every plan below.
const CLASSES: [[&str; 4]; 7] = [
    ["class:pistols", "reload/pistols/mag_out", "reload/pistols/mag_in", "reload/pistols/action"],
    ["class:smgs", "reload/smgs/mag_out", "reload/smgs/mag_in", "reload/smgs/action"],
    ["class:rifles", "reload/rifles/mag_out", "reload/rifles/mag_in", "reload/rifles/action"],
    ["class:shotguns", "reload/shotguns/mag_out", "reload/shotguns/mag_in", "reload/shotguns/action"],
    ["class:snipers", "reload/snipers/mag_out", "reload/snipers/mag_in", "reload/snipers/action"],
    ["class:machine_guns", "reload/machine_guns/mag_out", "reload/machine_guns/mag_in", "reload/machine_guns/action"],
    ["class:heavy", "reload/heavy/mag_out", "reload/heavy/mag_in", "reload/heavy/action"],
];

struct Plan {
    name: &'static str,
    about: &'static str,
    /// Headshot, ragdoll and footsteps.
    hits: [&'static str; 3],
    /// Shot, magazine out, magazine in and action, for every class.
    guns: [[&'static str; 4]; 7],
}

pub fn build() -> Vec<Kit> {
    let kit = |p: &Plan| {
        let mut sounds: Vec<_> = ["headshot", "ragdoll", "footsteps"].into_iter().zip(p.hits).collect();
        sounds.extend(
            CLASSES.iter().zip(&p.guns).flat_map(|(slots, names)| slots.iter().copied().zip(names.iter().copied())),
        );
        Kit { name: p.name, about: p.about, sounds }
    };
    PLANS.iter().map(kit).collect()
}

const PLANS: &[Plan] = &[
    Plan {
        name: "Tight and Dry",
        about: "Short, clicky shots with no echo, so you can hear the whole fight",
        hits: ["Dink", "Curtain Call", "Clean Click"],
        guns: [
            ["Pocket Snap", "Pocket Click Out", "Pocket Click In", "Glass Snap"],
            ["Stapler", "Pocket Click Out", "Pocket Click In", "Quick Rack"],
            ["Dry Carbine", "Clean Pull", "Clean Seat", "Quick Rack"],
            ["Split Oak", "Clean Pull", "Shell In", "Short Pump"],
            ["Quiet Exit", "Clean Pull", "Clean Seat", "Quick Rack"],
            ["Pressure Cooker", "Clean Pull", "Clean Seat", "Hard Rack"],
            ["Tube Pop", "Polymer Drop", "Shell In", "Quick Rack"],
        ],
    },
    Plan {
        name: "Blockbuster",
        about: "Huge, heavy and cinematic, with echoes that roll away",
        hits: ["Final Word", "Stair Fall", "Combat Boots"],
        guns: [
            ["Hand Cannon", "Steel Drag", "Steel Lock", "Hard Rack"],
            ["Nine Storm", "Clean Pull", "Polymer Slap", "Hard Rack"],
            ["Battle Worn", "Steel Drag", "Steel Lock", "Rifle Charge"],
            ["Sawn Short", "Steel Drag", "Shell In", "Cinema Pump"],
            ["Sky Splitter", "Steel Drag", "Steel Lock", "Bolt Throw"],
            ["Chain Gang", "Ammo Box Off", "Ammo Box On", "Iron Handle"],
            ["Rocket Rush", "Tube Unload", "Tube Load", "Iron Handle"],
        ],
    },
    Plan {
        name: "True to Life",
        about: "Natural guns at natural weights, nothing exaggerated",
        hits: ["Walnut", "Full Kit", "Tile Walk"],
        guns: [
            ["Clean Nine", "Polymer Drop", "Clean Seat", "Quick Rack"],
            ["Compact Rip", "Polymer Drop", "Polymer Slap", "Quick Rack"],
            ["Fieldman", "Clean Pull", "Clean Seat", "Rifle Charge"],
            ["Barn Door", "Clean Pull", "Shell In", "Tight Pump"],
            ["Ridge Line", "Clean Pull", "Steel Lock", "Bolt Throw"],
            ["Bipod", "Ammo Box Off", "Ammo Box On", "Iron Handle"],
            ["Back Blast", "Tube Unload", "Tube Load", "Rifle Charge"],
        ],
    },
    Plan {
        name: "Low Profile",
        about: "Everything turned down and silenced, for long sessions",
        hits: ["Silver Tap", "Soft Landing", "Sneakers"],
        guns: [
            ["Library Card", "Polymer Drop", "Clean Seat", "Spring Loaded"],
            ["Whisper", "Polymer Drop", "Clean Seat", "Spring Loaded"],
            ["Night Shift", "Clean Pull", "Clean Seat", "Spring Loaded"],
            ["Black Van", "Polymer Drop", "Shell In", "Short Pump"],
            ["Silent Bolt", "Clean Pull", "Clean Seat", "Spring Loaded"],
            ["Pillow Talk", "Clean Pull", "Clean Seat", "Spring Loaded"],
            ["Tube Pop", "Polymer Drop", "Shell In", "Spring Loaded"],
        ],
    },
    Plan {
        name: "City Limits",
        about: "Shots that bounce between buildings before they fade",
        hits: ["Helmet Pop", "Marble Floor", "Tile Walk"],
        guns: [
            ["Street Nine", "Clean Pull", "Clean Seat", "Quick Rack"],
            ["Back Alley", "Polymer Drop", "Polymer Slap", "Quick Rack"],
            ["Block War", "Steel Drag", "Clean Seat", "Rifle Charge"],
            ["Lobby", "Clean Pull", "Shell In", "Tight Pump"],
            ["Canyon", "Steel Drag", "Steel Lock", "Bolt Throw"],
            ["Door Gunner", "Ammo Box Off", "Ammo Box On", "Iron Handle"],
            ["Thunder Pipe", "Tube Unload", "Tube Load", "Hard Rack"],
        ],
    },
    Plan {
        name: "Neon",
        about: "Energy guns and bright dings, like an arcade machine",
        hits: ["High Score", "Loose Limbs", "Tap Shoes"],
        guns: [
            ["Ion Slap", "Pocket Click Out", "Pocket Click In", "Glass Snap"],
            ["Coil Whip", "Pocket Click Out", "Pocket Click In", "Glass Snap"],
            ["Bug Zapper", "Clean Pull", "Pocket Click In", "Spring Loaded"],
            ["Plasma Cough", "Polymer Drop", "Polymer Slap", "Short Pump"],
            ["Rail Song", "Clean Pull", "Steel Lock", "Spring Loaded"],
            ["Glass Rain", "Polymer Drop", "Polymer Slap", "Glass Snap"],
            ["Star Dock", "Tube Unload", "Tube Load", "Spring Loaded"],
        ],
    },
    Plan {
        name: "Old Iron",
        about: "Revolvers, black powder and worn wood",
        hits: ["Skull Drum", "Flour Sack", "Floorboards"],
        guns: [
            ["Old Revolver", "Steel Drag", "Steel Lock", "Hard Rack"],
            ["Typewriter", "Steel Drag", "Steel Lock", "Iron Handle"],
            ["Marching Order", "Steel Drag", "Steel Lock", "Bolt Throw"],
            ["Farmhouse", "Steel Drag", "Shell In", "Farm Pump"],
            ["Black Powder", "Steel Drag", "Shell In", "Bolt Throw"],
            ["Trench Line", "Ammo Box Off", "Ammo Box On", "Iron Handle"],
            ["Mortar Pit", "Tube Unload", "Tube Load", "Iron Handle"],
        ],
    },
    Plan {
        name: "Low End",
        about: "Deep, round shots you feel in your chest",
        hits: ["Knuckle", "Dead Weight", "Big Guy"],
        guns: [
            ["Duty Carry", "Clean Pull", "Polymer Slap", "Hard Rack"],
            ["Low Rider", "Clean Pull", "Polymer Slap", "Hard Rack"],
            ["Deep Six", "Steel Drag", "Polymer Slap", "Rifle Charge"],
            ["Kickback", "Clean Pull", "Shell In", "Farm Pump"],
            ["Slug Line", "Steel Drag", "Steel Lock", "Bolt Throw"],
            ["Slow Grinder", "Ammo Box Off", "Ammo Box On", "Iron Handle"],
            ["Mortar Pit", "Tube Unload", "Tube Load", "Iron Handle"],
        ],
    },
];
