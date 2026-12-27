//! Turns a pack description into finished game files, and installs them.

pub mod audition;
pub mod backup;
pub mod build;
mod cache;
mod fit;
pub mod install;
pub mod locate;
mod notes;
pub mod open;
pub mod originals;
mod plan;
pub mod share;
pub mod source;
pub mod spec;
pub mod vanilla;

use std::sync::atomic::{AtomicUsize, Ordering};

pub use audition::{Audition, Place};
pub use build::{build, build_with, measure, FileUse, Measured, Note, NoteKind, Report};
pub use originals::Originals;
pub use source::Sources;
pub use spec::PackSpec;

/// The two files a sound pack replaces.
pub const ARCHIVES: [&str; 2] = ["WEAPONS_PLAYER.rpf", "RESIDENT.rpf"];
/// Screams and groans. Only touched by packs that change them. Whether FiveM
/// takes a changed one has not been tried in the game yet.
pub const PAIN: &str = "PAIN.rpf";
/// Every file this app may replace.
pub const MANAGED: [&str; 3] = [ARCHIVES[0], ARCHIVES[1], PAIN];

/// `resident` for `RESIDENT.rpf`.
pub(crate) fn folder_of(archive: &str) -> String {
    archive.to_lowercase().trim_end_matches(".rpf").to_string()
}

/// `Player switch` for `resident/player_switch`.
pub(crate) fn title(file: &str) -> String {
    capital(&file.rsplit('/').next().unwrap_or(file).replace('_', " "))
}

pub(crate) fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Runs `work` on every item, several at once, and keeps the order.
pub(crate) fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len());
    if threads < 2 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let worker = || {
            let mut mine = Vec::new();
            while let Some((i, item)) =
                Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, items.get(i)?)))
            {
                mine.push((i, work(item)));
            }
            mine
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    done.sort_unstable_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// The same for work that can fail. The first problem, in order, is returned.
pub(crate) fn try_parallel<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> anyhow::Result<R> + Sync,
) -> anyhow::Result<Vec<R>> {
    parallel(items, work).into_iter().collect()
}
