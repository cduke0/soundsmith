//! Errors as the screens get them: one plain sentence, and a code for the few
//! that have a button of their own.

use pack_builder::backup::{NoOriginal, Unsure};
use pack_builder::install::{GameRunning, NeedsAdmin};
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// The game folder is protected, so the app has to run as administrator.
    NeedsAdmin,
    GameRunning,
    /// There is no copy of the game's own files, or it is not clear which ones
    /// those are. The player can choose a folder that has them.
    NoOriginals,
    NoGame,
    NotInGame,
    /// The player stopped it, so there is nothing to explain.
    Stopped,
}

#[derive(Debug)]
struct Coded {
    code: Code,
    text: String,
}

impl fmt::Display for Coded {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Coded {}

/// An error the screens can recognise.
pub fn coded(code: Code, text: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Coded { code, text: text.into() })
}

/// What the screens receive when a command fails.
#[derive(Debug, Serialize)]
pub struct Problem {
    pub message: String,
    pub code: Option<Code>,
}

impl From<&anyhow::Error> for Problem {
    fn from(e: &anyhow::Error) -> Self {
        let code = e.chain().find_map(|c| {
            let own = c.downcast_ref::<Coded>().map(|c| c.code);
            let running = c.is::<GameRunning>().then_some(Code::GameRunning);
            let originals = (c.is::<Unsure>() || c.is::<NoOriginal>()).then_some(Code::NoOriginals);
            own.or(running).or(originals).or(c.is::<NeedsAdmin>().then_some(Code::NeedsAdmin))
        });
        Problem { message: sentence(&format!("{e:#}")), code }
    }
}

/// Windows adds `(os error 3)` to its messages, which helps nobody here.
fn without_numbers(text: &str) -> String {
    let mut parts = text.split(" (os error ");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |all, p| all + p.split_once(')').map_or(p, |(_, rest)| rest))
}

/// Starts with a capital and ends with a full stop.
pub fn sentence(text: &str) -> String {
    let text = without_numbers(text.trim());
    let text = text.trim();
    let mut chars = text.chars();
    let first: String = chars.next().into_iter().flat_map(char::to_uppercase).collect();
    let end = if text.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{first}{}{end}", chars.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn codes_survive_more_words_around_them() {
        let e = Err::<(), _>(coded(Code::NoGame, "there is no game")).context("could not start").unwrap_err();
        let p = Problem::from(&e);
        assert_eq!((p.message.as_str(), p.code), ("Could not start: there is no game.", Some(Code::NoGame)));
        let e = Err::<(), _>(anyhow::Error::new(NeedsAdmin)).context("could not copy").unwrap_err();
        assert_eq!(Problem::from(&e).code, Some(Code::NeedsAdmin));
        assert_eq!(Problem::from(&GameRunning("FiveM").into()).code, Some(Code::GameRunning));
        let none = NoOriginal { name: "RESIDENT.rpf".into(), of_another_version: true };
        assert_eq!(Problem::from(&none.into()).code, Some(Code::NoOriginals));
        let p = Problem::from(&anyhow::anyhow!("why?"));
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"message":"Why?","code":null}"#);
    }
    #[test]
    fn numbers_from_windows_are_left_out() {
        assert_eq!(sentence("could not read a.wav: not there. (os error 2)"), "Could not read a.wav: not there.");
        assert_eq!(sentence("a (os error 5): b (os error 32)"), "A: b.");
    }
}
