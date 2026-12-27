//! TXT, Markdown and SRT. Same rules as src/domain/export.ts, plus who is
//! speaking when the recording has both tracks.
use crate::transcript::{Passage, Word, clock};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Txt,
    Markdown,
    Srt,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Txt, Format::Markdown, Format::Srt];

    pub fn label(self) -> &'static str {
        match self {
            Format::Txt => "TXT",
            Format::Markdown => "Markdown",
            Format::Srt => "SRT",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Txt => "txt",
            Format::Markdown => "md",
            Format::Srt => "srt",
        }
    }
}

pub fn file_name(title: &str, format: Format) -> String {
    let plain: String = title
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        .collect();
    let base: String = plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
        .chars()
        .take(60)
        .collect();
    let base = if base.is_empty() {
        "transcricao"
    } else {
        &base
    };
    format!("{base}.{}", format.extension())
}

pub fn export(format: Format, title: &str, passages: &[Passage], meta: &str) -> String {
    match format {
        Format::Txt => to_txt(title, passages),
        Format::Markdown => to_markdown(title, passages, meta),
        Format::Srt => to_srt(passages),
    }
}

/// Both tracks have speech, so the text says whose it is.
fn is_conversation(passages: &[Passage]) -> bool {
    passages.iter().any(|p| p.track != passages[0].track)
}

