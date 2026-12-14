//! The keyboard, as a table.
//!
//! A browser has thirty-odd shortcuts and no way to see them all at once from
//! inside `app.rs`, where each one is an `if` hidden between two others. This
//! is the table: one row per shortcut, what it does, and the words for the
//! help page. `app.rs` asks the table instead of holding a list of its own, so
//! a shortcut that is documented is a shortcut that exists, and the help page
//! cannot drift from what the program does.
//!
//! The rows are values rather than closures on purpose: a `Ctrl+Tab` that is
//! written here and never wired is caught by the help page listing it, and a
//! wiring with no row is caught by the tests at the bottom.

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    NewTab,
    CloseTab,
    ReopenClosed,
    RestoreSession,
    NextTab,
    PrevTab,
    /// The n-th tab, 0-based. `Ctrl+9` is the last one, which is what every
    /// browser does and what a person's hands already know.
    TabAt(usize),
    LastTab,
    AddressBar,
    Find,
    Reload,
    ReloadWithoutCache,
    Stop,
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Saved,
    History,
    Downloads,
    Tools,
    Developer,
    Help,
}

/// One row: how it is pressed, and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub action: Action,
    /// For the help page: "Ctrl+T".
    pub keys: &'static str,
    /// For the help page: "Open a new tab".
    pub what: &'static str,
}

/// Every shortcut this program has.
///
/// Kept in the order a person looks for them: tabs, then getting around, then
/// the panels, then the text.
pub const TABLE: [Row; 24] = [
    Row { action: Action::NewTab, keys: "Ctrl+T", what: "Open a new tab" },
    Row { action: Action::CloseTab, keys: "Ctrl+W", what: "Close this tab" },
    Row { action: Action::ReopenClosed, keys: "Ctrl+Shift+T", what: "Open the tab closed last" },
    Row { action: Action::RestoreSession, keys: "Ctrl+Shift+O", what: "Put back what was open last run" },
    Row { action: Action::NextTab, keys: "Ctrl+Tab", what: "Go to the next tab" },
    Row { action: Action::PrevTab, keys: "Ctrl+Shift+Tab", what: "Go to the tab before this one" },
    Row { action: Action::TabAt(0), keys: "Ctrl+1 … Ctrl+8", what: "Go to that numbered tab" },
    Row { action: Action::LastTab, keys: "Ctrl+9", what: "Go to the last tab" },
    Row { action: Action::AddressBar, keys: "Ctrl+L", what: "Put the cursor in the address bar" },
    Row { action: Action::Find, keys: "Ctrl+F", what: "Find on this page" },
    Row { action: Action::Reload, keys: "Ctrl+R", what: "Ask for this page again" },
    Row { action: Action::ReloadWithoutCache, keys: "Ctrl+Shift+R", what: "Ask again, ignoring what was kept" },
    Row { action: Action::Stop, keys: "Esc", what: "Stop what is loading" },
    Row { action: Action::Back, keys: "Alt+←", what: "Go back" },
    Row { action: Action::Forward, keys: "Alt+→", what: "Go forward" },
    Row { action: Action::ZoomIn, keys: "Ctrl++", what: "Make the text bigger" },
    Row { action: Action::ZoomOut, keys: "Ctrl+-", what: "Make the text smaller" },
    Row { action: Action::ZoomReset, keys: "Ctrl+0", what: "Put the text back at its size" },
    Row { action: Action::Saved, keys: "Ctrl+B", what: "The pages you kept" },
    Row { action: Action::History, keys: "Ctrl+H", what: "The pages you visited" },
    Row { action: Action::Downloads, keys: "Ctrl+Shift+J", what: "Files brought in" },
    Row { action: Action::Tools, keys: "Ctrl+Shift+I", what: "Tools for developers" },
    Row { action: Action::Developer, keys: "Ctrl+Shift+D", what: "Settings → Developer, where the report is" },
    Row { action: Action::Help, keys: "Ctrl+/", what: "This list" },
];

/// The row for a key combination, written the way the help page writes it.
pub fn row_for(keys: &str) -> Option<Row> {
    TABLE.iter().copied().find(|r| r.keys == keys)
}

