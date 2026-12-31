use thiserror::Error;

use super::Settings;
use crate::{Command, Editor, Group, commands};

/// These keys already do something else.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum KeyInUse {
    /// The command with this title has them.
    #[error("{0} already does “{1}”")]
    ByCommand(String, &'static str),
    /// This program always does something with them.
    #[error("{0} always does the same and can't be used")]
    ByProgram(String),
    /// The browser never gives them to a page.
    #[error("The browser keeps {0} for itself")]
    ByBrowser(String),
}

/// Keys for windows and tabs, which browsers give to no page.
const OF_BROWSERS: [&str; 6] = ["Ctrl+N", "Ctrl+T", "Ctrl+W", "Ctrl+Shift+N", "Ctrl+Shift+T", "Ctrl+Shift+W"];

/// Who has these keys, but for commands.
fn owner(group: Group, keys: &str) -> Option<KeyInUse> {
    if OF_BROWSERS.contains(&keys) {
        return Some(KeyInUse::ByBrowser(keys.to_owned()));
    }
    is_reserved(group, keys).then(|| KeyInUse::ByProgram(keys.to_owned()))
}

/// Whether these keys always do the same: they move what is selected, type a colour number or leave a place. While
/// somebody writes in the text, only what is written and the cursor need their keys.
fn is_reserved(group: Group, keys: &str) -> bool {
    let everywhere = ["Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+K"].contains(&keys);
    if group == Group::Text {
        let plain = keys.strip_prefix("Shift+").unwrap_or(keys);
        return everywhere || plain.chars().count() == 1 || plain.starts_with("Arrow") || is_for_writing(plain);
    }
    everywhere
        || keys.strip_prefix("Alt+").unwrap_or(keys).starts_with("Arrow")
        || keys.strip_prefix("Num").is_some_and(|key| matches!(key.as_bytes(), [b'0'..=b'9']))
        || ["Escape", "Tab", "Enter"].contains(&keys)
}

fn is_for_writing(keys: &str) -> bool {
    ["Tab", "Enter", "Space", "Backspace", "Delete", "Home", "End", "PageUp", "PageDown"].contains(&keys)
}

/// Whether two commands would hear the same keys. In the text and while something is moved, those of the commands for
/// that count first.
fn compete(one: &Command, other: &Command) -> bool {
    let is_alone = |command: &Command| matches!(command.group, Group::Text | Group::Moving);
    one.id != other.id && (one.group == other.group || !is_alone(one) && !is_alone(other))
}

impl Settings {
    /// The keys for a command.
    pub fn keys(&self, command: &Command) -> Vec<&str> {
        match self.keys.get(command.id) {
            Some(own) => own.iter().map(String::as_str).collect(),
            None => command.keys.to_vec(),
        }
    }

    /// The first keys of a command as people read them, for example `Ctrl Shift S`.
    pub fn first_keys(&self, command: &Command) -> Option<String> {
        Some(self.keys(command).first()?.replace('+', " "))
    }

    /// Which command these keys stand for outside of the text.
    pub fn command(&self, keys: &str, editor: &Editor) -> Option<Command> {
        let moving = self.commands(keys).find(|command| command.group == Group::Moving);
        let usual = || self.commands(keys).find(|command| !matches!(command.group, Group::Text | Group::Moving));
        moving.filter(|_| editor.is_dragging()).or_else(usual)
    }

    /// Which command for the text these keys stand for.
    pub fn text_command(&self, keys: &str) -> Option<Command> {
        self.commands(keys).find(|command| command.group == Group::Text)
    }

    fn commands(&self, keys: &str) -> impl Iterator<Item = Command> {
        commands().filter(move |command| self.keys(command).contains(&keys))
    }

    /// Lets a command have these keys and no others.
    pub fn set_keys(&mut self, command: &Command, keys: Vec<String>) -> Result<(), KeyInUse> {
        for key in &keys {
            let other = self.commands(key).find(|other| compete(command, other));
            let other = other.map(|other| KeyInUse::ByCommand(key.clone(), other.title));
            if let Some(owner) = other.or_else(|| owner(command.group, key)) {
                return Err(owner);
            }
        }
        if keys == command.keys {
            self.keys.remove(command.id);
        } else {
            self.keys.insert(command.id.to_owned(), keys);
        }
        Ok(())
    }

    /// Whether these keys stand for something.
    pub fn knows(&self, keys: &str) -> bool {
        self.commands(keys).next().is_some()
    }

    /// Gives a command its usual keys. Commands that took them go back to theirs.
    pub fn reset_keys(&mut self, command: &Command) {
        self.keys.remove(command.id);
        self.repair_keys();
    }

    /// Of commands that share a key, those with own keys go back to their usual ones.
    pub(super) fn repair_keys(&mut self) {
        let mut own: Vec<Command> = commands().filter(|command| self.keys.contains_key(command.id)).collect();
        self.keys.retain(|id, _| own.iter().any(|command| command.id == id));
        // Each one that goes back may need the keys of another one.
        let is_wrong = |settings: &Self, command: &Command, key: &str| {
            owner(command.group, key).is_some() || settings.commands(key).any(|other| compete(command, &other))
        };
        while let Some(at) = own.iter().position(|one| self.keys(one).into_iter().any(|key| is_wrong(self, one, key))) {
            self.keys.remove(own.swap_remove(at).id);
        }
    }
}