fn body(passages: &[Passage], line: impl Fn(&Passage, &str) -> String) -> String {
    let named = is_conversation(passages);
    let speaker = |p: &Passage| {
        if named {
            format!("{}: ", p.track.label())
        } else {
            String::new()
        }
    };
    passages
        .iter()
        .map(|p| line(p, &speaker(p)))
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn to_txt(title: &str, passages: &[Passage]) -> String {
    format!(
        "{title}\n\n{}\n",
        body(passages, |p, who| format!("{who}{}", p.text))
    )
}

pub fn to_markdown(title: &str, passages: &[Passage], meta: &str) -> String {
    let body = body(passages, |p, who| {
        format!("**[{}]** {who}{}", clock(p.t0), p.text)
    });
    format!("# {title}\n\n_{meta}_\n\n{body}\n")
}

const MAX_CUE_MS: i64 = 6_000;
const MAX_CUE_CHARS: usize = 84;

#[derive(Debug, PartialEq)]
struct Cue {
    t0: i64,
    t1: i64,
    text: String,
}

fn joined(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn chars(words: &[Word]) -> usize {
    joined(words).chars().count()
}

fn span(words: &[Word]) -> i64 {
    words.last().map_or(0, |l| l.t1) - words.first().map_or(0, |f| f.t0)
}

fn fits(words: &[Word]) -> bool {
    span(words) <= MAX_CUE_MS && chars(words) <= MAX_CUE_CHARS
}

/// Subtitle cues of at most ~6 s and two lines. A corrected passage has no
/// timing for its new words, so it is spread over its own time span.
fn cues_of(passages: &[Passage]) -> Vec<Cue> {
    let mut cues = Vec::new();
    for p in passages {
        if p.edited() {
            let parts = split_text(&p.text);
            let step = (p.t1 - p.t0) as f64 / parts.len() as f64;
            let at = |i: usize| p.t0 + (i as f64 * step).round() as i64;
            cues.extend(parts.into_iter().enumerate().map(|(i, text)| Cue {
                t0: at(i),
                t1: at(i + 1),
                text,
            }));
            continue;
        }
        let mut cuts = vec![0];
        for end in 1..=p.words.len() {
            let start = cuts[cuts.len() - 1];
            if end - start > 1 && !fits(&p.words[start..end]) {
                cuts.push(end - 1);
            }
        }
        cuts.push(p.words.len());
        rebalance_tail(&p.words, &mut cuts);
        cues.extend(
            cuts.windows(2)
                .map(|c| &p.words[c[0]..c[1]])
                .filter(|g| !g.is_empty())
                .map(|g| Cue {
                    t0: g[0].t0,
                    t1: g[g.len() - 1].t1,
                    text: joined(g),
                }),
        );
    }
    cues
}

/// Greedy filling can leave one short word alone in the last cue. The last two
/// are split again where they come out most even and still fit.
fn rebalance_tail(words: &[Word], cuts: &mut [usize]) {
    let [.., start, middle, end] = cuts else {
        return;
    };
    let last = &words[*middle..*end];
    if span(last) >= 1_500 && chars(last) >= 20 {
        return;
    }
    let uneven = |cut: usize| chars(&words[*start..cut]).abs_diff(chars(&words[cut..*end]));
    let mut best = *middle;
    for cut in *start + 1..*end {
        if fits(&words[*start..cut]) && fits(&words[cut..*end]) && uneven(cut) < uneven(best) {
            best = cut;
        }
    }
    *middle = best;
}

fn split_text(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    for word in text.split(' ') {
        let line = &parts[parts.len() - 1];
        if line.is_empty() {
            parts.pop();
            parts.push(word.to_owned());
        } else if line.chars().count() + 1 + word.chars().count() > MAX_CUE_CHARS {
            parts.push(word.to_owned());
        } else {
            let line = format!("{line} {word}");
            parts.pop();
            parts.push(line);
        }
    }
    parts
}

/// Breaks a long cue into two lines at the space nearest the middle.
fn two_lines(text: &str) -> String {
    let length = text.chars().count();
    if length <= 42 {
        return text.to_owned();
    }
    let spaces = text
        .char_indices()
        .enumerate()
        .filter(|(_, (_, c))| *c == ' ');
    match spaces.min_by_key(|(i, _)| (2 * i).abs_diff(length)) {
        Some((_, (at, _))) => format!("{}\n{}", &text[..at], &text[at + 1..]),
        None => text.to_owned(),
    }
}

fn srt_time(ms: i64) -> String {
    let t = ms.max(0);
    format!(
        "{:02}:{:02}:{:02},{:03}",
        t / 3_600_000,
        t / 60_000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}

pub fn to_srt(passages: &[Passage]) -> String {
    let mut cues = cues_of(passages);
    cues.sort_by_key(|c| c.t0);
    let entry = |(i, c): (usize, &Cue)| {
        format!(
            "{}\n{} --> {}\n{}\n",
            i + 1,
            srt_time(c.t0),
            srt_time(c.t1.max(c.t0 + 300)),
            two_lines(&c.text)
        )
    };
    cues.iter()
        .enumerate()
        .map(entry)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Track;
    use crate::transcript::{merge, passages_of};

    fn said(track: Track, t0: i64, text: &str) -> Vec<Passage> {
        let words = text.split(' ').enumerate();
        let words = words.map(|(i, w)| Word {
            t0: t0 + i as i64 * 400,
            t1: t0 + i as i64 * 400 + 350,
            text: w.into(),
        });
        passages_of(track, words.collect(), &Default::default())
    }

    #[test]
    fn names_the_speakers_only_in_a_conversation() {
        let mine = said(Track::Mic, 5000, "Oi, tudo bem?");
        assert_eq!(to_txt("Aula", &mine), "Aula\n\nOi, tudo bem?\n");
        let both = merge(vec![mine, said(Track::Sys, 0, "Bom dia.")]);
        assert_eq!(
            to_txt("Aula", &both),
            "Aula\n\nOs outros: Bom dia.\n\nEu: Oi, tudo bem?\n"
        );
        assert_eq!(
            to_markdown("Aula", &both, "m").lines().nth(6),
            Some("**[0:00:05]** Eu: Oi, tudo bem?")
        );
        assert_eq!(to_txt("Vazia", &[]), "Vazia\n\n\n");
    }

    #[test]
    fn subtitles_stay_short_and_leave_no_word_alone() {
        let passages = said(Track::Mic, 0, &["palavra"; 31].join(" "));
        let cues = cues_of(&passages);
        assert!(
            cues.iter()
                .all(|c| c.t1 - c.t0 <= MAX_CUE_MS && c.text.chars().count() <= MAX_CUE_CHARS)
        );
        assert!(cues.last().unwrap().text.contains(' '));
        assert_eq!(
            cues.iter()
                .map(|c| c.text.split(' ').count())
                .sum::<usize>(),
            31
        );
        let first = to_srt(&passages);
        assert!(first.starts_with("1\n00:00:00,000 --> 00:00:0"), "{first}");
    }

    #[test]
    fn a_corrected_passage_is_spread_over_its_time() {
        let mut p = said(Track::Mic, 0, "um dois três");
        p[0].text = ["corrigido"; 12].join(" ");
        let cues = cues_of(&p);
        assert_eq!(cues.len(), 2);
        assert_eq!((cues[0].t0, cues[1].t1), (p[0].t0, p[0].t1));
    }

    #[test]
    fn safe_file_names() {
        assert_eq!(
            file_name("Aula 7 — séries de Taylor!", Format::Srt),
            "aula-7-series-de-taylor.srt"
        );
        assert_eq!(file_name("///", Format::Txt), "transcricao.txt");
    }
}
