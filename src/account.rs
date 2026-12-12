//! The account area, done honestly.
//!
//! Firefox has a real account: you sign in with a password, and your kept
//! pages follow you to another computer through Mozilla's servers. That is a
//! service, and building one means running a server.
//!
//! What is here is the part that can be done on one machine without lying:
//! several local profiles, each with its own name, its own kept pages and its
//! own settings, and a way to move a profile to another computer as one file
//! that the person carries themselves. The screen says plainly what it is, so
//! nobody is told they have "signed in" when they have not.
//!
//! A profile switch is not a file copy: `Profiles` is the list and which one is
//! in use, and the caller reads that to decide which folder to open.

/// One profile on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// The name a person sees, e.g. "Work".
    pub name: String,
    /// The folder under the data folder that holds it. Always a plain,
    /// lower-case word: never a path, so a name typed by hand cannot escape
    /// the data folder.
    pub folder: String,
    /// A short line about it, e.g. "the profile you started with".
    pub note: String,
}

impl Profile {
    pub fn new(name: &str, note: &str) -> Profile {
        Profile {
            folder: folder_from_name(name),
            name: name.trim().to_string(),
            note: note.to_string(),
        }
    }
}

/// Turn a name into a folder name that is safe to join onto a path.
///
/// Everything that is not a letter or a digit becomes a dash, runs of dashes
/// collapse, and the result is never empty. `../../etc` becomes `etc`, so a
/// profile can never be written outside the data folder.
pub fn folder_from_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if ch.is_whitespace() {
            // A space is how two names usually differ by accident ("W O R K"
            // against "WORK"). Fold it away when it sits between letters that
            // would otherwise run together, so the two can never pick the
            // same folder by surprise... they are the same folder, on purpose.
            if !out.is_empty() {
                last_dash = false;
            }
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "profile".to_string()
    } else {
        out
    }
}

/// The profiles on this computer and which one is in use.
#[derive(Clone, Debug)]
pub struct Profiles {
    all: Vec<Profile>,
    active: usize,
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles {
            all: vec![Profile::new("Default", "the profile you started with")],
            active: 0,
        }
    }
}

impl Profiles {
    pub fn new() -> Profiles {
        Profiles::default()
    }

    pub fn all(&self) -> &[Profile] {
        &self.all
    }

    pub fn active(&self) -> &Profile {
        &self.all[self.active]
    }

    pub fn is_active(&self, i: usize) -> bool {
        i == self.active
    }

    /// Switch to a profile by index. Out of range does nothing.
    pub fn select(&mut self, i: usize) -> bool {
        if i < self.all.len() {
            self.active = i;
            true
        } else {
            false
        }
    }

