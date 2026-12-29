//! Drives the window without a screen: clicks and typing on the real views.
use super::*;
use crate::store::segment_name;
use rune::{Env, Runtime};
use std::fs;

fn window(state: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        view,
        (1280.0, 800.0),
        Env {
            system_dark: false,
            scale: 1.0,
        },
    );
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
}

fn click(rt: &mut Runtime<State>, role: &str, name: &str) {
    rt.click_by_role(role, name);
    settle(rt);
}

fn shows(rt: &Runtime<State>, words: &str) -> bool {
    rt.accessibility_json().to_string().contains(words)
}

fn demo(scene: fn(&mut State)) -> (tempfile::TempDir, Runtime<State>) {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = State::new(Store::new(tmp.path().into()));
    scene(&mut state);
    (tmp, window(state))
}

#[test]
fn each_recording_offers_what_makes_sense() {
    let (_tmp, mut rt) = demo(demo::home);
    for words in [
        "Transcrevendo · 64%",
        "Interrompida, áudio salvo",
        "Transcrição parada em 32%",
    ] {
        assert!(shows(&rt, words), "{words}");
    }
    click(&mut rt, "button", "Transcrever: Grupo de pesquisa");
    assert!(shows(&rt, "Na fila"), "one transcription at a time");
    click(&mut rt, "button", "Cancelar: Grupo de pesquisa");
    assert!(!shows(&rt, "Na fila"));
    click(&mut rt, "button", "Cancelar: Planejamento do semestre");
    assert!(shows(&rt, "Parando…"));
}

#[test]
fn chooses_the_microphone_and_the_computer_sound() {
    let (_tmp, mut rt) = demo(demo::home);
    assert_eq!(rt.state.output, None, "follows the system until chosen");
    click(&mut rt, "button", "Saída de som: Fones de ouvido");
    click(&mut rt, "menuitem", "Monitor, HDMI digital");
    assert_eq!(rt.state.output.as_deref(), Some("hdmi"));
    assert!(shows(&rt, "Saída de som: Monitor, HDMI digital"));
    click(&mut rt, "button", "Saída de som: Monitor, HDMI digital");
    click(&mut rt, "menuitem", "Padrão do sistema (Fones de ouvido)");
    assert_eq!(rt.state.output, None);
    click(&mut rt, "checkbox", "Gravar o som do computador");
    assert!(!rt.state.computer && !shows(&rt, "Saída de som"));
    click(&mut rt, "button", "Microfone: Microfone USB");
    click(&mut rt, "menuitem", "Áudio interno, estéreo analógico");
    assert_eq!(rt.state.microphone.as_deref(), Some("placa"));
    assert!(rt.state.menu.is_none());
    assert!(shows(&rt, "Microfone: Áudio interno"));
}

#[test]
fn asks_for_the_model_only_when_someone_transcribes() {
    let (_tmp, mut rt) = demo(|s| {
        demo::home(s);
        s.transcribing = None;
        s.has_model = false;
    });
    assert!(!shows(&rt, "528 MB"));
    click(&mut rt, "button", "Transcrever: Grupo de pesquisa");
    assert!(shows(&rt, "528 MB") && shows(&rt, "Na fila"));
    click(&mut rt, "button", "Cancelar: Grupo de pesquisa");
    assert!(!shows(&rt, "528 MB"));
}

#[test]
fn filters_the_list_by_title() {
    let (_tmp, mut rt) = demo(demo::home);
    click(&mut rt, "button", "Buscar gravação");
    rt.state.filter.as_mut().unwrap().text = "metodos".into();
    rt.invalidate();
    settle(&mut rt);
    assert!(shows(&rt, "Métodos de campo") && !shows(&rt, "Oficina"));
}

#[test]
fn pauses_and_renames_while_recording() {
    let (_tmp, mut rt) = demo(demo::recording);
    click(&mut rt, "button", "Pausar");
    assert!(shows(&rt, "EM PAUSA"));
    click(&mut rt, "button", "Continuar");
    assert!(shows(&rt, "GRAVANDO"));
    click(&mut rt, "button", "Mudar o título");
    assert!(shows(&rt, "Título da gravação"));
    click(&mut rt, "button", "Pronto");
    assert!(!shows(&rt, "Título da gravação"));
}

