//! People. A `.ydd` has a model for each part of them, in several versions.

use crate::drawable::{self, Drawable};
use crate::resource::View;
use anyhow::{ensure, Result};
use rage_formats::rage_joaat;
use std::collections::HashMap;

/// What the parts are called, from top to bottom.
const PARTS: [&str; 12] =
    ["head", "berd", "hair", "uppr", "lowr", "hand", "feet", "teef", "accs", "task", "decl", "jbib"];
/// How the names end: for everyone, or for one color of skin.
const ENDINGS: [&str; 3] = ["u", "r", "m"];
/// No person has more versions of one part.
const MOST_VERSIONS: usize = 40;

/// A piece of a model. Only the pieces of a person have a name.
pub type Named<'a> = (Option<String>, Drawable<'a>);

/// The first version of each part, or those that are `wanted`: `uppr` for the
/// first one, or `uppr_002_u`.
pub fn parts<'a>(view: &View<'a>, wanted: Option<&[String]>) -> Result<Vec<Named<'a>>> {
    let mut names = HashMap::new();
    for (part, version) in PARTS.iter().flat_map(|p| (0..MOST_VERSIONS).map(move |v| (p, v))) {
        for name in ENDINGS.map(|e| format!("{part}_{version:03}_{e}")) {
            names.insert(rage_joaat(&name), name);
        }
    }
    let mut there: Vec<&String> = drawable::names(view)?.iter().filter_map(|n| names.get(n)).collect();
    there.sort();
    let mut chosen: Vec<&String> = Vec::new();
    for part in PARTS {
        let first = there.iter().copied().find(|n| n.starts_with(part));
        match wanted {
            None => chosen.extend(first),
            Some(all) => {
                chosen.extend(first.filter(|_| all.iter().any(|w| w.eq_ignore_ascii_case(part))));
                let exact = |n: &&String| n.starts_with(part) && all.iter().any(|w| w.eq_ignore_ascii_case(n));
                chosen.extend(there.iter().copied().filter(exact));
            }
        }
    }
    chosen.dedup();
    ensure!(!chosen.is_empty(), "it has none of these parts");
    let hashes: Vec<u32> = chosen.iter().map(|n| rage_joaat(n)).collect();
    let models = drawable::read_many(view, &|hash| hashes.contains(&hash))?;
    Ok(models.into_iter().map(|(hash, model)| (names.get(&hash).cloned(), model)).collect())
}
