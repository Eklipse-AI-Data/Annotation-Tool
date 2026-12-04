//! Class list handling, distinct class colors, and natural filename
//! sorting — a port of the matching parts of `src/utils.py`.

use std::path::Path;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub id: i64,
    pub name: String,
    /// "#rrggbb" hex string of `color`.
    pub color_hex: String,
    pub color: (u8, u8, u8),
    pub default_w: f64,
    pub default_h: f64,
}

impl Class {
    fn new(id: i64, name: String) -> Self {
        let color = generate_color(id);
        Self {
            id,
            name,
            color_hex: format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2),
            color,
            default_w: 100.0,
            default_h: 100.0,
        }
    }
}

/// Loads classes from a text file, one per line. The class id equals the
/// 0-based line index; blank lines are skipped but still consume an index
/// (Python parity — `for i, line in enumerate(f)`).
pub fn load_classes(file_path: &Path) -> Vec<Class> {
    let mut classes = Vec::new();
    let Ok(text) = std::fs::read_to_string(file_path) else {
        return classes;
    };
    for (i, line) in text.lines().enumerate() {
        let name = line.trim();
        if !name.is_empty() {
            classes.push(Class::new(i as i64, name.to_string()));
        }
    }
    classes
}

/// Writes class names one per line, in id order.
pub fn save_classes(file_path: &Path, names: &[String]) -> std::io::Result<()> {
    let mut text = String::new();
    for name in names {
        text.push_str(name);
        text.push('\n');
    }
    std::fs::write(file_path, text)
}

/// Builds a `{old_id: new_id}` mapping by matching names. Classes that were
/// removed map to `None`. Port of `create_class_mapping`.
pub fn create_class_mapping(
    old_classes: &[String],
    new_classes: &[String],
) -> std::collections::HashMap<i64, Option<i64>> {
    let mut mapping = std::collections::HashMap::new();
    for (old_id, old_name) in old_classes.iter().enumerate() {
        match new_classes.iter().position(|n| n == old_name) {
            Some(new_id) => {
                mapping.insert(old_id as i64, Some(new_id as i64));
            }
            None => {
                mapping.insert(old_id as i64, None); // class was removed
            }
        }
    }
    mapping
}

/// Number of distinct class colors; class ids past it wrap around.
pub const PALETTE_LEN: usize = 48;

/// Color for a class id from a fixed palette of [`PALETTE_LEN`] colors
/// that are far apart in OKLab (a perceptually uniform space), so neighbor
/// classes never get look-alike colors. (The old golden-ratio hue spread
/// varied hue only: ids 2 and 7 were already close, and past ~20 classes
/// pairs such as 7 and 20 or 7 and 41 were near-identical.)
pub fn generate_color(class_id: i64) -> (u8, u8, u8) {
    static PALETTE: LazyLock<[(u8, u8, u8); PALETTE_LEN]> = LazyLock::new(build_palette);
    PALETTE[class_id.rem_euclid(PALETTE_LEN as i64) as usize]
}

/// Greedy max-min palette: each next color is the in-gamut candidate
/// farthest from every color picked so far, and from black, white and
/// grey (so boxes do not vanish into dark, bright or washed-out image
/// areas). Deterministic: ties keep the first candidate.
fn build_palette() -> [(u8, u8, u8); PALETTE_LEN] {
    let mut candidates: Vec<([f64; 3], (u8, u8, u8))> = Vec::new();
    for l in [0.62, 0.70, 0.78, 0.86] {
        for c in [0.11, 0.16, 0.21, 0.26] {
            for step in 0..72 {
                let h = (step as f64 * 5.0).to_radians();
                let lab = [l, c * h.cos(), c * h.sin()];
                if let Some(rgb) = oklab_to_srgb(lab) {
                    candidates.push((lab, rgb));
                }
            }
        }
    }
    let anchors = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.6, 0.0, 0.0]];
    let mut nearest: Vec<f64> = candidates
        .iter()
        .map(|(lab, _)| anchors.iter().map(|a| oklab_distance(lab, a)).fold(f64::MAX, f64::min))
        .collect();
    let mut palette = [(0, 0, 0); PALETTE_LEN];
    for slot in palette.iter_mut() {
        let mut best = 0;
        for (i, d) in nearest.iter().enumerate() {
            if *d > nearest[best] {
                best = i;
            }
        }
        let picked = candidates[best].0;
        *slot = candidates[best].1;
        for (d, (lab, _)) in nearest.iter_mut().zip(&candidates) {
            *d = d.min(oklab_distance(lab, &picked));
        }
    }
    palette
}

fn oklab_distance(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// OKLab → 8-bit sRGB, or `None` when the color is outside the sRGB gamut.
fn oklab_to_srgb([l, a, b]: [f64; 3]) -> Option<(u8, u8, u8)> {
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    let linear = [
        4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
        -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701_0 * s_,
    ];
    if linear.iter().any(|v| !(-1e-4..=1.0 + 1e-4).contains(v)) {
        return None;
    }
    let encode = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        let e = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (e * 255.0).round() as u8
    };
    Some((encode(linear[0]), encode(linear[1]), encode(linear[2])))
}

