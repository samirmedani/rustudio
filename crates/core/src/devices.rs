//! Decisions about devices that come and go: what to call them, which one to use, and how to
//! recognise one that comes back on another port.

use crate::settings::{Known, Settings};
use rustudio_dsp::Flow;

/// Names Windows gives to any device of a kind, in the languages it is most used in. They say
/// nothing about the device itself.
const GENERIC: [&str; 60] = [
    "speakers",
    "speaker",
    "headphones",
    "headphone",
    "headset",
    "headset earphone",
    "headset microphone",
    "earphone",
    "microphone",
    "microphone array",
    "internal microphone",
    "external microphone",
    "mic",
    "mic in",
    "line",
    "line in",
    "line out",
    "digital audio (s/pdif)",
    "digital audio (hdmi)",
    "digital output",
    "digital input",
    "spdif interface",
    "spdif out",
    "output",
    "input",
    "haut-parleurs",
    "haut-parleur",
    "casque",
    "casque pour téléphone",
    "microphone du casque",
    "écouteurs",
    "réseau de microphones",
    "entrée ligne",
    "ligne",
    "sortie ligne",
    "interface spdif",
    "lautsprecher",
    "kopfhörer",
    "headset-mikrofon",
    "mikrofon",
    "mikrofonarray",
    "altavoces",
    "auriculares",
    "auriculares con micrófono",
    "micrófono",
    "altoparlanti",
    "cuffie",
    "microfono",
    "alto-falantes",
    "fones de ouvido",
    "microfone",
    "luidsprekers",
    "hoofdtelefoon",
    "microfoon",
    "głośniki",
    "słuchawki",
    "динамики",
    "наушники",
    "микрофон",
    "スピーカー",
];

/// Name without the number Windows puts before a second device of the same model: « 2- USB Audio ».
fn plain(name: &str) -> &str {
    let name = name.trim();
    match name.split_once("- ") {
        Some((number, rest)) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => name,
    }
}

/// What tells a device from the others, then the rest.
pub fn title(name: &str, adapter: &str) -> (String, String) {
    let (name, adapter) = (plain(name), plain(adapter));
    let lower = name.to_lowercase();
    let generic = lower.is_empty()
        || GENERIC.contains(&lower.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' '));
    let (title, detail) = if generic && !adapter.is_empty() { (adapter, name) } else { (name, adapter) };
    (title.to_owned(), if detail == title { String::new() } else { detail.to_owned() })
}

/// Devices that came back under a new identity: Windows gives one to each USB port. Returns the old
/// and the new one.
pub fn moved(settings: &Settings, connected: &[(String, Known)]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for (guid, device) in connected {
        if settings.devices.contains_key(guid) {
            continue;
        }
        let twin = settings.devices.iter().find(|(old, known)| {
            known.flow == device.flow
                && plain(&known.name) == plain(&device.name)
                && plain(&known.adapter) == plain(&device.adapter)
                && !connected.iter().any(|(guid, _)| guid == *old)
                && !found.iter().any(|(taken, _)| taken == *old)
        });
        if let Some((old, _)) = twin {
            found.push((old.clone(), guid.clone()));
        }
    }
    found
}

/// Devices of one kind before and after a change. The first of each list is the default one.
pub struct Change<'a> {
    pub before: &'a [&'a str],
    pub now: &'a [&'a str],
}

impl Change<'_> {
    /// Device to go back to, or `None` when the current one is right. A choice made by the person
    /// in Windows is never undone: only an arrival or a departure counts.
    pub fn preferred(&self, ranking: &[String]) -> Option<String> {
        let arrived = |guid: &str| !self.before.contains(&guid);
        let (used, current) = (self.before.first(), *self.now.first()?);
        let best = ranking.iter().map(String::as_str).find(|g| self.now.contains(g));
        let wanted = match (used, best) {
            // The device in use has gone.
            (Some(used), best) if !self.now.contains(used) => best?,
            // A better one has come back.
            (_, Some(best)) if arrived(best) => best,
            // Windows moved to a new device by itself.
            (Some(used), Some(_)) if arrived(current) => used,
            _ => return None,
        };
        (wanted != current).then(|| wanted.to_owned())
    }
}

