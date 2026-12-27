//! Turns the engine's block files into passages. Same rules as
//! src/domain/transcript.ts, plus merging the two tracks by time.
use crate::store::Track;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::fs;
use std::path::Path;

const SOFT_PASSAGE_MS: i64 = 20_000;
const MAX_PASSAGE_MS: i64 = 35_000;
const SENTENCE_MS: i64 = 8_000;
const PAUSE_MS: i64 = 1_500;

#[derive(Debug, Deserialize)]
pub struct Block {
    pub version: u32,
    pub index: u32,
    #[serde(rename = "startMs")]
    pub start_ms: i64,
    pub status: String,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Deserialize)]
pub struct Segment {
    pub t0: i64,
    pub t1: i64,
    pub text: String,
    pub words: Vec<(i64, i64, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub t0: i64,
    pub t1: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub track: Track,
    pub t0: i64,
    pub t1: i64,
    pub text: String,
    pub words: Vec<Word>,
}

pub fn words_of(blocks: &mut [Block]) -> Vec<Word> {
    blocks.sort_by_key(|b| b.index);
    let mut words = Vec::new();
    let mut push = |t0, t1, text: &str| {
        let text = text.trim();
        if !text.is_empty() {
            words.push(Word {
                t0,
                t1,
                text: text.to_owned(),
            });
        }
    };
    for segment in blocks.iter().flat_map(|b| &b.segments) {
        if segment.words.is_empty() {
            push(segment.t0, segment.t1, &segment.text);
        }
        for (t0, t1, text) in &segment.words {
            push(*t0, *t1, text);
        }
    }
    words
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '”', '\'', ')', ']'])
        .ends_with(['.', '!', '?', '…'])
}

fn passage(track: Track, words: Vec<Word>) -> Option<Passage> {
    let (t0, t1) = (words.first()?.t0, words.last()?.t1);
    let text = words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    Some(Passage {
        track,
        t0,
        t1,
        text,
        words,
    })
}

pub fn passages_of(track: Track, words: Vec<Word>) -> Vec<Passage> {
    let mut passages = Vec::new();
    let mut current: Vec<Word> = Vec::new();
    for word in words {
        if let (Some(first), Some(previous)) = (current.first(), current.last()) {
            let so_far = previous.t1 - first.t0;
            let done = word.t0 - previous.t1 >= PAUSE_MS
                || word.t1 - first.t0 > MAX_PASSAGE_MS
                || (ends_sentence(&previous.text) && so_far >= SENTENCE_MS)
                || (previous.text.ends_with([',', ';', ':']) && so_far >= SOFT_PASSAGE_MS);
            if done {
                passages.extend(passage(track, std::mem::take(&mut current)));
            }
        }
        current.push(word);
    }
    passages.extend(passage(track, current));
    passages
}

/// Both tracks in the order they were said; ties keep the microphone first.
pub fn merge(tracks: Vec<Vec<Passage>>) -> Vec<Passage> {
    let mut all: Vec<Passage> = tracks.into_iter().flatten().collect();
    all.sort_by_key(|p| p.t0);
    all
}

pub fn read_blocks(dir: &Path, track: Track) -> Result<Vec<Block>> {
    let mut blocks = Vec::new();
    for index in 0.. {
        let path = dir
            .join(track.transcript_dir())
            .join(format!("block-{index:04}.json"));
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        };
        let block: Block =
            serde_json::from_slice(&bytes).with_context(|| path.display().to_string())?;
        if block.version != 1 {
            bail!("versão desconhecida em {}", path.display());
        }
        blocks.push(block);
    }
    Ok(blocks)
}

pub fn read(dir: &Path) -> Result<Vec<Passage>> {
    let mut tracks = Vec::new();
    for track in Track::ALL {
        tracks.push(passages_of(track, words_of(&mut read_blocks(dir, track)?)));
    }
    Ok(merge(tracks))
}

pub fn clock(ms: i64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(t0: i64, t1: i64, text: &str) -> Word {
        Word {
            t0,
            t1,
            text: text.into(),
        }
    }

    fn texts(words: Vec<Word>) -> Vec<String> {
        passages_of(Track::Mic, words)
            .into_iter()
            .map(|p| p.text)
            .collect()
    }

    #[test]
    fn splits_at_pauses_sentences_and_commas() {
        assert_eq!(
            texts(vec![
                word(0, 500, "Oi."),
                word(2000, 2500, "Tudo"),
                word(2600, 3000, "bem?")
            ]),
            ["Oi.", "Tudo bem?"]
        );
        assert_eq!(
            texts(vec![word(0, 8000, "longa.”"), word(8100, 8200, "Outra")]),
            ["longa.”", "Outra"]
        );
        assert_eq!(
            texts(vec![word(0, 7000, "curta."), word(7100, 7200, "segue")]),
            ["curta. segue"]
        );
        assert_eq!(
            texts(vec![
                word(0, 20_000, "vírgula,"),
                word(20_100, 20_200, "corta")
            ]),
            ["vírgula,", "corta"]
        );
    }

    #[test]
    fn never_passes_35_seconds() {
        let words = (0..100)
            .map(|i| word(i * 1000, i * 1000 + 900, "a"))
            .collect();
        assert!(
            passages_of(Track::Mic, words)
                .iter()
                .all(|p| p.t1 - p.t0 <= MAX_PASSAGE_MS)
        );
    }

    #[test]
    fn merges_tracks_by_time() {
        let mine = passages_of(
            Track::Mic,
            vec![word(0, 100, "Oi"), word(9000, 9100, "Certo")],
        );
        let theirs = passages_of(Track::Sys, vec![word(3000, 3100, "Olá")]);
        let order: Vec<_> = merge(vec![mine, theirs])
            .into_iter()
            .map(|p| (p.track, p.text))
            .collect();
        assert_eq!(
            order,
            [
                (Track::Mic, "Oi".into()),
                (Track::Sys, "Olá".into()),
                (Track::Mic, "Certo".into())
            ]
        );
    }

    #[test]
    fn words_missing_times_keep_the_segment_text() {
        let json = r#"{"version":1,"index":0,"startMs":0,"status":"ok","segments":[{"t0":5,"t1":9,"text":" fala ","words":[]}]}"#;
        assert_eq!(
            words_of(&mut [serde_json::from_str(json).unwrap()]),
            [word(5, 9, "fala")]
        );
    }
}