/// One chunk of a natural-sort key: either a digit run (compared as an
/// arbitrary-precision integer, like Python) or a lowercased text run.
#[derive(Debug, PartialEq, Eq)]
pub enum NatChunk {
    /// Normalized digits (leading zeros stripped) — compare by (length, lexicographic).
    Num(String),
    /// Lowercased text run.
    Text(String),
}

impl PartialOrd for NatChunk {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NatChunk {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (NatChunk::Text(a), NatChunk::Text(b)) => a.cmp(b),
            (NatChunk::Num(a), NatChunk::Num(b)) => {
                // Arbitrary-precision non-negative integer comparison.
                let len = a.len().cmp(&b.len());
                if len != Ordering::Equal {
                    return len;
                }
                a.cmp(b)
            }
            // Python would raise TypeError comparing int with str at the same
            // position; `re.split` keeps chunk parity so this is unreachable
            // in practice. Define a total order anyway.
            (NatChunk::Num(_), NatChunk::Text(_)) => Ordering::Less,
            (NatChunk::Text(_), NatChunk::Num(_)) => Ordering::Greater,
        }
    }
}

/// Splits into digit/non-digit runs like Python's `re.split('([0-9]+)', s)`.
pub fn natural_sort_key(s: &str) -> Vec<NatChunk> {
    let mut chunks = Vec::new();
    let mut current_text = String::new();
    let mut current_num = String::new();
    let mut in_num = false;

    for ch in s.chars() {
        let is_digit = ch.is_ascii_digit();
        if is_digit != in_num {
            // Switch run type; flush the finished run.
            if in_num {
                let normalized = current_num.trim_start_matches('0').to_string();
                chunks.push(NatChunk::Num(normalized));
                current_num.clear();
            } else {
                chunks.push(NatChunk::Text(current_text.to_lowercase()));
                current_text.clear();
            }
            in_num = is_digit;
        }
        if in_num {
            current_num.push(ch);
        } else {
            current_text.push(ch);
        }
    }
    if in_num {
        let normalized = current_num.trim_start_matches('0').to_string();
        chunks.push(NatChunk::Num(normalized));
    } else if !current_text.is_empty() {
        chunks.push(NatChunk::Text(current_text.to_lowercase()));
    }
    chunks
}

/// `true` when the filename is one this tool loads (case-insensitive
/// extension match on .png/.jpg/.jpeg — Python parity).
pub fn is_image_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

/// Parses a pasted class list into unique class names, in order.
/// Items may be separated by newlines, commas, semicolons or tabs, and may
/// carry common list decorations that are stripped: `0: name` / `0 - name`
/// (data.yaml / numbered lists), `- name` (YAML bullets), surrounding quotes
/// or brackets (`['a', 'b']`). Spaces inside a name are kept.
pub fn parse_class_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split(['\n', '\r', ',', ';', '\t']) {
        let mut item = raw.trim();
        // "names:" header from a data.yaml (alone, or inline `names: [a, b]`).
        if item.len() >= 6 && item[..6].eq_ignore_ascii_case("names:") {
            item = item[6..].trim();
        }
        item = item.trim_matches(['[', ']', '{', '}']).trim();
        // "12: name" / "12 - name" / "12. name" / "12) name". Non-colon
        // separators need whitespace after them so "3-kill" stays intact.
        let digits = item.len() - item.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 {
            let rest = item[digits..].trim_start();
            if let Some(r) = rest.strip_prefix(':') {
                item = r.trim();
            } else if let Some(r) = rest.strip_prefix(['-', '.', ')'])
                && r.starts_with(char::is_whitespace)
            {
                item = r.trim();
            }
        }
        // "- name" YAML bullet
        if let Some(r) = item.strip_prefix("- ") {
            item = r.trim();
        }
        let item = item.trim_matches(['"', '\'']).trim();
        if !item.is_empty() && !out.iter().any(|n| n == item) {
            out.push(item.to_string());
        }
    }
    out
}

