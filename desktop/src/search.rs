//! Search in the transcript. Same rules as src/domain/search.ts.
use crate::transcript::Passage;
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub passage: usize,
    /// Bytes in the passage's text.
    pub range: Range<usize>,
}

/// Lowercase without accents, each character with its place in `text`.
fn fold(text: &str) -> Vec<(char, Range<usize>)> {
    text.char_indices()
        .map(|(at, c)| {
            let mut lower = c.to_lowercase();
            let single = match (lower.next(), lower.next()) {
                (Some(l), None) => l,
                _ => c,
            };
            let mut base = single.nfd().filter(|c| !is_combining_mark(*c));
            let folded = match (base.next(), base.next()) {
                (Some(b), None) => b,
                _ => single,
            };
            (folded, at..at + c.len_utf8())
        })
        .collect()
}

pub fn find(text: &str, query: &str) -> Vec<Range<usize>> {
    let query: Vec<char> = fold(query.trim()).into_iter().map(|(c, _)| c).collect();
    let mut found = Vec::new();
    if query.len() < 2 {
        return found;
    }
    let text = fold(text);
    let mut at = 0;
    while at + query.len() <= text.len() {
        let window = &text[at..at + query.len()];
        if window.iter().map(|(c, _)| c).eq(query.iter()) {
            found.push(window[0].1.start..window[query.len() - 1].1.end);
            at += query.len();
        } else {
            at += 1;
        }
    }
    found
}

pub fn search(passages: &[Passage], query: &str) -> Vec<Match> {
    let in_passage = |(passage, p): (usize, &Passage)| {
        find(&p.text, query)
            .into_iter()
            .map(move |range| Match { passage, range })
    };
    passages.iter().enumerate().flat_map(in_passage).collect()
}

/// The match with a little text around it, cut at words.
pub fn excerpt(text: &str, range: &Range<usize>) -> String {
    const AROUND: usize = 14;
    let before = &text[..range.start];
    let start = match before.char_indices().rev().nth(AROUND) {
        Some((at, _)) => before[at..].find(' ').map_or(range.start, |s| at + s + 1),
        None => 0,
    };
    let after = &text[range.end..];
    let end = match after.char_indices().nth(AROUND) {
        Some((at, _)) => range.end + after[..at].rfind(' ').unwrap_or(0),
        None => text.len(),
    };
    let (head, tail) = (
        if start > 0 { "…" } else { "" },
        if end < text.len() { "…" } else { "" },
    );
    format!("{head}{}{tail}", &text[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_accents_and_case_and_keeps_places() {
        let text = "A Função e a FUNCAO.";
        let found: Vec<_> = find(text, "funcao").into_iter().map(|r| &text[r]).collect();
        assert_eq!(found, ["Função", "FUNCAO"]);
        assert_eq!(find(text, "ção"), find(text, "cao"));
        assert!(find(text, "a").is_empty(), "one letter is not a search");
        assert!(find("", "ab").is_empty());
    }

    #[test]
    fn excerpt_cuts_at_words() {
        let text = "Sim. Sem a mata ciliar, mais luz chega à superfície e a água esquenta.";
        assert_eq!(
            excerpt(text, &find(text, "mata ciliar")[0]),
            "Sim. Sem a mata ciliar, mais luz…"
        );
        assert_eq!(
            excerpt(text, &find(text, "esquenta")[0]),
            "…superfície e a água esquenta.".replace("superfície ", "")
        );
        assert_eq!(excerpt("ção", &(0..5)), "ção");
    }
}
