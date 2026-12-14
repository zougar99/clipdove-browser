//! How a page is set on the screen.
//!
//! Firefox has "Reader View": the words, a comfortable column, a text size you
//! can change. This browser shows every page that way, so the settings that
//! matter are the reading ones - how big the words are, how far apart the
//! lines sit, how wide the column is - and find-as-you-type inside a page.
//!
//! The types here are plain numbers and small structs: nothing draws anything.
//! `ui_doc` does the drawing and reads these.

/// The reading settings in force, with every number held inside a sensible
/// range so a hand-edited profile cannot produce an unreadable page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// The size of ordinary words, in points.
    pub text_size: f32,
    /// The distance between lines, as a multiple of the text size.
    pub line_height: f32,
    /// The widest the column of words is allowed to get, in points.
    pub max_width: f32,
    /// Whether the right edge is lined up (justified) or ragged.
    pub justify: bool,
}

impl Default for Reading {
    fn default() -> Self {
        Reading { text_size: 16.0, line_height: 1.5, max_width: 760.0, justify: false }
    }
}

/// The limits each reading setting is held inside.
pub const TEXT_SIZE_RANGE: (f32, f32) = (10.0, 40.0);
pub const LINE_HEIGHT_RANGE: (f32, f32) = (1.0, 2.5);
pub const MAX_WIDTH_RANGE: (f32, f32) = (360.0, 2000.0);

impl Reading {
    /// Build from the four values a profile holds, clamping each one.
    pub fn from_profile(text_size: f64, line_height_percent: i64, max_width: f64, justify: bool) -> Reading {
        Reading {
            text_size: (text_size as f32).clamp(TEXT_SIZE_RANGE.0, TEXT_SIZE_RANGE.1),
            line_height: ((line_height_percent as f32) / 100.0)
                .clamp(LINE_HEIGHT_RANGE.0, LINE_HEIGHT_RANGE.1),
            max_width: (max_width as f32).clamp(MAX_WIDTH_RANGE.0, MAX_WIDTH_RANGE.1),
            justify,
        }
    }

    /// The distance between two lines, in points.
    pub fn line_spacing(&self) -> f32 {
        self.text_size * self.line_height
    }

    /// How the page's own zoom multiplies the reading size. The result is held
    /// inside the same range as a hand-set size, so zooming out six times does
    /// not produce text nobody can read.
    pub fn size_at_zoom(&self, zoom: f32) -> f32 {
        (self.text_size * zoom.clamp(0.5, 3.0)).clamp(TEXT_SIZE_RANGE.0, TEXT_SIZE_RANGE.1)
    }

    /// Sizes for the heading levels, derived from the body size so a page
    /// scaled up keeps its shape.
    pub fn heading_size(&self, level: u8) -> f32 {
        let multiple = match level {
            1 => 1.8,
            2 => 1.45,
            3 => 1.2,
            _ => 1.05,
        };
        (self.text_size * multiple).min(TEXT_SIZE_RANGE.1 * 2.0)
    }

    /// How wide the column should actually be, given the window: never wider
    /// than the setting, never wider than the window has room for.
    pub fn column_width(&self, available: f32) -> f32 {
        self.max_width.min(available.max(200.0))
    }

    /// The size one step bigger, for Ctrl+Plus on the settings themselves.
    pub fn bigger(self) -> Reading {
        Reading {
            text_size: (self.text_size + 1.0).min(TEXT_SIZE_RANGE.1),
            ..self
        }
    }

    pub fn smaller(self) -> Reading {
        Reading {
            text_size: (self.text_size - 1.0).max(TEXT_SIZE_RANGE.0),
            ..self
        }
    }
}

/// One place in the page where the search words were found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Which block of the page.
    pub block: usize,
    /// Where in that block's text, in bytes.
    pub at: usize,
}

/// Find the words in a page's blocks, the way find-as-you-type does.
///
/// Matches do not overlap, so "aa" in "aaaa" finds two hits and not three.
/// An empty needle finds nothing rather than everything.
pub fn find_hits(blocks: &[String], needle: &str, match_case: bool) -> Vec<Hit> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (index, text) in blocks.iter().enumerate() {
        let (haystack, wanted) = if match_case {
            (text.clone(), needle.to_string())
        } else {
            (text.to_lowercase(), needle.to_lowercase())
        };
        // A needle whose lower-case form is a different length (some scripts)
        // cannot be located by byte offset in the lowered text; searching the
        // original keeps the answer honest instead of guessing.
        if haystack.len() != text.len() {
            let mut from = 0;
            while let Some(at) = text[from..].find(needle) {
                hits.push(Hit { block: index, at: from + at });
                from = from + at + needle.len();
            }
            continue;
        }
        let mut from = 0;
        while let Some(at) = haystack[from..].find(&wanted) {
            hits.push(Hit { block: index, at: from + at });
            from = from + at + wanted.len().max(1);
        }
    }
    hits
}

/// Which hit is "current" after moving by one, wrapping both ways.
///
/// With no hits there is no current one, and the answer is None. With hits,
/// stepping past the end comes back to the first, which is what a find bar
/// does.
pub fn step_hit(current: Option<usize>, total: usize, forward: bool) -> Option<usize> {
    if total == 0 {
        return None;
    }
    match current {
        None => Some(if forward { 0 } else { total - 1 }),
        Some(i) => {
            if forward {
                Some((i + 1) % total)
            } else {
                Some(if i == 0 { total - 1 } else { i - 1 })
            }
        }
    }
}

