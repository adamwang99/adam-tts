//! Pronunciation dictionary: whole-word replacements applied before reading.
//! Subtitles keep the original spelling.

use regex::{NoExpand, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub match_case: bool,
}

pub struct Dictionary(Vec<(regex::Regex, String)>);

impl Dictionary {
    pub fn new(entries: &[Entry]) -> Self {
        let mut entries: Vec<_> = entries.iter().filter(|e| !e.from.trim().is_empty()).collect();
        // Longer phrases first, so "AI World" wins over "AI".
        entries.sort_by_key(|e| std::cmp::Reverse(e.from.chars().count()));
        let compile = |e: &&Entry| {
            let from = e.from.trim();
            let edge = |c: Option<char>| if c.is_some_and(char::is_alphanumeric) { r"\b" } else { "" };
            let pattern =
                format!("{}{}{}", edge(from.chars().next()), regex::escape(from), edge(from.chars().last()));
            let regex = RegexBuilder::new(&pattern).case_insensitive(!e.match_case).build().ok()?;
            Some((regex, e.to.trim().to_string()))
        };
        Self(entries.iter().filter_map(compile).collect())
    }

    pub fn apply(&self, text: &str) -> String {
        self.0.iter().fold(text.to_string(), |text, (from, to)| {
            from.replace_all(&text, NoExpand(to)).into_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(from: &str, to: &str, match_case: bool) -> Entry {
        Entry { from: from.into(), to: to.into(), match_case }
    }

    #[test]
    fn replaces_whole_words_longest_first() {
        let dictionary = Dictionary::new(&[entry("AI", "ây ai", true), entry("AI World", "ây ai guồn", false)]);
        assert_eq!(dictionary.apply("AI World nói về AI, mai gặp"), "ây ai guồn nói về ây ai, mai gặp");
        assert_eq!(dictionary.apply("ai đó"), "ai đó");
    }

    #[test]
    fn replacement_is_literal() {
        assert_eq!(Dictionary::new(&[entry("giá", "$1", false)]).apply("giá tốt"), "$1 tốt");
    }
}
