use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;

pub fn normalize(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    for character in text.nfd().flat_map(char::to_lowercase) {
        if character == '\u{303}' && normalized.ends_with('n') {
            normalized.pop();
            normalized.push('ñ');
        } else if get_general_category(character) != GeneralCategory::NonspacingMark {
            normalized.push(character);
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn folds_case_and_nonspacing_marks_but_preserves_enye() {
        for (input, expected) in [
            ("TAURÍ AÑO ANO", "tauri año ano"),
            ("AN\u{303}O", "año"),
            ("A\u{34f}\u{20dd} का", "a\u{20dd} का"),
        ] {
            assert_eq!(normalize(input), expected);
        }
    }
}