/// The line a find bar shows: "3 of 12", "no matches", or a dash when nothing
/// has been typed.
pub fn find_line(current: Option<usize>, total: usize, needle: &str) -> String {
    if total == 0 {
        if needle.trim().is_empty() {
            "—".to_string()
        } else {
            "no matches".to_string()
        }
    } else {
        let shown = current.map(|i| i + 1).unwrap_or(1);
        format!("{shown} of {total}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_settings_are_comfortable_to_read() {
        let r = Reading::default();
        assert_eq!(r.text_size, 16.0);
        assert_eq!(r.line_spacing(), 24.0);
        assert!(!r.justify);
        assert_eq!(r.column_width(1200.0), 760.0, "never wider than the setting");
        assert_eq!(r.column_width(500.0), 500.0, "never wider than the window");
    }

    #[test]
    fn a_hand_edited_profile_is_held_inside_the_ranges() {
        let tiny = Reading::from_profile(1.0, 10, 10.0, false);
        assert_eq!(tiny.text_size, TEXT_SIZE_RANGE.0);
        assert_eq!(tiny.line_height, LINE_HEIGHT_RANGE.0);
        assert_eq!(tiny.max_width, MAX_WIDTH_RANGE.0);

        let huge = Reading::from_profile(400.0, 900, 99999.0, true);
        assert_eq!(huge.text_size, TEXT_SIZE_RANGE.1);
        assert_eq!(huge.line_height, LINE_HEIGHT_RANGE.1);
        assert_eq!(huge.max_width, MAX_WIDTH_RANGE.1);
        assert!(huge.justify);
    }

    #[test]
    fn line_height_comes_from_a_percentage() {
        let r = Reading::from_profile(16.0, 175, 760.0, false);
        assert!((r.line_height - 1.75).abs() < 0.001);
        assert!((r.line_spacing() - 28.0).abs() < 0.01);
    }

    #[test]
    fn zooming_cannot_produce_unreadable_or_enormous_text() {
        let r = Reading::default();
        assert_eq!(r.size_at_zoom(1.0), 16.0);
        assert_eq!(r.size_at_zoom(1.5), 24.0);
        assert!(r.size_at_zoom(0.01) >= TEXT_SIZE_RANGE.0);
        assert!(r.size_at_zoom(100.0) <= TEXT_SIZE_RANGE.1);
    }

    #[test]
    fn headings_get_smaller_as_the_level_grows() {
        let r = Reading::default();
        assert!(r.heading_size(1) > r.heading_size(2));
        assert!(r.heading_size(2) > r.heading_size(3));
        assert!(r.heading_size(3) >= r.text_size);
        assert!(r.heading_size(1) > r.text_size);
    }

    #[test]
    fn bigger_and_smaller_move_one_step_and_stop_at_the_ends() {
        let r = Reading::default();
        assert_eq!(r.bigger().text_size, 17.0);
        assert_eq!(r.smaller().text_size, 15.0);
        let top = Reading { text_size: TEXT_SIZE_RANGE.1, ..r };
        assert_eq!(top.bigger().text_size, TEXT_SIZE_RANGE.1);
        let bottom = Reading { text_size: TEXT_SIZE_RANGE.0, ..r };
        assert_eq!(bottom.smaller().text_size, TEXT_SIZE_RANGE.0);
    }

    fn page() -> Vec<String> {
        vec![
            "The quick brown fox jumps over the lazy dog.".to_string(),
            "A fox, then another fox.".to_string(),
            "Nothing here.".to_string(),
        ]
    }

    #[test]
    fn find_locates_every_place_a_word_appears() {
        let hits = find_hits(&page(), "fox", true);
        // Block 0 has one, block 1 has two, block 2 has none.
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0], Hit { block: 0, at: 16 });
        assert_eq!(hits[1].block, 1);
        assert_eq!(hits[2].block, 1);
    }

    #[test]
    fn find_without_match_case_ignores_the_case() {
        let hits = find_hits(&page(), "FOX", false);
        assert_eq!(hits.len(), 3, "all three are found whatever their case");
    }

    #[test]
    fn an_empty_search_finds_nothing_rather_than_everything() {
        assert!(find_hits(&page(), "", false).is_empty());
        assert_eq!(find_line(None, 0, ""), "—");
        assert_eq!(find_line(None, 0, "  "), "—");
    }

    #[test]
    fn matches_do_not_overlap() {
        let blocks = vec!["aaaa".to_string()];
        let hits = find_hits(&blocks, "aa", true);
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn stepping_wraps_round_both_ways() {
        assert_eq!(step_hit(None, 3, true), Some(0));
        assert_eq!(step_hit(None, 3, false), Some(2));
        assert_eq!(step_hit(Some(2), 3, true), Some(0));
        assert_eq!(step_hit(Some(0), 3, false), Some(2));
        assert_eq!(step_hit(Some(1), 3, true), Some(2));
        assert_eq!(step_hit(Some(0), 0, true), None);
    }

    #[test]
    fn the_find_line_says_where_you_are() {
        assert_eq!(find_line(Some(0), 12, "x"), "1 of 12");
        assert_eq!(find_line(Some(11), 12, "x"), "12 of 12");
        assert_eq!(find_line(None, 0, "zzz"), "no matches");
        // A hit list that grew without the current index following still reads
        // sensibly rather than showing "0 of 5".
        assert_eq!(find_line(None, 5, "x"), "1 of 5");
    }

    #[test]
    fn a_search_of_only_spaces_is_treated_as_empty() {
        let hits = find_hits(&page(), " ", false);
        assert!(!hits.is_empty(), "spaces really are in the page");
        assert_eq!(find_line(None, 0, " "), "—");
    }
}
