//! Dialogue scripts: `@Lan (vui): words`. The `@` and the mood are optional,
//! and a line without a name belongs to whoever spoke last.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

const NAME_CHARS: usize = 30;

static MARKED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^@\s*([^:：()\[\]]+?)\s*(?:[(\[]([^)\]]*)[)\]])?\s*[:：]\s*(.*)$").expect("valid pattern"));
/// Without `@`, sentence marks rule a name out: "Anh nói. Rồi: …" is narration.
static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([^@:：()\[\].,!?…]+?)\s*(?:[(\[]([^)\]]*)[)\]])?\s*[:：]\s+(\S.*)$").expect("valid pattern")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emotion {
    Slow,
    Whisper,
    Happy,
    Excited,
    Angry,
    Tired,
    Breathless,
    Afraid,
}

/// Spellings without marks; the first is what the app writes.
const WORDS: &[(Emotion, &[&str])] = &[
    (Emotion::Slow, &["cham rai", "cham dai", "cham", "tu tu"]),
    (Emotion::Whisper, &["noi tham", "thi tham", "tham"]),
    (Emotion::Happy, &["vui", "vui ve", "cuoi"]),
    (Emotion::Excited, &["hao hung", "phan khich"]),
    (Emotion::Angry, &["gian du", "gian", "tuc gian"]),
    (Emotion::Tired, &["met nhoc", "met", "met moi"]),
    (Emotion::Breathless, &["hon hen", "tho doc"]),
    (Emotion::Afraid, &["lo so", "so", "so hai", "hoang so"]),
];

impl Emotion {
    pub fn parse(word: &str) -> Option<Self> {
        let word = plain(word);
        WORDS.iter().find(|(_, words)| words.contains(&word.as_str())).map(|(emotion, _)| *emotion)
    }
}

/// Lower case, without Vietnamese marks, single spaces.
fn plain(text: &str) -> String {
    let bare: String = text
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .map(|c| if matches!(c, 'đ' | 'Đ') { 'd' } else { c })
        .collect();
    bare.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// `None` for words before anyone was named.
    pub name: Option<String>,
    pub emotion: Option<Emotion>,
    /// A mood the app does not know, as typed.
    pub unknown: Option<String>,
    pub text: String,
}

pub fn parse(source: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut speaker: Option<String> = None;
    // `@Lan (vui):` alone on a line sets the mood of the next line.
    let mut waiting: Option<(Option<Emotion>, Option<String>)> = None;
    for raw in source.lines() {
        let raw: String = raw.trim().trim_start_matches('\u{feff}').nfc().collect();
        if raw.is_empty() {
            continue;
        }
        let found = MARKED.captures(&raw).or_else(|| PLAIN.captures(&raw)).filter(|c| {
            c[1].chars().count() <= NAME_CHARS && c[1].chars().any(char::is_alphabetic)
        });
        let Some(found) = found else {
            let (emotion, unknown) = waiting.take().unwrap_or_default();
            lines.push(Line { name: speaker.clone(), emotion, unknown, text: raw });
            continue;
        };
        speaker = Some(found[1].split_whitespace().collect::<Vec<_>>().join(" "));
        let mood = found.get(2).map(|m| m.as_str().trim()).filter(|m| !m.is_empty());
        let emotion = mood.and_then(Emotion::parse);
        let unknown = mood.filter(|_| emotion.is_none()).map(str::to_string);
        let text = found[3].trim().to_string();
        if text.is_empty() {
            waiting = Some((emotion, unknown));
        } else {
            waiting = None;
            lines.push(Line { name: speaker.clone(), emotion, unknown, text });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: Option<&str>, emotion: Option<Emotion>, text: &str) -> Line {
        Line { name: name.map(Into::into), emotion, unknown: None, text: text.into() }
    }

    #[test]
    fn reads_names_moods_and_narration() {
        let got = parse(
            "Trời đã tối.\n@Lan (vui): Con được điểm mười rồi!\nMẹ ơi!\n\n@Anh Minh [nói thầm]: Nhỏ thôi: con ngủ.\nLan: Dạ.",
        );
        assert_eq!(
            got,
            [
                line(None, None, "Trời đã tối."),
                line(Some("Lan"), Some(Emotion::Happy), "Con được điểm mười rồi!"),
                line(Some("Lan"), None, "Mẹ ơi!"),
                line(Some("Anh Minh"), Some(Emotion::Whisper), "Nhỏ thôi: con ngủ."),
                line(Some("Lan"), None, "Dạ."),
            ]
        );
    }

    #[test]
    fn a_name_alone_sets_the_next_line() {
        assert_eq!(parse("@Lan (giận dữ):\nĐủ rồi!"), [line(Some("Lan"), Some(Emotion::Angry), "Đủ rồi!")]);
    }

    #[test]
    fn narration_with_a_colon_or_a_time_is_not_a_name() {
        for text in ["Anh nói. Rồi im: không ai đáp", "8:30 sáng mai gặp nhau", "https://adam.vn", "Email @lan để hỏi"] {
            assert_eq!(parse(text), [line(None, None, text)], "{text}");
        }
    }

    #[test]
    fn moods_match_with_or_without_marks() {
        for (word, emotion) in [
            ("Chậm dãi", Emotion::Slow),
            ("cham rai", Emotion::Slow),
            ("GIẬN DỮ", Emotion::Angry),
            ("hổn  hển", Emotion::Breathless),
            ("lo sợ", Emotion::Afraid),
            ("mệt nhọc", Emotion::Tired),
            ("hào hứng", Emotion::Excited),
        ] {
            assert_eq!(Emotion::parse(word), Some(emotion), "{word}");
        }
        assert_eq!(parse("@Lan (buồn): Thôi.")[0].unknown.as_deref(), Some("buồn"));
    }
}
