//! Folder tags: what a valid tag list is, how tags get their colour and how
//! they filter the folder list. Port of the Electron `src/shared/path-tags.ts`
//! (ADR-015), kept byte compatible so `bookmarks.json` round-trips.
//!
//! Key design:
//! - The store applies [`normalize_tags`] to everything it keeps, because tags
//!   also arrive from imported archives and hand edited JSON.
//! - Picking several tags narrows the list (a folder needs all of them).
//! - Every tag has a colour from the first moment: an FNV-1a hash of its name
//!   until the user picks one, so dots tell tags apart without setup. Only a
//!   picked colour is stored, by palette id, so the palette can change.
//!
//! Do not read or write files here; `folders.rs` persists. Do not hold GPUI
//! colours here; the UI turns the hex into a theme colour.

use std::collections::BTreeMap;

pub(crate) const MAX_TAG_LENGTH: usize = 32;
pub(crate) const MAX_TAGS_PER_FOLDER: usize = 20;

/// Mid tones, so a dot reads on both dark and light themes. Same ids and hex
/// as the Electron palette; `bookmarks.json` stores the id.
pub(crate) const TAG_COLORS: [(&str, u32); 8] = [
    ("red", 0xe5484d),
    ("orange", 0xf76b15),
    ("yellow", 0xd4a017),
    ("green", 0x30a46c),
    ("cyan", 0x06b6d4),
    ("blue", 0x4f6ef7),
    ("purple", 0x8e4ec6),
    ("pink", 0xe93d82),
];

/// Colours the user picked, by tag name, as palette ids.
pub(crate) type TagColors = BTreeMap<String, String>;

pub(crate) fn is_tag_color_id(id: &str) -> bool {
    TAG_COLORS.iter().any(|(known, _)| *known == id)
}

/// The colour a tag is drawn in (0xRRGGBB): the one picked, else a stable one
/// from its name. The hash matches the Electron build exactly, so a folder
/// shows the same colour in both apps.
pub(crate) fn tag_color_rgb(tag: &str, colors: &TagColors) -> u32 {
    if let Some(picked) =
        colors.get(tag).and_then(|id| TAG_COLORS.iter().find(|(known, _)| known == id))
    {
        return picked.1;
    }
    // FNV-1a with one step per Unicode scalar, as JS `for (const ch of tag)`
    // walks a string, folded so similar names land on different colours.
    let mut hash: u32 = 0x811c_9dc5;
    for ch in tag.chars() {
        hash = (hash ^ ch as u32).wrapping_mul(16_777_619);
    }
    let index = ((hash ^ (hash >> 16)) as usize) % TAG_COLORS.len();
    TAG_COLORS[index].1
}

/// Cleans a tag list: tidies spacing, drops blanks, and keeps the first
/// spelling of tags that differ only by case. At most
/// [`MAX_TAGS_PER_FOLDER`] tags of at most [`MAX_TAG_LENGTH`] characters.
pub(crate) fn normalize_tags<S: AsRef<str>>(input: &[S]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let spaced = raw.as_ref().split_whitespace().collect::<Vec<_>>().join(" ");
        let tag: String = spaced.chars().take(MAX_TAG_LENGTH).collect::<String>().trim().to_owned();
        if tag.is_empty() || !seen.insert(tag.to_lowercase()) {
            continue;
        }
        out.push(tag);
        if out.len() == MAX_TAGS_PER_FOLDER {
            break;
        }
    }
    out
}

/// Every tag in use and how many folders carry it, sorted by name.
pub(crate) fn count_tags<'a>(
    folders: impl IntoIterator<Item = &'a [String]>,
) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for tags in folders {
        for tag in tags {
            *counts.entry(tag.clone()).or_default() += 1;
        }
    }
    counts.into_iter().collect()
}

/// True when the folder carries every selected tag. No selection matches all.
pub(crate) fn matches_tags(tags: &[String], selected: &[String]) -> bool {
    selected.iter().all(|tag| tags.contains(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_tidies_spacing_drops_blanks_and_case_duplicates() {
        let tags = normalize_tags(&["  paper  draft ", "", "Paper Draft", "teach", "   "]);
        assert_eq!(tags, ["paper draft", "teach"]);
    }

    #[test]
    fn normalize_caps_length_and_count() {
        let long = "x".repeat(40);
        assert_eq!(normalize_tags(&[long.as_str()])[0].len(), MAX_TAG_LENGTH);
        let many: Vec<String> = (0..30).map(|i| format!("t{i}")).collect();
        assert_eq!(normalize_tags(&many).len(), MAX_TAGS_PER_FOLDER);
    }

    #[test]
    fn colour_is_the_picked_one_else_a_stable_hash_matching_electron() {
        let mut colors = TagColors::new();
        // Values computed with the Electron `tagColorHex` for the same names.
        assert_eq!(tag_color_rgb("paper", &colors), 0x4f6ef7);
        assert_eq!(tag_color_rgb("papr", &colors), 0xd4a017);
        assert_eq!(tag_color_rgb("论文", &colors), 0x8e4ec6);
        assert_eq!(tag_color_rgb("teach", &colors), 0xe5484d);
        colors.insert("paper".into(), "green".into());
        assert_eq!(tag_color_rgb("paper", &colors), 0x30a46c);
        // An unknown stored id falls back to the hash instead of a fake colour.
        colors.insert("x".into(), "mauve".into());
        assert!(TAG_COLORS.iter().any(|(_, rgb)| *rgb == tag_color_rgb("x", &colors)));
    }

    #[test]
    fn several_selected_tags_narrow_the_list() {
        let tags = vec!["a".to_owned(), "b".to_owned()];
        assert!(matches_tags(&tags, &[]));
        assert!(matches_tags(&tags, &["a".into()]));
        assert!(matches_tags(&tags, &["a".into(), "b".into()]));
        assert!(!matches_tags(&tags, &["a".into(), "c".into()]));
    }

    #[test]
    fn count_sorts_by_name() {
        let a = vec!["z".to_owned(), "a".to_owned()];
        let b = vec!["a".to_owned()];
        assert_eq!(count_tags([a.as_slice(), b.as_slice()]), [("a".into(), 2), ("z".into(), 1)]);
    }
}