/// A real recording folder with two passages.
fn recorded() -> (tempfile::TempDir, Runtime<State>) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("tipiti"));
    let (_, dir) = store.create(Some("Aula".into())).unwrap();
    fs::write(dir.join(segment_name(Track::Mic, 0)), vec![0; 32_000 * 20]).unwrap();
    let out = dir.join("transcript");
    fs::create_dir(&out).unwrap();
    fs::write(
        out.join("plan.txt"),
        "tipiti-plan 1\nsamples 320000\n0 320000\n",
    )
    .unwrap();
    let block = r#"{"version":1,"index":0,"startMs":0,"status":"ok","segments":[
        {"t0":1000,"t1":2000,"text":"mata siliar","words":[[1000,1500,"mata"],[1500,2000,"siliar"]]},
        {"t0":9000,"t1":9900,"text":"outra mata","words":[[9000,9500,"outra"],[9500,9900,"mata"]]}]}"#;
    fs::write(out.join("block-0000.json"), block).unwrap();
    (tmp, window(State::new(store)))
}

fn type_text(rt: &mut Runtime<State>, field: fn(&mut State) -> &mut TextEdit, text: &str) {
    *field(&mut rt.state) = TextEdit::new(text);
    rt.invalidate();
    settle(rt);
}

#[test]
fn opens_corrects_and_goes_back() {
    let (tmp, mut rt) = recorded();
    click(&mut rt, "button", "Abrir: Aula");
    assert!(shows(&rt, "mata siliar"));
    let dir = rt.state.items[0].dir.clone();
    rt.state.reader().unwrap().correct(0);
    type_text(
        &mut rt,
        |s| &mut s.reader().unwrap().correcting_mut().unwrap().1,
        "mata ciliar",
    );
    click(&mut rt, "button", "Salvar");
    assert!(shows(&rt, "mata ciliar") && !shows(&rt, "mata siliar"));
    assert_eq!(
        fs::read_to_string(dir.join("edits.json")).unwrap(),
        r#"{"1000":"mata ciliar"}"#
    );
    click(&mut rt, "button", "Voltar para as gravações");
    assert!(shows(&rt, "Começar a gravar"));
    drop(tmp);
}

#[test]
fn a_correction_that_cannot_be_saved_stays_open() {
    let (_tmp, mut rt) = recorded();
    click(&mut rt, "button", "Abrir: Aula");
    fs::remove_dir_all(&rt.state.items[0].dir).unwrap();
    rt.state.reader().unwrap().correct(0);
    type_text(
        &mut rt,
        |s| &mut s.reader().unwrap().correcting_mut().unwrap().1,
        "mata ciliar",
    );
    click(&mut rt, "button", "Salvar");
    assert!(rt.state.notice.is_some());
    assert!(
        rt.state.reader().unwrap().correcting_mut().is_some(),
        "what was typed is not lost"
    );
}

#[test]
fn searches_the_text_and_walks_through_the_results() {
    let (_tmp, mut rt) = demo(demo::reading);
    assert!(shows(&rt, "2 de 4 ocorrências"));
    click(
        &mut rt,
        "button",
        "44:03: …a largura da mata ciliar nos três…",
    );
    assert!(shows(&rt, "4 de 4 ocorrências"));
    click(&mut rt, "button", "Limpar busca");
    assert!(!shows(&rt, "ocorrências"));
}

#[test]
fn a_recording_goes_to_the_trash_only_after_a_yes() {
    let (_tmp, mut rt) = recorded();
    click(&mut rt, "button", "Mandar para a lixeira: Aula");
    let dir = rt.state.items[0].dir.clone();
    click(&mut rt, "button", "Cancelar");
    assert!(dir.exists() && shows(&rt, "Abrir: Aula"));
    click(&mut rt, "button", "Mandar para a lixeira: Aula");
    click(&mut rt, "button", "Mandar");
    assert!(!dir.exists() && shows(&rt, "Nenhuma gravação ainda"));
}

#[test]
fn packs_older_recordings_when_asked_and_still_plays_them() {
    let (_tmp, mut rt) = recorded();
    let dir = rt.state.items[0].dir.clone();
    assert!(shows(&rt, "1 gravação já transcrita ocupa menos de 1 MB"));
    click(&mut rt, "button", "Compactar");
    while rt.state.packing.is_some() {
        rt.update(|s, tx| {
            s.poll(tx);
        });
        std::thread::yield_now();
    }
    rt.invalidate();
    settle(&mut rt);
    assert!(!dir.join("mic-0000.pcm").exists() && dir.join("mic-0000.flac").exists());
    assert!(shows(&rt, "Áudio compactado") && !shows(&rt, "já transcrita ocupa"));
    assert_eq!(rt.state.items[0].duration_ms, 20_000);
    click(&mut rt, "button", "Abrir: Aula");
    assert!(shows(&rt, "mata siliar"));
}
