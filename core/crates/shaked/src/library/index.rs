//! Full-text ranking with BM25. The docs are small, so it is built in memory in milliseconds and
//! needs no model, no service and nothing to keep up to date.

use std::collections::{BTreeSet, HashMap};

/// How fast a word repeated in a text stops adding to its score, and how much a long text's
/// score is held down: the usual values.
const K1: f64 = 1.2;
const B: f64 = 0.75;

/// Words too common to tell texts apart.
const STOP: [&str; 40] = [
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from", "how",
    "i", "if", "in", "is", "it", "its", "me", "my", "of", "on", "or", "please", "show", "that",
    "the", "there", "this", "to", "we", "what", "where", "which", "why", "with", "you", "your",
];

/// The texts' words, and where each is.
pub(crate) struct Index {
    /// For each word, the texts that have it and how often.
    postings: HashMap<String, Vec<(usize, f64)>>,
    lengths: Vec<f64>,
    average: f64,
}

impl Index {
    pub fn of(texts: impl Iterator<Item = String>) -> Index {
        let mut postings: HashMap<String, Vec<(usize, f64)>> = HashMap::new();
        let mut lengths = vec![];
        for (i, text) in texts.enumerate() {
            let words = words(&text);
            lengths.push(words.len() as f64);
            let mut counts: HashMap<String, f64> = HashMap::new();
            for w in words {
                *counts.entry(w).or_default() += 1.0;
            }
            for (w, n) in counts {
                postings.entry(w).or_default().push((i, n));
            }
        }
        let average = lengths.iter().sum::<f64>() / lengths.len().max(1) as f64;
        Index {
            postings,
            lengths,
            average,
        }
    }

    /// The `limit` texts that match `query` best, best first; equal ones in their own order.
    pub fn search(&self, query: &str, limit: usize) -> Vec<usize> {
        let mut scores: HashMap<usize, f64> = HashMap::new();
        for word in words(query).into_iter().collect::<BTreeSet<_>>() {
            let Some(found) = self.postings.get(&word) else {
                continue;
            };
            let (all, with) = (self.lengths.len() as f64, found.len() as f64);
            let rarity = (1.0 + (all - with + 0.5) / (with + 0.5)).ln();
            for (i, n) in found {
                let long = 1.0 - B + B * self.lengths[*i] / self.average;
                *scores.entry(*i).or_default() += rarity * n * (K1 + 1.0) / (n + K1 * long);
            }
        }
        let mut ranked: Vec<(usize, f64)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked.into_iter().take(limit).map(|(i, _)| i).collect()
    }
}

/// The words of `text`, lower case, with a plain plural `s` removed. A name such as
/// `max_cost_usd` is one word and its parts are words too.
fn words(text: &str) -> Vec<String> {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = vec![];
    for name in text.split(|c| !is_name(c)).filter(|w| !w.is_empty()) {
        let name = name.to_lowercase();
        let parts = name.split('_').filter(|p| !p.is_empty());
        out.extend(parts.map(stem).filter(|w| !STOP.contains(&w.as_str())));
        if name.trim_matches('_').contains('_') {
            out.push(name);
        }
    }
    out
}

fn stem(word: &str) -> String {
    let plural = word.len() > 3 && word.ends_with('s') && !word.ends_with("ss");
    word[..word.len() - usize::from(plural)].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rare_words_decide_and_plurals_match() {
        let texts = [
            "run a run of runs",
            "run a benchmark",
            "benchmarks and runs",
        ];
        let index = Index::of(texts.iter().map(|t| t.to_string()));
        assert_eq!(index.search("the runs", 1), [0]);
        assert_eq!(index.search("benchmark", 5).len(), 2);
        assert!(index.search("how do i", 5).is_empty());
    }

    #[test]
    fn a_settings_name_matches_whole_and_in_parts() {
        assert_eq!(
            words("SHAKEDOWN_MAX_DB"),
            ["shakedown", "max", "db", "shakedown_max_db"]
        );
        assert_eq!(stem("class"), "class");
    }

    #[test]
    fn an_empty_library_finds_nothing() {
        assert!(Index::of(std::iter::empty()).search("run", 5).is_empty());
    }
}