/// Next output for the shortcut that goes from one to the other: among the preferred ones when
/// there are at least two.
pub fn next(ranking: &[String], outputs: &[&str]) -> Option<String> {
    let current = *outputs.first()?;
    let ranked: Vec<&str> = ranking.iter().map(String::as_str).filter(|g| outputs.contains(g)).collect();
    let mut all = if ranked.len() > 1 { ranked } else { outputs.to_vec() };
    if ranking.is_empty() {
        // The list starts with the current one: a stable order makes every output come up in turn.
        all.sort_unstable();
    }
    let at = all.iter().position(|g| *g == current).map_or(0, |at| (at + 1) % all.len());
    Some(all[at]).filter(|g| *g != current).map(str::to_owned)
}

/// Group of flows in the order everything shows them.
pub const FLOWS: [Flow; 2] = [Flow::Output, Flow::Input];

#[cfg(test)]
mod tests {
    use super::*;

    fn known(name: &str, adapter: &str) -> Known {
        Known { flow: Flow::Input, name: name.into(), adapter: adapter.into(), managed: true }
    }

    #[test]
    fn a_device_is_called_by_what_makes_it_unique() {
        for (name, adapter, title_, detail) in [
            ("Speakers", "Realtek USB Audio", "Realtek USB Audio", "Speakers"),
            ("Haut-parleurs", "2- USB Audio Device", "USB Audio Device", "Haut-parleurs"),
            ("Microphone 2", "Blue Yeti", "Blue Yeti", "Microphone 2"),
            ("My headphones", "Realtek USB Audio", "My headphones", "Realtek USB Audio"),
            ("CABLE Input", "VB-Audio Virtual Cable", "CABLE Input", "VB-Audio Virtual Cable"),
            ("Speakers", "", "Speakers", ""),
            ("DELL U2720Q", "DELL U2720Q", "DELL U2720Q", ""),
        ] {
            assert_eq!(title(name, adapter), (title_.to_owned(), detail.to_owned()), "{name} {adapter}");
        }
    }

    #[test]
    fn a_microphone_on_another_port_is_recognised_once() {
        let mut s = Settings::default();
        s.devices.insert("{a}".into(), known("Microphone", "Blue Yeti"));
        s.devices.insert("{c}".into(), known("Microphone", "Webcam"));
        let now = |guid: &str, adapter: &str| (guid.to_owned(), known("Microphone", adapter));
        assert_eq!(moved(&s, &[now("{b}", "2- Blue Yeti")]), [("{a}".to_owned(), "{b}".to_owned())]);
        assert!(moved(&s, &[now("{a}", "Blue Yeti"), now("{b}", "2- Blue Yeti")]).is_empty(), "two of them");
        assert_eq!(moved(&s, &[now("{b}", "Blue Yeti"), now("{d}", "Blue Yeti")]).len(), 1);
        assert!(moved(&s, &[now("{b}", "Other")]).is_empty());
    }

    #[test]
    fn the_preferred_device_comes_back_but_a_choice_is_respected() {
        let ranking = ["dac".to_owned(), "headset".to_owned()];
        let after = |before: &[&str], now: &[&str]| Change { before, now }.preferred(&ranking);
        assert_eq!(after(&["tv", "headset"], &["tv", "headset", "dac"]).as_deref(), Some("dac"));
        assert_eq!(after(&["dac", "tv", "headset"], &["tv", "headset"]).as_deref(), Some("headset"));
        assert_eq!(after(&["dac"], &["tv", "dac"]).as_deref(), Some("dac"), "Windows chose the new screen");
        assert_eq!(after(&["tv", "dac"], &["screen", "tv", "dac"]).as_deref(), Some("tv"));
        assert_eq!(after(&["dac", "tv"], &["tv", "dac"]), None, "chosen by the person");
        assert_eq!(after(&["dac"], &["dac", "tv"]), None);
        assert_eq!(after(&["tv"], &["screen", "tv"]), None, "nothing is ranked");
        assert_eq!(after(&["dac"], &[]), None);
        assert_eq!(after(&[], &["dac"]), None);
    }

    #[test]
    fn a_shortcut_goes_through_the_outputs() {
        let ranking = ["b".to_owned(), "a".to_owned(), "gone".to_owned()];
        assert_eq!(next(&ranking, &["a", "b", "c"]).as_deref(), Some("b"));
        assert_eq!(next(&ranking, &["b", "a", "c"]).as_deref(), Some("a"));
        assert_eq!(next(&ranking, &["c", "a", "b"]).as_deref(), Some("b"));
        assert_eq!(next(&[], &["a", "c", "b"]).as_deref(), Some("b"));
        assert_eq!(next(&[], &["b", "a", "c"]).as_deref(), Some("c"));
        assert_eq!(next(&[], &["a"]), None);
        assert_eq!(next(&[], &[]), None);
    }
}
