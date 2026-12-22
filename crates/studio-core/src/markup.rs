//! Inline markup: `||` splits a text into separate files, `<break:500ms>` and
//! friends insert an exact pause.

use std::sync::LazyLock;

use regex::Regex;
use vieneu_core::frontend::is_cue;

const MAX_PAUSE_MS: u64 = 10_000;

static PAUSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)<break\s*(?::|time\s*=\s*["']?)\s*(\d+(?:\.\d+)?)\s*(ms|s)["']?\s*/?>|\[(?:pause|nghỉ|nghi)\s*:?\s*(\d+(?:\.\d+)?)\s*(ms|s)?\]"#,
    )
    .expect("valid pattern")
});

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\[[^\]]+\]").expect("valid pattern"));

/// The text without `[cười]`, `[thở dài]` and `[hắng giọng]`, which are sounds
/// and not words. Other brackets stay.
pub fn without_cues(text: &str) -> String {
    let keep = |found: &regex::Captures| if is_cue(found[0].trim()) { String::new() } else { found[0].to_string() };
    BRACKETS.replace_all(text, keep).trim().to_string()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Speech(String),
    Pause(u64),
}

/// The parts between `||` separators, blank ones dropped.
pub fn split_batch(text: &str) -> Vec<String> {
    text.split("||").map(str::trim).filter(|p| !p.is_empty()).map(str::to_string).collect()
}

pub fn pieces(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut last = 0;
    let speech = |part: &str, out: &mut Vec<Piece>| {
        if part.chars().any(char::is_alphanumeric) {
            out.push(Piece::Speech(part.trim().to_string()));
        }
    };
    for caps in PAUSE.captures_iter(text) {
        let whole = caps.get(0).expect("match");
        speech(&text[last..whole.start()], &mut out);
        last = whole.end();
        let value = caps.get(1).or_else(|| caps.get(3)).map_or("0", |m| m.as_str());
        let unit = caps.get(2).or_else(|| caps.get(4)).map_or("s", |m| m.as_str());
        let value: f64 = value.parse().unwrap_or(0.0);
        let ms = if unit.eq_ignore_ascii_case("ms") { value } else { value * 1000.0 };
        out.push(Piece::Pause((ms as u64).min(MAX_PAUSE_MS)));
    }
    speech(&text[last..], &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_pause_spelling() {
        let got = pieces("Một <break:500ms> hai <break time=\"1.5s\"/> ba [nghỉ 2s] bốn [pause 300ms]");
        assert_eq!(
            got,
            vec![
                Piece::Speech("Một".into()),
                Piece::Pause(500),
                Piece::Speech("hai".into()),
                Piece::Pause(1500),
                Piece::Speech("ba".into()),
                Piece::Pause(2000),
                Piece::Speech("bốn".into()),
                Piece::Pause(300),
            ]
        );
    }

    #[test]
    fn pauses_are_capped_and_emotion_cues_survive() {
        assert_eq!(pieces("<break:99s>"), vec![Piece::Pause(10_000)]);
        assert_eq!(pieces("[cười] Vui quá"), vec![Piece::Speech("[cười] Vui quá".into())]);
    }

    #[test]
    fn only_known_cues_are_taken_out() {
        assert_eq!(without_cues("[cười] Vui quá [Thở dài], rồi [laugh]"), "Vui quá, rồi");
        assert_eq!(without_cues("Xem [phụ lục 1] nhé"), "Xem [phụ lục 1] nhé");
        assert_eq!(without_cues("[hắng giọng]"), "");
    }

    #[test]
    fn batch_drops_blank_parts() {
        assert_eq!(split_batch("tập 1 || || tập 2||"), vec!["tập 1", "tập 2"]);
    }
}
