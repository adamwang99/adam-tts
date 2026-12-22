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

static SHUSH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\[\s*(su[yỵ]+t+)\s*\]|\b(su(?:[yỵ]*ỵ[yỵ]*|y{2,})t+|sh{2,})\b").expect("valid pattern")
});

/// The text without `[cười]`, `[thở dài]`, `[hắng giọng]` and `[suỵt]`, which are
/// sounds and not words. Other brackets stay.
pub fn without_cues(text: &str) -> String {
    let keep = |found: &regex::Captures| if is_cue(found[0].trim()) || SHUSH.is_match(&found[0]) && found[0].trim().chars().count() < 14 { String::new() } else { found[0].to_string() };
    BRACKETS.replace_all(text, keep).trim().to_string()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Speech(String),
    Pause(u64),
    /// A breath in place of "suỵt"; `long` when it was typed drawn out.
    Shush { long: bool },
}

/// Speech, with every "suỵt" or "shh" that someone makes taken out of it. As a
/// word in a sentence ("anh suỵt một tiếng") it is still read.
fn shushes(text: &str, out: &mut Vec<Piece>) {
    let speech = |part: &str, out: &mut Vec<Piece>| {
        if part.chars().any(char::is_alphanumeric) {
            out.push(Piece::Speech(part.trim().to_string()));
        }
    };
    let mut last = 0;
    for caps in SHUSH.captures_iter(text) {
        let whole = caps.get(0).expect("match");
        let ends = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && !matches!(c, ',' | '\'' | '’'));
        let before = text[last..whole.start()].trim_end().chars().next_back();
        let after = text[whole.end()..].trim_start().chars().next();
        let alone = ends(before) || before == Some(',') && after.is_none_or(|c| !c.is_alphanumeric());
        if caps.get(1).is_none() && !alone {
            continue;
        }
        speech(&text[last..whole.start()], out);
        let word = caps.get(1).or_else(|| caps.get(2)).expect("one of the two");
        let held = word.as_str().chars().filter(|c| matches!(c.to_lowercase().next(), Some('y' | 'ỵ' | 'h'))).count();
        out.push(Piece::Shush { long: held > if word.as_str().to_lowercase().starts_with("sh") { 3 } else { 1 } });
        let rest = &text[whole.end()..];
        last = whole.end() + rest.len() - rest.trim_start_matches(|c: char| c.is_whitespace() || ",.!…~-".contains(c)).len();
    }
    speech(&text[last..], out);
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
            shushes(part, out);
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
    fn a_shush_is_a_breath_and_not_a_word() {
        let say = |t: &str| Piece::Speech(t.into());
        let (short, long) = (Piece::Shush { long: false }, Piece::Shush { long: true });
        assert_eq!(pieces("Suỵt, nói nhỏ thôi."), vec![short.clone(), say("nói nhỏ thôi.")]);
        assert_eq!(pieces("Suyyyyyt... nói nhỏ thôi."), vec![long.clone(), say("nói nhỏ thôi.")]);
        assert_eq!(pieces("Con ngủ rồi. Suỵt suỵt!"), vec![say("Con ngủ rồi."), short.clone(), short.clone()]);
        assert_eq!(pieces("Khẽ thôi, [suỵt] mẹ đang ngủ"), vec![say("Khẽ thôi,"), short.clone(), say("mẹ đang ngủ")]);
        assert_eq!(pieces("Shhhh! Be quiet."), vec![long, say("Be quiet.")]);
        assert_eq!(pieces("Khẽ nào, suỵt!"), vec![say("Khẽ nào,"), short]);
    }

    #[test]
    fn a_shush_told_about_is_still_read() {
        for text in ["Anh ấy suỵt một tiếng.", "Cô cười, suỵt một cái rồi đi.", "Suýt nữa thì ngã.", "Tôi suýt ngã.", "Xe buýt SH mới"] {
            assert_eq!(pieces(text), vec![Piece::Speech(text.into())]);
        }
    }

    #[test]
    fn only_known_cues_are_taken_out() {
        assert_eq!(without_cues("[cười] Vui quá [Thở dài], rồi [laugh]"), "Vui quá, rồi");
        assert_eq!(without_cues("Xem [phụ lục 1] nhé"), "Xem [phụ lục 1] nhé");
        assert_eq!(without_cues("[hắng giọng]"), "");
        assert_eq!(without_cues("Khẽ thôi [suỵt] nhé"), "Khẽ thôi nhé");
    }

    #[test]
    fn batch_drops_blank_parts() {
        assert_eq!(split_batch("tập 1 || || tập 2||"), vec!["tập 1", "tập 2"]);
    }
}