/// Turns a typed game name into a preset filename (`<name>.txt`), or an
/// error message. Rejects path separators and the reserved active-classes
/// filename.
pub fn game_preset_file_name(name: &str) -> Result<String, String> {
    let mut stem = name.trim();
    if stem.to_lowercase().ends_with(".txt") {
        stem = stem[..stem.len() - 4].trim();
    }
    if stem.is_empty() {
        return Err("Enter a game name.".into());
    }
    if stem.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        || stem.starts_with('.')
    {
        return Err("Game name can't contain / \\ : * ? \" < > | or start with a dot.".into());
    }
    if stem.eq_ignore_ascii_case("predefined_classes") {
        return Err("\"predefined_classes\" is reserved for the active class list.".into());
    }
    Ok(format!("{stem}.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_class_list_handles_common_formats() {
        let expect = vec!["kill_icon".to_string(), "assist icon".to_string(), "kill_streak".to_string()];
        assert_eq!(parse_class_list("kill_icon\r\nassist icon\nkill_streak\n"), expect);
        assert_eq!(parse_class_list("kill_icon, assist icon, kill_streak"), expect);
        assert_eq!(parse_class_list("['kill_icon', 'assist icon', 'kill_streak']"), expect);
        assert_eq!(parse_class_list("names:\n  0: kill_icon\n  1: assist icon\n  2: kill_streak"), expect);
        assert_eq!(parse_class_list("- kill_icon\n- assist icon\n- kill_streak\n- kill_icon"), expect);
        assert_eq!(parse_class_list("1. kill_icon\t2) assist icon; 3 - kill_streak"), expect);
        assert_eq!(parse_class_list("names: ['kill_icon', 'assist icon', 'kill_streak']"), expect);
        // digits that are part of a name stay
        assert_eq!(
            parse_class_list("1v1_icon\n2x_multiplier\n3-kill"),
            vec!["1v1_icon", "2x_multiplier", "3-kill"]
        );
    }

    #[test]
    fn game_preset_file_names() {
        assert_eq!(game_preset_file_name(" Apex ").unwrap(), "Apex.txt");
        assert_eq!(game_preset_file_name("apex.txt").unwrap(), "apex.txt");
        assert!(game_preset_file_name("").is_err());
        assert!(game_preset_file_name("../x").is_err());
        assert!(game_preset_file_name("predefined_classes").is_err());
    }

    /// 8-bit sRGB → OKLab.
    fn srgb_to_oklab((r, g, b): (u8, u8, u8)) -> [f64; 3] {
        let decode = |c: u8| {
            let c = c as f64 / 255.0;
            if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let (r, g, b) = (decode(r), decode(g), decode(b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        [
            0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
            1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
            0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
        ]
    }

    /// Smallest OKLab distance between any two of the first `n` colors.
    fn min_pair_distance(n: i64) -> f64 {
        let labs: Vec<[f64; 3]> = (0..n).map(|id| srgb_to_oklab(generate_color(id))).collect();
        let mut min = f64::MAX;
        for i in 0..labs.len() {
            for j in i + 1..labs.len() {
                min = min.min(oklab_distance(&labs[i], &labs[j]));
            }
        }
        min
    }

    #[test]
    fn class_colors_stay_distinct() {
        // OKLab distance: ~0.1 is a clearly different color, ~0.02 a
        // look-alike. The old hue spread scored 0.075 / 0.019 / 0.004 here.
        assert!(min_pair_distance(12) > 0.11, "{}", min_pair_distance(12));
        assert!(min_pair_distance(24) > 0.09, "{}", min_pair_distance(24));
        assert!(min_pair_distance(PALETTE_LEN as i64) > 0.06, "{}", min_pair_distance(PALETTE_LEN as i64));
        // Never close to grey: every color keeps visible chroma.
        for id in 0..PALETTE_LEN as i64 {
            let [_, a, b] = srgb_to_oklab(generate_color(id));
            assert!(a.hypot(b) > 0.08, "class {id} is greyish");
        }
        assert_eq!(generate_color(PALETTE_LEN as i64), generate_color(0));
        assert_eq!(generate_color(-1), generate_color(PALETTE_LEN as i64 - 1));
    }

    #[test]
    fn natural_sort_orders_numbers_inside() {
        let mut names = vec![
            "img10.jpg".to_string(),
            "img2.jpg".to_string(),
            "IMG1.png".to_string(),
            "img1.jpg".to_string(),
            "a2b.png".to_string(),
            "a10b.png".to_string(),
        ];
        names.sort_by(|a, b| natural_sort_key(a).cmp(&natural_sort_key(b)));
        assert_eq!(
            names,
            vec![
                "a2b.png".to_string(),
                "a10b.png".to_string(),
                "img1.jpg".to_string(),
                "IMG1.png".to_string(), // tie broken by stable sort: img1 < IMG1 (lowercase run equal, 'IMG1' was after in input)
                "img2.jpg".to_string(),
                "img10.jpg".to_string(),
            ]
        );
    }

    #[test]
    fn leading_zeros_compare_as_integers() {
        // "img007" == "img7" numerically; Python: [img, 7, .jpg]
        let a = natural_sort_key("img007.jpg");
        let b = natural_sort_key("img7.jpg");
        assert_eq!(a, b);
        // and "img08" < "img9"
        assert!(natural_sort_key("img08.jpg") < natural_sort_key("img9.jpg"));
    }

    #[test]
    fn blank_lines_consume_ids() {
        let dir = std::env::temp_dir().join("at_classes_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("classes.txt");
        std::fs::write(&path, "enemy\n\nally\n   \nweapon\n").unwrap();
        let classes = load_classes(&path);
        assert_eq!(classes.len(), 3);
        assert_eq!(classes[0].id, 0);
        assert_eq!(classes[0].name, "enemy");
        assert_eq!(classes[1].id, 2); // blank line consumed id 1
        assert_eq!(classes[2].id, 4); // whitespace line consumed id 3
        std::fs::remove_file(&path).ok();
    }
}
