//! Release notes, written in French then in English in the changelog and in each release:
//!
//! ```text
//! A sentence that sums up the version.
//!
//! **Nouveau**
//! - **Titre** : ce qui change pour toi.
//!
//! ### English
//!
//! A sentence that sums up the version.
//!
//! **New**
//! - **Title**: what changes for you.
//! ```

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    New,
    Improved,
    Fixed,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub kind: Kind,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub lead: String,
    pub sections: Vec<Section>,
}

fn kind(heading: &str) -> Option<Kind> {
    match heading.trim_end_matches(':').trim().to_lowercase().as_str() {
        "nouveau" | "new" => Some(Kind::New),
        "amélioré" | "improved" => Some(Kind::Improved),
        "corrigé" | "fixed" => Some(Kind::Fixed),
        _ => None,
    }
}

fn item(text: &str) -> Item {
    let plain = |s: &str| s.replace("**", "").replace('`', "").trim().to_owned();
    if let Some((title, detail)) = text.strip_prefix("**").and_then(|rest| rest.split_once("**")) {
        let detail = plain(detail.trim_start().trim_start_matches([':', '.', '—']));
        let mut chars = detail.chars();
        let detail = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
        return Item { title: plain(title.trim_end_matches([':', '.', ' '])), detail };
    }
    Item { title: String::new(), detail: plain(text) }
}

/// Part of the notes written in the wanted language, or all of it when there is only one.
fn part(text: &str, french: bool) -> &str {
    match text.split_once("### English") {
        Some((first, _)) if french => first,
        Some((_, second)) => second,
        None => text,
    }
}

pub fn parse(text: &str, french: bool) -> Notes {
    let mut notes = Notes::default();
    for line in part(text, french).lines().map(str::trim) {
        // Quotes, rules and hashes are only meant for the GitHub page.
        if line.is_empty()
            || line.starts_with(['>', '#'])
            || line.starts_with("---")
            || line.contains("SHA-256")
        {
            continue;
        }
        if let Some(kind) = line.strip_prefix("**").and_then(|l| l.strip_suffix("**")).and_then(kind) {
            notes.sections.push(Section { kind, items: Vec::new() });
        } else if let Some(text) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if notes.sections.is_empty() {
                notes.sections.push(Section { kind: Kind::Other, items: Vec::new() });
            }
            notes.sections.last_mut().expect("a section").items.push(item(text));
        } else if notes.sections.is_empty() {
            if !notes.lead.is_empty() {
                notes.lead.push(' ');
            }
            notes.lead.push_str(&line.replace("**", ""));
        }
    }
    notes.sections.retain(|s| !s.items.is_empty());
    notes
}

/// Text of one version in the changelog, without its heading.
pub fn section<'a>(changelog: &'a str, version: &str) -> Option<&'a str> {
    let start = changelog.match_indices("## ").find(|(at, _)| {
        let heading = changelog[at + 3..].lines().next().unwrap_or_default();
        (*at == 0 || changelog[..*at].ends_with('\n')) && heading.split([' ', '—']).next() == Some(version)
    })?;
    let body = changelog[start.0..].split_once('\n')?.1;
    Some(body.split("\n## ").next().unwrap_or(body).trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Rustudio devient un studio.\n\n**Nouveau**\n- **Micro** : une voix `nette`.\n- Sans titre.\n\n\
        **Corrigé**\n- **Son** : plus de coupure.\n\n### English\n\nRustudio becomes a studio.\n\n**New**\n\
        - **Microphone**: a clear voice.\n\nSHA-256 : `abc`\n";

    #[test]
    fn each_language_finds_its_part() {
        let fr = parse(TEXT, true);
        assert_eq!(fr.lead, "Rustudio devient un studio.");
        assert_eq!(fr.sections.iter().map(|s| s.kind).collect::<Vec<_>>(), [Kind::New, Kind::Fixed]);
        assert_eq!(fr.sections[0].items[0], Item { title: "Micro".into(), detail: "Une voix nette.".into() });
        assert_eq!(fr.sections[0].items[1], Item { title: String::new(), detail: "Sans titre.".into() });
        let en = parse(TEXT, false);
        assert_eq!((en.lead.as_str(), en.sections.len()), ("Rustudio becomes a studio.", 1));
        assert_eq!(en.sections[0].items[0].detail, "A clear voice.");
    }

    #[test]
    fn older_notes_stay_readable() {
        let n = parse("- **Un point.** Son détail.\n- Un autre", false);
        assert_eq!((n.sections[0].kind, n.sections[0].items.len()), (Kind::Other, 2));
        assert_eq!(n.sections[0].items[0].title, "Un point");
    }

    #[test]
    fn a_version_is_found_in_the_changelog() {
        let log = "# Changelog\n\n## 7.0.1 — 3 janvier 2027\n\nB\n\n## 7.0.0 — 1 janvier 2027\n\nA\n\n**Nouveau**\n- x\n";
        assert_eq!(section(log, "7.0.1"), Some("B"));
        assert_eq!(section(log, "7.0.0"), Some("A\n\n**Nouveau**\n- x"));
        assert_eq!(section(log, "7.0"), None);
    }
}
