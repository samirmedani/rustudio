//! Library of headphone corrections, from the measurements gathered by AutoEq. The data file is
//! made by `scripts/headphones.py`, which describes its format.

use crate::settings::Correction;
use rustudio_dsp::{Band, Shape};
use std::sync::OnceLock;

const DATA: &[u8] = include_bytes!("../data/headphones.bin");

#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub name: &'static str,
    /// Who measured it.
    pub source: &'static str,
    bands: &'static [u8],
}

struct Reader(&'static [u8]);

impl Reader {
    fn take(&mut self, n: usize) -> &'static [u8] {
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        head
    }

    fn byte(&mut self) -> usize {
        self.take(1)[0].into()
    }

    fn text(&mut self) -> &'static str {
        let n = self.byte();
        std::str::from_utf8(self.take(n)).expect("names are UTF-8")
    }
}

fn pair(bytes: &[u8]) -> [u8; 2] {
    [bytes[0], bytes[1]]
}

const BAND: usize = 7;

/// All models, sorted by name.
pub fn library() -> &'static [Model] {
    static MODELS: OnceLock<Vec<Model>> = OnceLock::new();
    MODELS.get_or_init(|| {
        let mut r = Reader(DATA);
        let sources: Vec<&'static str> = (0..r.byte()).map(|_| r.text()).collect();
        let count = u16::from_le_bytes(pair(r.take(2)));
        (0..count)
            .map(|_| {
                let (name, source, bands) = (r.text(), sources[r.byte()], r.byte());
                Model { name, source, bands: r.take(bands * BAND) }
            })
            .collect()
    })
}

impl Model {
    pub fn bands(&self) -> Vec<Band> {
        let band = |b: &[u8]| {
            let shape = [Shape::Bell, Shape::LowShelf, Shape::HighShelf][usize::from(b[0]).min(2)];
            let hz = u16::from_le_bytes(pair(&b[1..]));
            let db = i16::from_le_bytes(pair(&b[3..]));
            let q = u16::from_le_bytes(pair(&b[5..]));
            Band::new(shape, hz.into(), f32::from(db) / 100., f32::from(q) / 100.)
        };
        self.bands.as_chunks::<BAND>().0.iter().map(|b| band(b)).collect()
    }

    pub fn correction(&self) -> Correction {
        Correction { name: self.name.to_owned(), bands: self.bands() }
    }
}

pub fn find(name: &str) -> Option<&'static Model> {
    library().iter().find(|m| m.name.eq_ignore_ascii_case(name))
}

/// Models whose name holds every word of `query`, the closest first.
pub fn search(query: &str, limit: usize) -> Vec<&'static Model> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(usize, &'static Model)> = library()
        .iter()
        .filter_map(|m| {
            let name = m.name.to_lowercase();
            // A word found at the start of a word of the name counts more than inside it.
            let score = words.iter().try_fold(m.name.len(), |sum, word| {
                let at = name.find(word)?;
                let starts = at == 0 || !name.as_bytes()[at - 1].is_ascii_alphanumeric();
                Some(sum + if starts { 0 } else { 100 })
            })?;
            Some((score, m))
        })
        .collect();
    found.sort_by_key(|(score, m)| (*score, m.name));
    found.into_iter().take(limit).map(|(_, m)| m).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_dsp::params::OUTPUT_BANDS;

    #[test]
    fn the_whole_library_is_readable() {
        assert!(library().len() > 6_000);
        for m in library() {
            let bands = m.bands();
            assert!(!m.name.is_empty() && bands.len() <= OUTPUT_BANDS, "{}", m.name);
            for b in bands {
                assert!(
                    (20. ..=20_000.).contains(&b.hz) && b.db.abs() <= 24. && b.q >= 0.1,
                    "{} {b:?}",
                    m.name
                );
            }
        }
    }

    #[test]
    fn a_model_is_found_from_a_few_letters() {
        for (query, name) in [
            ("hd 560s", "Sennheiser HD 560S"),
            ("dt 770 80", "Beyerdynamic DT 770 Pro (80 Ohm)"),
            ("airpods pro", "Apple AirPods Pro"),
            ("arctis nova pro", "SteelSeries Arctis Nova Pro"),
        ] {
            let found = search(query, 8);
            assert!(
                found.iter().any(|m| m.name.starts_with(name)),
                "{query}: {:?}",
                found.iter().map(|m| m.name).collect::<Vec<_>>()
            );
        }
        assert!(search("", 5).is_empty() && search("zzzz", 5).is_empty());
        assert!(find("sennheiser hd 560s").is_some());
    }
}
