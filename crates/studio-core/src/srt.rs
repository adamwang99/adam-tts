//! SubRip reading and writing.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

const CUE_CHARS: usize = 84;

fn parse_time(text: &str) -> Option<u64> {
    let text = text.trim().split_whitespace().next()?.replace(',', ".");
    let mut total = 0f64;
    for part in text.split(':') {
        total = total * 60.0 + part.parse::<f64>().ok()?;
    }
    Some((total * 1000.0).round() as u64)
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '<' | '{' => depth += 1,
            '>' | '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse(source: &str) -> Result<Vec<Cue>> {
    let source = source.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues: Vec<Cue> = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let Some((start, end)) = lines[i].split_once("-->") else {
            i += 1;
            continue;
        };
        let (Some(start_ms), Some(end_ms)) = (parse_time(start), parse_time(end)) else {
            bail!("line {}: unreadable time code", i + 1);
        };
        i += 1;
        let mut body = Vec::new();
        while i < lines.len() && !lines[i].trim().is_empty() && !lines[i].contains("-->") {
            body.push(lines[i]);
            i += 1;
        }
        // A cue that runs into the next one without a blank line also swallows its number.
        if i < lines.len() && lines[i].contains("-->") {
            body.pop();
        }
        let text = strip_tags(&body.join(" "));
        if text.chars().any(char::is_alphanumeric) {
            cues.push(Cue { start_ms, end_ms: end_ms.max(start_ms), text });
        }
    }
    if cues.is_empty() {
        bail!("no subtitles found in this file");
    }
    cues.sort_by_key(|cue| cue.start_ms);
    Ok(cues)
}

fn stamp(ms: u64) -> String {
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn format(cues: &[Cue]) -> String {
    cues.iter()
        .enumerate()
        .map(|(i, cue)| {
            format!("{}\r\n{} --> {}\r\n{}\r\n\r\n", i + 1, stamp(cue.start_ms), stamp(cue.end_ms), cue.text)
        })
        .collect()
}

/// Split one spoken stretch into readable subtitles, sharing its time by length.
pub fn split_cue(cue: &Cue) -> Vec<Cue> {
    let total = cue.text.chars().count();
    if total <= CUE_CHARS {
        return vec![cue.clone()];
    }
    let parts = total.div_ceil(CUE_CHARS);
    let target = total.div_ceil(parts);
    let mut lines: Vec<String> = vec![String::new()];
    for word in cue.text.split_whitespace() {
        let more = lines.len() < parts;
        let line = lines.last_mut().expect("never empty");
        if more && line.chars().count() >= target {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    let chars: usize = lines.iter().map(|l| l.chars().count()).sum();
    let span = cue.end_ms - cue.start_ms;
    let mut seen = 0;
    lines
        .into_iter()
        .map(|text| {
            let start_ms = cue.start_ms + span * seen as u64 / chars as u64;
            seen += text.chars().count();
            Cue { start_ms, end_ms: cue.start_ms + span * seen as u64 / chars as u64, text }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let cues = parse("1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Xin chào</i>\r\nbạn\r\n\r\n2\r\n01:00:00.250 --> 01:00:02.000\r\nTạm biệt\r\n").unwrap();
        assert_eq!(cues[0], Cue { start_ms: 1500, end_ms: 3000, text: "Xin chào bạn".into() });
        assert_eq!(cues[1].start_ms, 3_600_250);
        assert_eq!(parse(&format(&cues)).unwrap(), cues);
    }

    #[test]
    fn missing_blank_line_does_not_read_the_number() {
        let cues = parse("1\n00:00:01,000 --> 00:00:02,000\nMột\n2\n00:00:03,000 --> 00:00:04,000\nHai").unwrap();
        assert_eq!(cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Một", "Hai"]);
    }

    #[test]
    fn refuses_prose() {
        assert!(parse("chỉ là văn bản").is_err());
    }

    #[test]
    fn long_speech_becomes_several_cues_covering_the_same_time() {
        let cue = Cue { start_ms: 1000, end_ms: 11_000, text: "từ ngữ ".repeat(30).trim().to_string() };
        let parts = split_cue(&cue);
        assert!(parts.len() >= 3 && parts.iter().all(|p| p.text.chars().count() <= CUE_CHARS + 8));
        assert_eq!((parts[0].start_ms, parts.last().unwrap().end_ms), (1000, 11_000));
        assert_eq!(parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" "), cue.text);
    }
}