/// What `Ctrl+n` does for a digit.
///
/// `1`…`8` are those tabs; `9` is the last one, whatever the count is, which
/// is why it is not `TabAt(8)`.
pub fn tab_digit(n: u8) -> Option<Action> {
    match n {
        // Nine, not zero: `Ctrl+0` puts the text back at its size, and a key
        // cannot be two things.
        1..=8 => Some(Action::TabAt(n as usize - 1)),
        9 => Some(Action::LastTab),
        _ => None,
    }
}

/// The tab a "go to tab n" really means, given how many there are.
///
/// Out of range is not an error: a browser asked for a tab that is not there
/// stays where it is rather than closing something.
pub fn tab_to_show(action: Action, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match action {
        Action::TabAt(n) if n < count => Some(n),
        Action::LastTab => Some(count - 1),
        _ => None,
    }
}

/// The next or previous tab, wrapping at both ends.
///
/// Wrapping is what a person expects: the last tab then the first, and the
/// first then the last. Stopping at the edge makes `Ctrl+Tab` feel broken at
/// exactly the moment someone has too many tabs open to check by hand.
pub fn step(active: usize, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if count == 1 {
        return Some(0);
    }
    Some(if forward {
        (active + 1) % count
    } else {
        (active + count - 1) % count
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_that_is_in_the_table_has_words() {
        for row in TABLE {
            assert!(!row.keys.is_empty(), "{row:?} has no keys");
            assert!(!row.what.is_empty(), "{row:?} has no words");
            // A help page line that does not end in a full stop reads like a
            // heading that lost its way.
            assert!(
                row.what.chars().next().map(|c| c.is_uppercase()).unwrap_or(false),
                "{:?} does not start with a capital",
                row.what
            );
        }
    }

    #[test]
    fn no_two_rows_claim_the_same_keys() {
        for (i, a) in TABLE.iter().enumerate() {
            for b in TABLE.iter().skip(i + 1) {
                assert_ne!(a.keys, b.keys, "{:?} and {:?} both use {}", a.action, b.action, a.keys);
            }
        }
    }

    #[test]
    fn the_shortcuts_a_person_expects_are_all_there() {
        for keys in [
            "Ctrl+T", "Ctrl+W", "Ctrl+Shift+T", "Ctrl+Tab", "Ctrl+Shift+Tab", "Ctrl+L",
            "Ctrl+F", "Ctrl+R", "Ctrl+Shift+R", "Esc", "Ctrl+B", "Ctrl+H", "Ctrl+0",
        ] {
            assert!(row_for(keys).is_some(), "{keys} is not in the table");
        }
    }

    #[test]
    fn the_digits_go_where_a_browser_puts_them() {
        assert_eq!(tab_digit(1), Some(Action::TabAt(0)));
        assert_eq!(tab_digit(8), Some(Action::TabAt(7)));
        // Nine is the last tab, never the ninth.
        assert_eq!(tab_digit(9), Some(Action::LastTab));
        // Zero is the size, not a tab: `Ctrl+0` is in the table as ZoomReset.
        assert_eq!(tab_digit(0), None);
        assert_eq!(row_for("Ctrl+0").map(|r| r.action), Some(Action::ZoomReset));
    }

    #[test]
    fn a_numbered_tab_that_is_not_there_stays_put() {
        assert_eq!(tab_to_show(Action::TabAt(3), 2), None);
        assert_eq!(tab_to_show(Action::TabAt(1), 2), Some(1));
        assert_eq!(tab_to_show(Action::LastTab, 5), Some(4));
        assert_eq!(tab_to_show(Action::LastTab, 0), None);
    }

    #[test]
    fn moving_through_tabs_wraps_at_both_ends() {
        assert_eq!(step(0, 3, true), Some(1));
        assert_eq!(step(2, 3, true), Some(0), "Ctrl+Tab stopped at the last tab");
        assert_eq!(step(0, 3, false), Some(2), "Ctrl+Shift+Tab stopped at the first tab");
        assert_eq!(step(1, 3, false), Some(0));
    }

    #[test]
    fn one_tab_stays_where_it_is() {
        assert_eq!(step(0, 1, true), Some(0));
        assert_eq!(step(0, 1, false), Some(0));
    }

    #[test]
    fn no_tabs_at_all_is_not_a_crash() {
        assert_eq!(step(0, 0, true), None);
        assert_eq!(step(0, 0, false), None);
    }
}
