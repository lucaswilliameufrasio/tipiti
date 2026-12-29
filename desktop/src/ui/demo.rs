//! Made-up states for the tests and for `--snap` in debug builds, which draws
//! a screen to a PNG without opening a window:
//! `cargo run -- --snap inicio.png --scene inicio`.
use super::*;
use crate::transcript::{Edits, Transcript, Word, merge, passages_of};
use std::time::Duration;

type Scene = (&'static str, fn(&mut State));

pub const SCENES: &[Scene] = &[
    ("inicio", home),
    ("gravando", recording),
    ("leitura", reading),
    ("vazio", empty),
    ("microfones", microphones),
    ("saidas", outputs),
    ("corrigindo", correcting),
    ("compactar", unpacked),
];

const DAY: i64 = 86_400_000;
/// 18 December 2026, noon in Brazil.
const TODAY: i64 = 1_797_606_000_000;

fn item(
    days_ago: i64,
    title: &str,
    minutes: i64,
    seconds: i64,
    done: usize,
    planned: usize,
) -> Item {
    let id = format!("demo-{days_ago}");
    Item {
        dir: PathBuf::from("/nao-existe").join(&id),
        meta: Meta {
            version: 1,
            id,
            title: title.into(),
            created_at: TODAY - days_ago * DAY,
        },
        duration_ms: (minutes * 60 + seconds) * 1000,
        done,
        planned,
        lock: Lock::None,
        unpacked: 0,
    }
}

pub fn home(s: &mut State) {
    s.items = vec![
        item(0, "Planejamento do semestre", 42, 10, 0, 0),
        item(1, "Ecologia de rios urbanos", 58, 20, 59, 59),
        item(2, "Grupo de pesquisa", 31, 48, 0, 0),
        item(3, "Métodos de campo", 72, 6, 24, 73),
        item(4, "Revisão de estatística", 49, 33, 50, 50),
        item(7, "Oficina de cartografia", 65, 27, 66, 66),
    ];
    s.items[2].lock = Lock::Interrupted;
    let waiting = |control: &Control| {
        control.progress(0.64);
        while !control.cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(Outcome::Cancelled)
    };
    let job = Job::start(s.wake.clone(), waiting).expect("thread");
    while job.percent() != 64 {
        std::thread::yield_now();
    }
    s.transcribing = Some(("demo-0".into(), job));
    s.has_model = true;
    let device = |name: &str, description: &str, default| Device {
        name: name.into(),
        description: description.into(),
        default,
    };
    s.devices = Devices {
        microphones: vec![
            device("usb", "Microfone USB", true),
            device("placa", "Áudio interno, estéreo analógico", false),
        ],
        outputs: vec![
            device("fones", "Fones de ouvido", true),
            device("hdmi", "Monitor, HDMI digital", false),
        ],
    };
}

pub fn unpacked(s: &mut State) {
    home(s);
    for i in [1, 4, 5] {
        s.items[i].unpacked = s.items[i].duration_ms as u64 * 64;
    }
}

pub fn empty(s: &mut State) {
    s.items.clear();
    s.needs_model = true;
    s.has_model = false;
}

pub fn microphones(s: &mut State) {
    home(s);
    s.menu = Some(Menu::Microphone);
}

pub fn outputs(s: &mut State) {
    home(s);
    s.menu = Some(Menu::Output);
}

pub fn recording(s: &mut State) {
    let meta = item(0, "Nova gravação", 0, 0, 0, 0).meta;
    let wave = |track: usize, i: usize| {
        let x = i as f32 + track as f32 * 57.0;
        let phrase = ((x * 0.045).sin() * (x * 0.021 + 1.0).cos()).abs();
        let syllable = 0.35 + 0.65 * ((x * 0.9).sin() * (x * 0.37).cos()).abs();
        0.002 + 0.5 * (phrase * syllable).powi(2)
    };
    s.screen = Screen::Recording(Box::new(Recording::still(
        meta,
        Duration::from_secs(1022),
        wave,
    )));
}

fn said(track: Track, minute: i64, second: i64, text: &str) -> Vec<crate::transcript::Passage> {
    let start = (minute * 60 + second) * 1000;
    let word = |(i, w): (usize, &str)| Word {
        t0: start + i as i64 * 300,
        t1: start + i as i64 * 300 + 280,
        text: w.into(),
    };
    passages_of(
        track,
        text.split(' ').enumerate().map(word).collect(),
        &Edits::new(),
    )
}

pub fn reading(s: &mut State) {
    home(s);
    let passages = merge(vec![
        said(
            Track::Sys,
            4,
            12,
            "Aqui dá para ver bem o limite da mata ciliar no mapa.",
        ),
        said(
            Track::Sys,
            16,
            42,
            "Vamos comparar dois pontos do mesmo rio. No primeiro, as árvores ainda cobrem boa parte das margens.",
        ),
        said(
            Track::Mic,
            16,
            51,
            "E no segundo ponto, perto da ponte, a água fica mais quente mesmo de manhã?",
        ),
        said(
            Track::Sys,
            16,
            58,
            "Sim. Sem a mata ciliar, mais luz chega à superfície e a água esquenta. Isso muda a quantidade de oxigênio disponível.",
        ),
        said(
            Track::Sys,
            17,
            9,
            "A água mais quente retém menos oxigênio. Para alguns peixes, essa diferença de poucos graus já importa.",
        ),
        said(
            Track::Mic,
            17,
            18,
            "Então a gente precisa medir a temperatura nos dois pontos no mesmo horário?",
        ),
        said(
            Track::Sys,
            27,
            36,
            "Dá para recuperar a mata ciliar em etapas, começando pelo trecho mais estreito.",
        ),
        said(
            Track::Mic,
            44,
            3,
            "Anotei a largura da mata ciliar nos três trechos.",
        ),
    ]);
    let transcript = Transcript {
        passages,
        edits: Edits::new(),
        truncated: vec![],
    };
    let mut reader = Reader::with(&s.items[1], transcript, None);
    reader.at((17 * 60 + 2) * 1000, true);
    reader.look_for("mata ciliar", 1);
    s.screen = Screen::Reader(Box::new(reader));
}

pub fn correcting(s: &mut State) {
    reading(s);
    if let Some(reader) = s.reader() {
        reader.correct(3);
    }
}
