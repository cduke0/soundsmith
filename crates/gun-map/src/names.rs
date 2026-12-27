//! Names players know guns by.

const NAMES: &[(&str, &str)] = &[
    ("ADVANCEDRIFLE", "Advanced Rifle"),
    ("APPISTOL", "AP Pistol"),
    ("ASSAULTRIFLE", "Assault Rifle"),
    ("ASSAULTSHOTGUN", "Assault Shotgun"),
    ("ASSAULTSMG", "Assault SMG"),
    ("AUTOSHOTGUN", "Sweeper Shotgun"),
    ("BATTLERIFLE", "Battle Rifle"),
    ("BULLPUPRIFLE", "Bullpup Rifle"),
    ("BULLPUPSHOTGUN", "Bullpup Shotgun"),
    ("CARBINERIFLE", "Carbine Rifle"),
    ("CERAMICPISTOL", "Ceramic Pistol"),
    ("COMBATMG", "Combat MG"),
    ("COMBATPDW", "Combat PDW"),
    ("COMBATPISTOL", "Combat Pistol"),
    ("COMBATSHOTGUN", "Combat Shotgun"),
    ("COMPACTLAUNCHER", "Compact Grenade Launcher"),
    ("COMPACTRIFLE", "Compact Rifle"),
    ("DBSHOTGUN", "Double Barrel Shotgun"),
    ("DOUBLEACTION", "Double-Action Revolver"),
    ("EMPLAUNCHER", "Compact EMP Launcher"),
    ("FIREWORK", "Firework Launcher"),
    ("FLAREGUN", "Flare Gun"),
    ("GADGETPISTOL", "Perico Pistol"),
    ("GRENADELAUNCHER", "Grenade Launcher"),
    ("GUSENBERG", "Gusenberg Sweeper"),
    ("HEAVYPISTOL", "Heavy Pistol"),
    ("HEAVYRIFLE", "Heavy Rifle"),
    ("HEAVYSHOTGUN", "Heavy Shotgun"),
    ("HEAVYSNIPER", "Heavy Sniper"),
    ("HOMINGLAUNCHER", "Homing Launcher"),
    ("MACHINEPISTOL", "Machine Pistol"),
    ("MARKSMANPISTOL", "Marksman Pistol"),
    ("MARKSMANRIFLE", "Marksman Rifle"),
    ("MG", "MG"),
    ("MICROSMG", "Micro SMG"),
    ("MILITARYRIFLE", "Military Rifle"),
    ("MINIGUN", "Minigun"),
    ("MINISMG", "Mini SMG"),
    ("MUSKET", "Musket"),
    ("NAVYREVOLVER", "Navy Revolver"),
    ("PISTOL", "Pistol"),
    ("PISTOL50", "Pistol .50"),
    ("PISTOLXM3", "WM 29 Pistol"),
    ("PRECISIONRIFLE", "Precision Rifle"),
    ("PUMPSHOTGUN", "Pump Shotgun"),
    ("RAILGUN", "Railgun"),
    ("RAILGUNXM3", "Coil Railgun"),
    ("RAYCARBINE", "Unholy Hellbringer"),
    ("RAYMINIGUN", "Widowmaker"),
    ("RAYPISTOL", "Up-n-Atomizer"),
    ("REVOLVER", "Heavy Revolver"),
    ("RPG", "RPG"),
    ("SAWNOFFSHOTGUN", "Sawed-Off Shotgun"),
    ("SMG", "SMG"),
    ("SNIPERRIFLE", "Sniper Rifle"),
    ("SNOWLAUNCHER", "Snowball Launcher"),
    ("SNSPISTOL", "SNS Pistol"),
    ("SPECIALCARBINE", "Special Carbine"),
    ("STRICKLER", "El Strickler"),
    ("STUNGUN", "Stun Gun"),
    ("STUNGUN_MP", "Stun Gun (Online)"),
    ("TACTICALRIFLE", "Service Carbine"),
    ("TECPISTOL", "Tactical SMG"),
    ("VINTAGEPISTOL", "Vintage Pistol"),
];

/// Vehicle and unused weapons that share a group with real guns.
const HIDDEN: &[&str] = &[
    "AIR_DEFENCE_GUN",
    "AIRSTRIKE_ROCKET",
    "ARENA_HOMING_MISSILE",
    "ARENA_MACHINE_GUN",
    "GRENADELAUNCHER_SMOKE",
    "PASSENGER_ROCKET",
    "REMOTESNIPER",
    "STINGER",
    "TRANQUILIZER",
    "VEHICLE_ROCKET",
];

pub fn is_hidden(id: &str) -> bool {
    HIDDEN.contains(&id.trim_start_matches("WEAPON_"))
}

pub fn display(id: &str) -> String {
    let key = id.trim_start_matches("WEAPON_");
    let (base, suffix) = match key.strip_suffix("_MK2") {
        Some(b) => (b, " Mk II"),
        None => (key, ""),
    };
    match NAMES.iter().find(|(k, _)| *k == base) {
        Some((_, name)) => format!("{name}{suffix}"),
        None => key.replace('_', " "),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::display("WEAPON_PISTOL_MK2"), "Pistol Mk II");
        assert_eq!(super::display("WEAPON_NEW_THING"), "NEW THING");
        assert!(super::is_hidden("WEAPON_STINGER"));
    }
}
