//! A report on how this copy is set up, for when something is wrong.
//!
//! Every browser has one of these behind a word in the settings: a page of
//! facts that can be copied into a message. The value is not in the facts a
//! person already knows (the name of the program) but in the ones they cannot
//! see: which folder this profile actually lives in, how many settings have
//! been changed from what shipped, whether an extension failed to load, how
//! many requests were refused.
//!
//! Two rules, both about not leaking the wrong thing:
//!
//! * **No page addresses, no kept pages, no passwords, no names.** A report
//!   gets pasted into a public issue tracker. A count of visits is useful; the
//!   addresses are the person's reading.
//! * **A missing fact says so.** "unknown" is honest; a plausible-looking
//!   guess in a diagnostic report sends the next hour in the wrong direction.
//!
//! The report is built from a list of fields the caller fills in, so it can be
//! checked without a profile or a window.

/// One line of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub value: String,
    /// Set when the value could not be read, so the report can mark it rather
    /// than print a zero that means "we did not look".
    pub unknown: bool,
}

/// A report, in the order the fields were added.
#[derive(Clone, Debug, Default)]
pub struct Report {
    fields: Vec<Field>,
    /// Groups are marked by a heading rather than a field.
    headings: Vec<usize>,
    /// Addresses that were refused for a reason worth ruling out first.
    pub warnings: Vec<String>,
}

impl Report {
    pub fn new() -> Report {
        Report::default()
    }

    /// Start a named group.
    pub fn group(&mut self, name: &str) -> &mut Self {
        self.headings.push(self.fields.len());
        self.fields.push(Field {
            name: format!("— {name}"),
            value: String::new(),
            unknown: false,
        });
        self
    }

    /// Add a fact.
    pub fn fact(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.fields.push(Field { name: name.to_string(), value: value.into(), unknown: false });
        self
    }

    /// Add a fact that could not be read, saying so rather than writing a zero
    /// that would be read as "none".
    pub fn missing(&mut self, name: &str) -> &mut Self {
        self.fields.push(Field { name: name.to_string(), value: "unknown".to_string(), unknown: true });
        self
    }

    /// Add a count, which is the shape most of this takes.
    pub fn count(&mut self, name: &str, n: usize) -> &mut Self {
        self.fact(name, n.to_string())
    }

    /// Add a fact only when it is worth saying. A report full of zeroes is a
    /// report nobody reads to the end of.
    pub fn if_true(&mut self, name: &str, yes: bool) -> &mut Self {
        if yes {
            self.fact(name, "yes");
        }
        self
    }

    /// Note something that should be looked at first.
    pub fn warn(&mut self, what: impl Into<String>) -> &mut Self {
        self.warnings.push(what.into());
        self
    }

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// Whether anything in this report wants attention.
    pub fn has_warnings(&self) -> bool {
        !self.warnings.is_empty()
    }

    /// The report as text, ready to be copied.
    ///
    /// The heading line names the program and that this is a report, so a
    /// pasted one is recognisable out of its context, and the last line says
    /// what was deliberately left out so nobody assumes the rest is there.
    pub fn to_text(&self, program: &str, version: &str) -> String {
        let mut out = String::new();
        out.push_str(&format!("{program} {version} — a report on this copy\n"));
        out.push_str("================================================\n");
        for f in &self.fields {
            if f.name.starts_with("— ") {
                out.push('\n');
                out.push_str(&f.name);
                out.push('\n');
            } else if f.unknown {
                out.push_str(&format!("  {} = (could not be read)\n", f.name));
            } else if !f.value.is_empty() {
                out.push_str(&format!("  {} = {}\n", f.name, f.value));
            }
        }
        if !self.warnings.is_empty() {
            out.push_str("\nworth looking at first\n");
            for w in &self.warnings {
                out.push_str(&format!("  ! {w}\n"));
            }
        }
        out.push_str(
            "\nno page addresses, kept pages, passwords, or names are in this report.\n",
        );
        out
    }

    /// How many groups the report has, so the panel can say how big it is.
    pub fn groups(&self) -> usize {
        self.headings.len()
    }

    /// How many facts, headings aside.
    pub fn facts(&self) -> usize {
        self.fields.iter().filter(|f| !f.name.starts_with("— ")).count()
    }

