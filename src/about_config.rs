//! Reading the preference list the way `about:config` shows it.
//!
//! Firefox's advanced settings page is a filterable list: type "timeout" and
//! only the preferences whose name or value contains it remain, with the
//! changed ones marked. This is that list, over `prefs::Prefs`, with the search
//! rules a person expects: no search shows everything, a search that matches
//! nothing says so, and the order is stable so nothing jumps about while
//! typing.

use crate::prefs::{Prefs, Value};

/// One row of the list, ready for the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    /// The value as a line of text, the way it would be typed into the filter.
    pub value: String,
    /// Where it came from: the default, or the person's own choice.
    pub changed: bool,
    /// The kind, so the screen can draw a switch as a switch.
    pub kind: crate::prefs::Kind,
}

/// The whole list, in name order.
pub fn all_rows(prefs: &Prefs) -> Vec<Row> {
    prefs
        .names()
        .into_iter()
        .filter_map(|name| row_for(prefs, &name))
        .collect()
}

/// One row, or None if the preference does not exist.
pub fn row_for(prefs: &Prefs, name: &str) -> Option<Row> {
    let value = prefs.get(name)?;
    Some(Row {
        name: name.trim().to_ascii_lowercase(),
        value: value.display(),
        changed: prefs.is_changed(name),
        kind: value.value_kind(),
    })
}

