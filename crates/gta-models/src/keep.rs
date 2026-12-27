//! What the Range can ask for. The game has over 200,000 models, textures and
//! animations, and the list of them is kept on the player's disk, so only these
//! go in it.

/// The archives of the gun shop with its shooting range, and of the bunker with
/// the large one.
pub const INTERIORS: [&str; 2] = ["v_int_7.rpf", "grdlc_int_02.rpf"];

/// Props by the start of their name, next to those that an interior has.
const PROPS: [&str; 18] = [
    "prop_range_target_",
    "prop_target_",
    "prop_box_ammo",
    "prop_box_guncase",
    "prop_gun_case",
    "prop_gun_frame",
    "prop_ld_ammo",
    "prop_ear_defenders",
    "prop_dummy_01",
    // The docks, which are the place outdoors.
    "prop_container_0",
    "prop_dock_",
    "prop_worklight_0",
    "prop_generator_0",
    "prop_pallet_pile_",
    "prop_barrel_",
    "prop_ind_light_0",
    "prop_barrier_work06",
    SKYLINE,
];

/// The towers of the city as they look from far away, and their archive.
const SKYLINE: &str = "dt1_lod_slod3";
const SKYLINE_ARCHIVE: &str = "dt1_lod.rpf";

/// People by the start of their name.
const PEDS: [&str; 16] = [
    "a_m_", "a_f_", "s_m_", "s_f_", "g_m_", "g_f_", "u_m_", "u_f_", "cs_", "csb_", "ig_", "mp_m_", "mp_f_", "mp_g_",
    "hc_", "player_",
];

/// Animations by the start of their name: everything with a gun, being shot,
/// and standing around.
const CLIPS: [&str; 11] = [
    "weapons@",
    "anim@weapons@",
    "anim@ingame@move_m@zombie@",
    "combat@",
    "dam_",
    "dead",
    "get_up@",
    "reaction@",
    "move_m@generic",
    "move_f@generic",
    "amb@world_human_stand_",
];
/// The archives that those are in.
const CLIP_ARCHIVES: [&str; 9] = [
    "clip_weapons@",
    "clip_anim@",
    "clip_combat@",
    "clip_dam_",
    "clip_dead",
    "clip_get_up@",
    "clip_reaction@",
    "clip_move_",
    "clip_amb@",
];

/// Archives with nothing but vehicles or clothes for the online characters.
const WITHOUT: [&str; 6] = ["vehicle", "pedprops", "cutsobjects", "male", "overlay", "streamedpeds_mp"];

/// Archives inside others that can have any of this. Looking into all 5,000
/// of them takes minutes on a hard disk.
pub fn enter(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    let inside = |folder: &str| path.contains(folder);
    if inside("anim/ingame/") {
        return CLIP_ARCHIVES.iter().any(|a| name.starts_with(a));
    }
    name == "dlc.rpf"
        || name == "gtxd.rpf"
        || (inside("models/cdimages/") && !WITHOUT.iter().any(|w| name.contains(w)))
        || (inside("levels/gta5/") && (inside("/props/") || inside("/int_props/")))
        || INTERIORS.contains(&name)
        || name == SKYLINE_ARCHIVE
}

/// The dictionary with fine patterns that models of all kinds share.
pub const SHARED: &str = "mapdetail";

pub enum Keep {
    Yes,
    /// Only when something that is kept needs it.
    IfNeeded,
    No,
}

/// `folder` is the archive or folder that the file `name` is in.
pub fn keep(folder: &str, name: &str) -> Keep {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let starts = |list: &[&str]| list.iter().any(|s| stem.starts_with(s));
    match ending {
        "ycd" if starts(&CLIPS) => Keep::Yes,
        "ydr" | "ydd" | "yft" | "ytd" | "ytyp" if INTERIORS.contains(&folder) => Keep::Yes,
        "ydr" | "ydd" | "yft" | "ytd" => {
            if stem == SHARED || stem.starts_with("w_") || starts(&PROPS) || is_ped(stem) {
                Keep::Yes
            } else {
                Keep::IfNeeded
            }
        }
        _ => Keep::No,
    }
}

/// The online characters are left out. They have thousands of clothes.
pub fn is_ped(name: &str) -> bool {
    PEDS.iter().any(|p| name.starts_with(p)) && !name.contains("freemode")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_only_where_something_can_be() {
        for (path, want) in [
            ("models/cdimages/weapons.rpf", true),
            ("x64/models/cdimages/componentpeds_s_m_y.rpf", true),
            ("x64/models/cdimages/mpbattle_female.rpf", false),
            ("levels/gta5/vehicles.rpf", false),
            ("levels/gta5/props/lev_des/v_minigame.rpf", true),
            ("levels/gta5/interiors/v_int_7.rpf", true),
            ("levels/gta5/interiors/v_int_8.rpf", false),
            ("anim/ingame/clip_weapons@.rpf", true),
            ("anim/ingame/clip_mini@.rpf", false),
            ("dlcpacks/mpbeach/dlc.rpf", true),
        ] {
            assert_eq!(enter(path), want, "{path}");
        }
    }

    #[test]
    fn keeps_what_the_range_asks_for() {
        for (folder, name, want) in [
            ("weapons.rpf", "w_ar_carbinerifle+hi.ytd", "yes"),
            ("componentpeds_s_m_y.rpf", "s_m_y_swat_01.ydd", "yes"),
            ("streamedpeds_mp.rpf", "mp_m_freemode_01.yft", "if needed"),
            ("v_int_7.rpf", "v_7_gc_shell.ydr", "yes"),
            ("textures", "mapdetail.ytd", "yes"),
            ("v_coin_op.rpf", "prop_vend_soda_01.yft", "if needed"),
            ("clip_weapons@.rpf", "weapons@rifle@.ycd", "yes"),
            ("clip_amb@.rpf", "amb@world_human_yoga.ycd", "no"),
            ("weapons.rpf", "w_ar_carbinerifle.ymt", "no"),
        ] {
            let kept = match keep(folder, name) {
                Keep::Yes => "yes",
                Keep::IfNeeded => "if needed",
                Keep::No => "no",
            };
            assert_eq!(kept, want, "{name}");
        }
    }
}