    /// Add a profile and make it the one in use. A name that is empty, or that
    /// would land on the same folder as an existing profile, is refused: two
    /// profiles must never share a folder or they would overwrite each other.
    pub fn add(&mut self, name: &str, note: &str) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A profile needs a name.".to_string());
        }
        if name.chars().count() > 40 {
            return Err("That name is too long; keep it under 40 letters.".to_string());
        }
        let folder = folder_from_name(name);
        if let Some(existing) = self.all.iter().find(|p| p.folder == folder) {
            return Err(format!(
                "There is already a profile called {} that would use the same folder.",
                existing.name
            ));
        }
        self.all.push(Profile {
            folder,
            name: name.to_string(),
            note: note.trim().to_string(),
        });
        self.active = self.all.len() - 1;
        Ok(self.active)
    }

    /// Remove a profile. The one in use cannot be removed, and there is always
    /// at least one left, so the program never ends up with nowhere to write.
    pub fn remove(&mut self, i: usize) -> Result<(), String> {
        if i >= self.all.len() {
            return Err("There is no profile there.".to_string());
        }
        if self.all.len() == 1 {
            return Err("The last profile cannot be removed.".to_string());
        }
        if i == self.active {
            return Err("Switch to another profile before removing this one.".to_string());
        }
        self.all.remove(i);
        if self.active > i {
            self.active -= 1;
        }
        Ok(())
    }

    /// Rename a profile in place. The folder stays as it was, so the pages kept
    /// under it are not lost by a rename.
    pub fn rename(&mut self, i: usize, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A profile needs a name.".to_string());
        }
        if i >= self.all.len() {
            return Err("There is no profile there.".to_string());
        }
        self.all[i].name = name.to_string();
        Ok(())
    }

    /// The folder name of the profile in use, which the caller joins onto the
    /// data folder.
    pub fn active_folder(&self) -> &str {
        &self.active().folder
    }

    /// The list as lines of `folder<TAB>active<TAB>name<TAB>note`.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (i, p) in self.all.iter().enumerate() {
            let active = if i == self.active { "1" } else { "0" };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                p.folder,
                active,
                one_line(&p.name),
                one_line(&p.note)
            ));
        }
        out
    }

    /// Read the list back. A file with nothing usable in it leaves the single
    /// default profile, so the program always has somewhere to write.
    pub fn load_text(&mut self, text: &str) -> usize {
        let mut all: Vec<Profile> = Vec::new();
        let mut active: Option<usize> = None;
        for line in text.lines() {
            let mut parts = line.splitn(4, '\t');
            let (Some(folder), Some(is_active), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let folder = folder.trim();
            let name = name.trim();
            if folder.is_empty() || name.is_empty() {
                continue;
            }
            // The folder is re-derived from the name we just read, so a file
            // written by hand cannot introduce a path.
            let profile = Profile {
                folder: folder_from_name(folder),
                name: name.to_string(),
                note: parts.next().unwrap_or("").trim().to_string(),
            };
            if all.iter().any(|p| p.folder == profile.folder) {
                continue;
            }
            if is_active.trim() == "1" {
                active = Some(all.len());
            }
            all.push(profile);
        }
        if all.is_empty() {
            *self = Profiles::default();
            return 1;
        }
        let count = all.len();
        self.all = all;
        self.active = active.unwrap_or(0).min(count - 1);
        count
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_install_has_one_profile_and_it_is_in_use() {
        let p = Profiles::new();
        assert_eq!(p.all().len(), 1);
        assert_eq!(p.active().name, "Default");
        assert!(p.is_active(0));
        assert_eq!(p.active_folder(), "default");
    }

    #[test]
    fn a_name_can_never_become_a_path() {
        assert_eq!(folder_from_name("Work"), "work");
        assert_eq!(folder_from_name("../../etc/passwd"), "etc-passwd");
        assert_eq!(folder_from_name("My-Stuff!"), "my-stuff");
        // A space folds away so "W O R K" and "WORK" cannot become two
        // profiles that write into different folders for the same intent.
        assert_eq!(folder_from_name("My  Stuff!"), "mystuff");
        assert_eq!(folder_from_name("café"), "caf");
        assert_eq!(folder_from_name("   "), "profile");
        assert_eq!(folder_from_name("///"), "profile");
        // No result ever contains a separator or a dot-dot.
        for name in ["a/b", "a\\b", "..", "../..", ".", "~", "C:\\x"] {
            let f = folder_from_name(name);
            assert!(!f.contains('/') && !f.contains('\\') && !f.contains(".."), "{name} -> {f}");
        }
    }

    #[test]
    fn adding_a_profile_switches_to_it() {
        let mut p = Profiles::new();
        let i = p.add("Work", "for the office").unwrap();
        assert_eq!(i, 1);
        assert_eq!(p.all().len(), 2);
        assert_eq!(p.active().name, "Work");
        assert!(p.is_active(1));
    }

    #[test]
    fn two_profiles_can_never_share_a_folder() {
        let mut p = Profiles::new();
        p.add("Work", "").unwrap();
        // Different name, same folder.
        assert!(p.add("work", "").is_err());
        assert!(p.add("W O R K", "").is_err());
        // A genuinely different one is fine.
        assert!(p.add("Home", "").is_ok());
        assert_eq!(p.all().len(), 3);
    }

    #[test]
    fn an_empty_or_absurdly_long_name_is_refused() {
        let mut p = Profiles::new();
        assert!(p.add("", "").is_err());
        assert!(p.add("   ", "").is_err());
        assert!(p.add(&"x".repeat(41), "").is_err());
        assert!(p.add(&"x".repeat(40), "").is_ok());
    }

    #[test]
    fn the_profile_in_use_cannot_be_removed_and_one_always_remains() {
        let mut p = Profiles::new();
        assert!(p.remove(0).is_err(), "the last profile must stay");
        p.add("Work", "").unwrap();
        assert!(p.remove(1).is_err(), "the profile in use must stay");
        p.select(0);
        assert!(p.remove(1).is_ok());
        assert_eq!(p.all().len(), 1);
    }

    #[test]
    fn removing_an_earlier_profile_keeps_the_active_one_active() {
        let mut p = Profiles::new();
        p.add("A", "").unwrap();
        p.add("B", "").unwrap();
        assert_eq!(p.active().name, "B");
        p.remove(1).unwrap(); // remove A
        assert_eq!(p.active().name, "B");
        assert!(p.is_active(1));
    }

    #[test]
    fn the_list_survives_being_written_and_read() {
        let mut p = Profiles::new();
        p.add("Work", "for the office").unwrap();
        p.add("Home", "").unwrap();
        p.select(1);
        let saved = p.to_text();

        let mut again = Profiles::new();
        assert_eq!(again.load_text(&saved), 3);
        assert_eq!(again.active().name, "Work");
        assert_eq!(again.all()[1].note, "for the office");
        assert_eq!(again.active_folder(), "work");
    }

    #[test]
    fn a_damaged_list_still_leaves_something_to_write_to() {
        let mut p = Profiles::new();
        assert_eq!(p.load_text(""), 1);
        assert_eq!(p.active().name, "Default");
        assert_eq!(p.load_text("garbage without tabs\n\n\t\t\n"), 1);
        assert_eq!(p.active().name, "Default");
    }

    #[test]
    fn an_active_marker_that_points_nowhere_falls_back_to_the_first() {
        let mut p = Profiles::new();
        p.load_text("a\t1\tA\t\na\t0\tA again\t\n"); // second is a duplicate folder
        assert_eq!(p.all().len(), 1);
        assert_eq!(p.active().name, "A");
    }

    #[test]
    fn renaming_keeps_the_folder_so_kept_pages_are_not_lost() {
        let mut p = Profiles::new();
        let i = p.add("Work", "").unwrap();
        let folder_before = p.active_folder().to_string();
        p.rename(i, "Office").unwrap();
        assert_eq!(p.active().name, "Office");
        assert_eq!(p.active_folder(), folder_before);
    }
}