/// The rows that match what was typed.
///
/// The match is case-insensitive and looks at the name first, because that is
/// what a person usually remembers. When the name does not contain the search,
/// the value is tried too, so "Wikipedia" finds `browser.search.engine`.
///
/// `only_changed` keeps just the rows the person has changed, which is how
/// someone finds what they altered months ago.
pub fn filtered(prefs: &Prefs, search: &str, only_changed: bool) -> Vec<Row> {
    let needle = search.trim().to_ascii_lowercase();
    all_rows(prefs)
        .into_iter()
        .filter(|row| !only_changed || row.changed)
        .filter(|row| {
            needle.is_empty()
                || row.name.contains(&needle)
                || row.value.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// A line for the top of the list: how many rows are on show.
pub fn count_line(rows: &[Row], search: &str, changed_total: usize) -> String {
    let kept = rows.len();
    if search.trim().is_empty() {
        let changed = if changed_total == 0 {
            "nothing changed from the defaults".to_string()
        } else if changed_total == 1 {
            "1 changed from the defaults".to_string()
        } else {
            format!("{changed_total} changed from the defaults")
        };
        format!("{kept} settings, {changed}")
    } else if kept == 0 {
        "nothing matches that".to_string()
    } else if kept == 1 {
        "1 match".to_string()
    } else {
        format!("{kept} matches")
    }
}

/// Read a value typed into the list. Returns None when the text is not a
/// usable value of the kind that preference holds, so a half-typed number is
/// refused rather than stored as something odd.
pub fn value_from_text(kind: crate::prefs::Kind, text: &str) -> Option<Value> {
    let t = text.trim();
    match kind {
        crate::prefs::Kind::Switch => match t.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(Value::Switch(true)),
            "false" | "0" | "no" | "off" => Some(Value::Switch(false)),
            _ => None,
        },
        crate::prefs::Kind::Number => t.parse::<i64>().ok().map(Value::Number),
        crate::prefs::Kind::Text => Some(Value::Text(text.to_string())),
    }
}

/// A sentence for a number preference that has bounds, e.g.
/// "between 3 and 120". Empty for anything else.
pub fn bounds_line(name: &str) -> String {
    match crate::prefs::Bounds::of(name) {
        Some((low, high)) => format!("between {low} and {high}"),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::{shipped, Kind};

    #[test]
    fn with_no_search_every_setting_is_listed() {
        let p = shipped();
        let rows = filtered(&p, "", false);
        assert_eq!(rows.len(), p.names().len());
        assert!(rows.len() > 20, "the shipped list should be a real list");
        // In name order, so nothing jumps about.
        let mut sorted = rows.clone();
        sorted.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(rows, sorted);
    }

    #[test]
    fn a_search_finds_a_name() {
        let p = shipped();
        let rows = filtered(&p, "timeout", false);
        assert!(rows.iter().any(|r| r.name == "network.timeout_seconds"));
        assert!(rows.iter().all(|r| r.name.contains("timeout") || r.value.contains("timeout")));
    }

    #[test]
    fn a_search_can_find_a_value_too() {
        let p = shipped();
        // The engine's name is a value, not part of any pref name.
        let rows = filtered(&p, "duckduckgo", false);
        assert!(!rows.is_empty());
        assert!(rows.iter().any(|r| r.name == "browser.search.engine"));
    }

    #[test]
    fn the_search_does_not_care_about_case_or_space() {
        let p = shipped();
        let a = filtered(&p, "TIMEOUT", false);
        let b = filtered(&p, "  timeout  ", false);
        assert_eq!(a, b);
        assert!(!a.is_empty());
    }

    #[test]
    fn a_search_that_matches_nothing_says_so() {
        let p = shipped();
        let rows = filtered(&p, "zzzzz.not.a.thing", false);
        assert!(rows.is_empty());
        assert_eq!(count_line(&rows, "zzzzz", 0), "nothing matches that");
    }

    #[test]
    fn only_changed_shows_just_what_the_person_altered() {
        let mut p = shipped();
        assert!(filtered(&p, "", true).is_empty());
        p.set("network.timeout_seconds", 45);
        p.set("browser.reader.justify", true);
        let rows = filtered(&p, "", true);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.changed));
        assert!(rows.iter().any(|r| r.name == "browser.reader.justify"));
    }

    #[test]
    fn the_count_line_reads_as_english() {
        let p = shipped();
        let rows = filtered(&p, "", false);
        let line = count_line(&rows, "", 0);
        assert!(line.ends_with("nothing changed from the defaults"), "{line}");

        let mut p2 = shipped();
        p2.set("network.timeout_seconds", 45);
        let rows = filtered(&p2, "", false);
        assert!(count_line(&rows, "", 1).contains("1 changed from the defaults"));

        let one = filtered(&p, "max_page_kb", false);
        assert_eq!(count_line(&one, "max_page_kb", 0), "1 match");
    }

    #[test]
    fn a_value_typed_by_hand_is_read_for_its_kind() {
        assert_eq!(value_from_text(Kind::Switch, " true "), Some(Value::Switch(true)));
        assert_eq!(value_from_text(Kind::Switch, "OFF"), Some(Value::Switch(false)));
        assert_eq!(value_from_text(Kind::Switch, "maybe"), None);
        assert_eq!(value_from_text(Kind::Number, " 42 "), Some(Value::Number(42)));
        assert_eq!(value_from_text(Kind::Number, "4.5"), None);
        assert_eq!(value_from_text(Kind::Number, "soon"), None);
        assert_eq!(
            value_from_text(Kind::Text, "  spaced  "),
            Some(Value::Text("  spaced  ".to_string()))
        );
    }

    #[test]
    fn a_row_marks_where_its_value_came_from() {
        let mut p = shipped();
        let before = row_for(&p, "network.timeout_seconds").unwrap();
        assert!(!before.changed);
        assert_eq!(before.value, "20");
        assert_eq!(before.kind, Kind::Number);

        p.set("network.timeout_seconds", 45);
        let after = row_for(&p, "network.timeout_seconds").unwrap();
        assert!(after.changed);
        assert_eq!(after.value, "45");
    }

    #[test]
    fn a_preference_that_does_not_exist_has_no_row() {
        let p = shipped();
        assert!(row_for(&p, "not.a.pref").is_none());
    }

    #[test]
    fn the_bounds_line_explains_a_number_and_says_nothing_for_others() {
        assert_eq!(bounds_line("network.timeout_seconds"), "between 3 and 120");
        assert_eq!(bounds_line("browser.search.engine"), "");
    }
}
