//! Translations. The code holds the English text; `fr.txt` gives its French version. A test reads
//! the sources of every program and fails when a text has no translation.

use crate::settings::Language;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static FRENCH: AtomicBool = AtomicBool::new(false);
const SOURCE: &str = include_str!("fr.txt");

/// Chooses the language of the program. `system` is the one of Windows, such as « fr-FR ».
pub fn choose(language: Language, system: &str) {
    let french = match language {
        Language::French => true,
        Language::English => false,
        Language::System => system.to_ascii_lowercase().starts_with("fr"),
    };
    FRENCH.store(french, Relaxed);
}

pub fn is_french() -> bool {
    FRENCH.load(Relaxed)
}

/// Marks an English text stored now and translated later, when it is shown.
#[macro_export]
macro_rules! text {
    ($text:literal) => {
        $text
    };
}

/// Text in the language of the program.
pub fn t(text: &'static str) -> &'static str {
    if is_french() { french().get(text).copied().unwrap_or(text) } else { text }
}

/// Text with its « {} » replaced, in order.
pub fn tf(text: &'static str, values: &[&dyn std::fmt::Display]) -> String {
    let mut parts = t(text).split("{}");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for (part, value) in parts.zip(values) {
        out.push_str(&value.to_string());
        out.push_str(part);
    }
    out
}

/// Number with the decimal sign of the language.
pub fn number(value: f32, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.trim_start_matches('-').bytes().all(|b| matches!(b, b'0' | b'.')) {
        text.trim_start_matches('-').to_owned()
    } else {
        text.replace('-', "\u{2212}")
    };
    if is_french() { text.replace('.', ",") } else { text }
}

/// « 1.2 kHz ».
pub fn hertz(value: f32) -> String {
    if value < 999.5 {
        return format!("{value:.0} Hz");
    }
    // Three digits are enough: 1.25, then 12.5.
    let text = number(value / 1_000., if value < 9_995. { 2 } else { 1 });
    format!("{} kHz", text.trim_end_matches('0').trim_end_matches(['.', ',']))
}

/// « +3.5 dB », with its sign.
pub fn gain(value: f32) -> String {
    format!("{}{} dB", if value >= 0.05 { "+" } else { "" }, number(value, 1))
}

/// « −20 dB ».
pub fn level(value: f32) -> String {
    format!("{} dB", number(value, 0))
}

/// « 60% », or « 60 % » in French.
pub fn percent(value: f32) -> String {
    format!("{value:.0}{}%", if is_french() { "\u{a0}" } else { "" })
}

/// « 180 ms », then « 1.2 s ».
pub fn duration(ms: f32) -> String {
    if ms < 9.95 {
        format!("{} ms", number(ms, 1))
    } else if ms < 999.5 {
        format!("{ms:.0} ms")
    } else {
        format!("{} s", number(ms / 1_000., 1))
    }
}

fn french() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| pairs().collect())
}

/// One text per pair of lines: English, then French after a tab.
fn pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    let mut english = None;
    SOURCE.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(move |line| {
        match line.strip_prefix('\t') {
            Some(french) => english.take().map(|e| (e, french)),
            None => {
                english = Some(line);
                None
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    /// Texts given to `t`, `tf` or `text!` in a source file.
    fn texts(source: &str, found: &mut BTreeSet<String>) {
        for call in ["t(", "tf(", "text!("] {
            let mut rest = source;
            while let Some(at) = rest.find(call) {
                let before = rest[..at].chars().next_back();
                rest = &rest[at + call.len()..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                // A long text is on its own line.
                let Some(text) = rest.trim_start().strip_prefix('"') else { continue };
                rest = text;
                let mut text = String::new();
                let mut chars = rest.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => text.push('\n'),
                            Some('\r' | '\n') => chars = chars.as_str().trim_start().chars(),
                            Some(c) => text.push(c),
                            None => break,
                        },
                        c => text.push(c),
                    }
                }
                found.insert(text);
            }
        }
    }

    fn walk(folder: &Path, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("text.rs") {
                texts(&std::fs::read_to_string(&path).unwrap(), found);
            }
        }
    }

    #[test]
    fn every_text_has_a_french_version_and_none_is_left_over() {
        let mut used = BTreeSet::new();
        for part in ["core", "agent", "app"] {
            walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(part).join("src"), &mut used);
        }
        let known: BTreeSet<String> = pairs().map(|(e, _)| e.to_owned()).collect();
        let missing: Vec<_> = used.difference(&known).collect();
        assert!(missing.is_empty(), "no French version:\n{missing:#?}");
        let unused: Vec<_> = known.difference(&used).collect();
        assert!(unused.is_empty(), "not used any more:\n{unused:#?}");
        assert_eq!(known.len(), pairs().count(), "a text appears twice");
    }

    #[test]
    fn both_versions_have_the_same_blanks() {
        for (english, french) in pairs() {
            assert_eq!(english.matches("{}").count(), french.matches("{}").count(), "{english}");
            // A line never starts with one of these signs.
            for lonely in [" :", " ;", " ?", " !", " %", " »", "« "] {
                assert!(!french.contains(lonely), "non-breaking space needed: {french}");
            }
            assert!(!english.contains(['«', '»']), "quotes of another language: {english}");
        }
    }

    #[test]
    fn blanks_are_filled_in_order() {
        assert_eq!(tf("{} of {}", &[&2, &"3"]), "2 of 3");
        assert_eq!(number(-0.04, 1), "0.0");
        assert_eq!(number(-3.25, 1), "\u{2212}3.2");
    }

    #[test]
    fn units_are_short() {
        let hz = [63., 999.8, 1_250., 12_500., 20_000.].map(hertz);
        assert_eq!(hz, ["63 Hz", "1 kHz", "1.25 kHz", "12.5 kHz", "20 kHz"]);
        assert_eq!([3.5, -0.01, -12.].map(gain), ["+3.5 dB", "0.0 dB", "\u{2212}12.0 dB"]);
        assert_eq!((level(-20.), percent(60.)), ("\u{2212}20 dB".into(), "60%".into()));
        assert_eq!([1.5, 180., 1_200.].map(duration), ["1.5 ms", "180 ms", "1.2 s"]);
    }
}
