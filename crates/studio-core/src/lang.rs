//! Vietnamese or English, per sentence. Any Vietnamese letter decides; text
//! typed without diacritics falls back to counting common words.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Vi,
    En,
}

const VI_LETTERS: &str = "ăâđêôơưàảãáạằẳẵắặầẩẫấậèẻẽéẹềểễếệìỉĩíịòỏõóọồổỗốộờởỡớợùủũúụừửữứựỳỷỹýỵ";
const EN_WORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "of", "to", "in", "is", "are", "was", "were", "be", "it", "that",
    "this", "for", "on", "with", "as", "at", "by", "from", "you", "your", "we", "our", "they", "he",
    "she", "his", "her", "i", "my", "me", "not", "but", "have", "has", "had", "will", "would", "can",
    "could", "should", "do", "does", "did", "what", "how", "when", "where", "who", "why", "there",
    "please", "thank", "thanks", "hello", "good", "yes", "just", "let", "so", "if", "then", "all",
];
const VI_WORDS: &[&str] = &[
    "la", "va", "cua", "khong", "nhung", "nguoi", "trong", "duoc", "voi", "cho", "mot", "cac", "nay",
    "khi", "da", "dang", "se", "toi", "ban", "anh", "em", "chi", "ong", "ba", "xin", "chao", "cam",
    "on", "nhu", "thi", "ma", "den", "ra", "vao", "gi", "roi", "cung", "rat",
];

pub fn detect(text: &str) -> Lang {
    let lower = text.to_lowercase();
    // Combining marks cover text in decomposed form.
    let is_vi = |c: char| VI_LETTERS.contains(c) || matches!(c, '\u{300}'..='\u{31b}' | '\u{323}');
    if lower.chars().any(is_vi) {
        return Lang::Vi;
    }
    let (mut en, mut vi, mut words) = (0, 0, 0);
    for word in lower.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        words += 1;
        en += usize::from(EN_WORDS.contains(&word));
        vi += usize::from(VI_WORDS.contains(&word));
    }
    if words == 0 || vi > en {
        Lang::Vi
    } else {
        Lang::En
    }
}

/// Vietnamese typed without its marks, which the engines read badly. Needs a
/// few words to be sure, and Vietnamese words to outnumber English ones.
pub fn is_unaccented_vietnamese(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.chars().any(|c| VI_LETTERS.contains(c) || matches!(c, '\u{300}'..='\u{31b}' | '\u{323}')) {
        return false;
    }
    let (mut en, mut vi, mut words) = (0, 0, 0);
    for word in lower.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        words += 1;
        en += usize::from(EN_WORDS.contains(&word));
        vi += usize::from(VI_WORDS.contains(&word));
    }
    words >= 5 && vi >= 3 && vi > en
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_vietnamese_without_marks() {
        assert!(is_unaccented_vietnamese("xin chao cac ban, hom nay toi se noi ve AI"));
        assert!(!is_unaccented_vietnamese("Xin chào các bạn, hôm nay tôi sẽ nói về AI"));
        assert!(!is_unaccented_vietnamese("The cat is on the mat and it is happy"));
        assert!(!is_unaccented_vietnamese("toi la Nam"), "too short to be sure");
        assert!(!is_unaccented_vietnamese(""));
    }

    #[test]
    fn tells_the_two_languages_apart() {
        assert_eq!(detect("Xin chào anh chị"), Lang::Vi);
        assert_eq!(detect("Team marketing cần hoàn thành campaign"), Lang::Vi);
        assert_eq!(detect("The quick brown fox jumps"), Lang::En);
        assert_eq!(detect("Amazing support"), Lang::En);
        assert_eq!(detect("xin chao cac ban, toi la Nam"), Lang::Vi);
        assert_eq!(detect("2026"), Lang::Vi);
    }
}