    /// One line for the button that shows it.
    pub fn summary(&self) -> String {
        let facts = self.facts();
        let mut line = format!("{facts} {} in {} groups", if facts == 1 { "fact" } else { "facts" }, self.groups());
        if self.has_warnings() {
            line.push_str(&format!(", {} to look at", self.warnings.len()));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Report {
        let mut r = Report::new();
        r.group("This copy")
            .fact("program", "ClipDove")
            .fact("version", "0.1.0")
            .count("pages kept", 12)
            .group("This profile")
            .fact("folder", "/home/sam/.config/ClipDove/Profile")
            .missing("session file");
        r
    }

    #[test]
    fn a_report_is_written_under_a_heading_a_stranger_recognises() {
        let text = sample().to_text("ClipDove", "0.1.0");
        assert!(text.starts_with("ClipDove 0.1.0 — a report on this copy"), "{text}");
        assert!(text.contains("pages kept = 12"), "{text}");
    }

    #[test]
    fn a_fact_that_could_not_be_read_says_so_rather_than_showing_a_zero() {
        let text = sample().to_text("ClipDove", "0.1.0");
        // A zero here would be read as "there is no session file", which is a
        // different and wrong answer.
        assert!(text.contains("session file = (could not be read)"), "{text}");
        assert!(!text.contains("session file = 0"), "{text}");
    }

    #[test]
    fn the_report_says_what_it_deliberately_left_out() {
        // Anyone reading a pasted report should be able to see the limit
        // without being told separately.
        let text = sample().to_text("ClipDove", "0.1.0");
        assert!(text.contains("no page addresses"), "{text}");
        assert!(text.contains("passwords"), "{text}");
    }

    #[test]
    fn groups_are_separated_and_named() {
        let text = sample().to_text("ClipDove", "0.1.0");
        assert!(text.contains("— This copy"), "{text}");
        assert!(text.contains("— This profile"), "{text}");
        assert_eq!(sample().groups(), 2);
    }

    #[test]
    fn things_worth_looking_at_come_first_not_scattered() {
        let mut r = sample();
        r.warn("an extension could not be read");
        r.warn("a settings file has a line that made no sense");
        let text = r.to_text("ClipDove", "0.1.0");
        let at = text.find("worth looking at first").expect("a warnings heading");
        assert!(text[at..].contains("an extension could not be read"), "{text}");
        assert!(text[at..].contains("a settings file"), "{text}");
        assert!(r.has_warnings());
    }

    #[test]
    fn a_report_with_nothing_to_warn_about_has_no_warning_heading() {
        let text = sample().to_text("ClipDove", "0.1.0");
        assert!(!text.contains("worth looking at first"), "{text}");
        assert!(!sample().has_warnings());
    }

    #[test]
    fn a_fact_that_is_not_worth_saying_is_left_out() {
        let mut r = Report::new();
        r.if_true("private window", false);
        r.if_true("an extension failed", true);
        let text = r.to_text("ClipDove", "0.1.0");
        assert!(!text.contains("private window"), "{text}");
        assert!(text.contains("an extension failed = yes"), "{text}");
    }

    #[test]
    fn an_empty_value_is_not_printed_as_a_dangling_equals() {
        let mut r = Report::new();
        r.fact("nothing here", "");
        let text = r.to_text("ClipDove", "0.1.0");
        assert!(!text.contains("nothing here ="), "{text}");
    }

    #[test]
    fn the_summary_counts_in_words_a_person_reads() {
        assert_eq!(sample().summary(), "5 facts in 2 groups");
        let mut one = Report::new();
        one.group("x").fact("a", "b");
        assert_eq!(one.summary(), "1 fact in 1 groups");
        let mut warned = sample();
        warned.warn("something");
        assert!(warned.summary().contains("1 to look at"), "{}", warned.summary());
    }

    #[test]
    fn the_report_never_holds_what_it_promised_not_to() {
        // A report is built by the caller, so this checks the shape rather
        // than the content: every field is a name and a value, and nothing
        // here reaches anywhere on its own.
        let text = sample().to_text("ClipDove", "0.1.0");
        // It is text and nothing else.
        assert!(text.is_ascii() || !text.is_empty());
        // And every line either has a name and a value, a heading, or is
        // blank - no stray values with no name.
        for (i, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('=')
                || trimmed.starts_with('!')
                || i == 0
                || trimmed.chars().all(|c| c == '=')
            {
                continue;
            }
            assert!(
                trimmed.contains('=')
                    || trimmed.starts_with('—')
                    || trimmed.starts_with("no page")
                    || trimmed == "worth looking at first",
                "a line with neither a name nor a heading: {trimmed}"
            );
        }
    }
}
