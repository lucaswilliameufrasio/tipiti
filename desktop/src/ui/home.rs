//! Recordings on the left, a new one on the right.
use super::*;
use crate::search;
use crate::transcript::short_clock;
use rune::{ScrollSpec, Side, el, text_input};

const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

fn local(epoch_ms: i64) -> Option<jiff::ZonedDateTime> {
    Some(
        jiff::Timestamp::from_millisecond(epoch_ms)
            .ok()?
            .to_zoned_datetime(jiff::tz::TimeZone::system()),
    )
}

/// "18 dez", with the year when it is not this one.
fn short_date(epoch_ms: i64) -> String {
    let Some(at) = local(epoch_ms) else {
        return String::new();
    };
    let month = &MONTHS[at.month() as usize - 1][..3];
    if at.year() == jiff::ZonedDateTime::now().year() {
        format!("{} {month}", at.day())
    } else {
        format!("{month} {}", at.year())
    }
}

pub fn long_date(epoch_ms: i64) -> String {
    local(epoch_ms).map_or(String::new(), |at| {
        format!(
            "{} de {} de {}",
            at.day(),
            MONTHS[at.month() as usize - 1],
            at.year()
        )
    })
}

pub fn open_filter(s: &mut State, tx: &mut Tx) {
    s.filter.get_or_insert_with(|| TextEdit::new(""));
    tx.focus("filter", false);
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.titlebar_height(74.0);
    let header = row()
        .w_full()
        .h(74.0)
        .pl(bar_margin(cx, 48.0))
        .pr(24.0)
        .gap(26.0)
        .items_center()
        .window_drag()
        .border_sides([0.0, 0.0, 2.0, 0.0], ink())
        .child(brand(accent(), ink()))
        .child(spacer())
        .child(local_only(muted()))
        .children(window_controls(ink(), line()));
    let main = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(54.0)
        .pt(42.0)
        .pb(48.0)
        .gap(if cx.window_width() < 1160.0 {
            36.0
        } else {
            64.0
        })
        .child(index(s))
        .child(poster(s, cx.window_width() < 1160.0));
    let mut page = col().w_full().grow(1.0).min_h(0.0).child(header);
    if s.needs_model || s.installing.is_some() {
        page = page.child(model_strip(s));
    }
    page.child(main)
}

fn index(s: &State) -> El {
    let mut title = row()
        .w_full()
        .h(62.0)
        .mb(18.0)
        .items_center()
        .child(text("Gravações").font(heading(50.0)).color(ink()));
    title = title.child(spacer());
    title = match &s.filter {
        Some(filter) => title.child(
            row()
                .w(240.0)
                .h(40.0)
                .gap(10.0)
                .items_center()
                .border_sides([0.0, 0.0, 2.0, 0.0], ink())
                .child(icon(SEARCH, 18.0).color(ink()))
                .child(
                    text_input(filter, body(16.0, 400.0))
                        .key("filter")
                        .label("Buscar gravação pelo título")
                        .placeholder("Buscar pelo título", muted())
                        .color(ink())
                        .grow(1.0)
                        .on_edit_opt(|s: &mut State| s.filter.as_mut()),
                )
                .child(
                    icon_button("filter-close", "Fechar busca", CLOSE, 16.0, ink())
                        .on_press(|s: &mut State| s.filter = None),
                ),
        ),
        None => title.child(
            icon_button("filter-open", "Buscar gravação", SEARCH, 22.0, ink())
                .on_press(open_filter),
        ),
    };
    let query = s.filter.as_ref().map_or("", |f| f.text.trim());
    let shown = s
        .items
        .iter()
        .filter(|i| query.chars().count() < 2 || !search::find(&i.meta.title, query).is_empty());
    let mut rows: Vec<El> = shown.map(|item| entry(s, item)).collect();
    if rows.is_empty() {
        let empty = if s.items.is_empty() {
            "Nenhuma gravação ainda. Escolha o microfone ao lado e, antes de começar, peça o consentimento de quem vai ser gravado."
        } else {
            "Nenhuma gravação com esse título."
        };
        rows.push(rule(line()));
        rows.push(
            text(empty)
                .font(body(17.0, 400.0).lh(26.0))
                .color(muted())
                .wrap()
                .w_full()
                .pt(24.0),
        );
    }
    let list = col()
        .key("recordings")
        .role("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .children(rows);
    let mut index = col().grow(1.0).min_w(0.0).child(title).child(list);
    if s.packing.is_some() || s.unpacked().0 > 0 {
        index = index.child(pack_strip(s));
    }
    index
}

/// Offers to pack the recordings made before packing was automatic.
fn pack_strip(s: &State) -> El {
    let strip = row()
        .key("pack")
        .w_full()
        .pt(16.0)
        .gap(18.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], line());
    let message = |t: String| {
        text(t)
            .font(body(14.0, 400.0).lh(20.0))
            .color(muted())
            .wrap()
            .grow(1.0)
            .min_w(0.0)
    };
    if let Some(job) = &s.packing {
        return strip
            .child(message(format!("Compactando o áudio · {}%", job.percent())))
            .child(progress(job.percent(), 180.0));
    }
    let (count, bytes) = s.unpacked();
    let which = match count {
        1 => "1 gravação já transcrita ocupa".to_owned(),
        n => format!("{n} gravações já transcritas ocupam"),
    };
    strip
        .child(message(format!(
            "{which} {}. Compactar não muda o som.",
            size(bytes)
        )))
        .child(outlined("pack-start", "Compactar").on_press(State::pack))
}

fn entry(s: &State, item: &Item) -> El {
    let id = item.meta.id.clone();
    let running = s
        .transcribing
        .as_ref()
        .filter(|(r, _)| *r == id)
        .map(|(_, job)| job);
    let waiting = s.queue.contains(&id);
    let (state, action) = match running {
        Some(job) if job.is_cancelling() => ("Parando…".to_owned(), None),
        Some(job) => (
            format!("Transcrevendo · {}%", job.percent()),
            Some("Cancelar"),
        ),
        None if waiting => ("Na fila".to_owned(), Some("Cancelar")),
        None if item.lock == Lock::Recording => ("Gravando agora".to_owned(), None),
        None if item.duration_ms == 0 => ("Sem áudio".to_owned(), None),
        None if item.is_transcribed() => ("Transcrita".to_owned(), Some("Abrir")),
        None if item.done > 0 => (
            format!(
                "Transcrição parada em {}%",
                item.done * 100 / item.planned.max(1)
            ),
            Some("Continuar"),
        ),
        None if item.lock == Lock::Interrupted => {
            ("Interrompida, áudio salvo".to_owned(), Some("Transcrever"))
        }
        None => ("Não transcrita".to_owned(), Some("Transcrever")),
    };
    let busy = running.is_some() || waiting || item.lock == Lock::Recording;
    if s.trashing.as_ref() == Some(&id) && !busy {
        return confirm_trash(item);
    }
    let detail = row()
        .w_full()
        .gap(12.0)
        .child(
            text(short_clock(item.duration_ms))
                .font(digits(14.0, 400.0))
                .color(muted()),
        )
        .child(text("·").font(body(14.0, 400.0)).color(muted()))
        .child(
            text(state)
                .font(body(14.0, 400.0))
                .color(muted())
                .truncate(),
        );
    let mut about = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .child(
            text(item.meta.title.as_str())
                .font(body(19.0, 700.0))
                .color(ink())
                .truncate(),
        )
        .child(detail);
    if let Some(job) = running {
        about = about.child(progress(job.percent(), 180.0));
    }
    let mut entry = row()
        .key(id.clone())
        .role("listitem")
        .w_full()
        .h(80.0)
        .gap(20.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], line())
        .child(
            text(short_date(item.meta.created_at))
                .font(body(16.0, 400.0))
                .color(muted())
                .w(72.0),
        )
        .child(about);
    if !busy {
        let id = id.clone();
        let label = format!("Mandar para a lixeira: {}", item.meta.title);
        entry = entry.hover_group().child(
            icon_button("trash", &label, TRASH, 18.0, muted())
                .group_opacity(0.0, 1.0)
                .on_press(move |s: &mut State| s.trashing = Some(id.clone())),
        );
    }
    if let Some(action) = action {
        let label = format!("{action}: {}", item.meta.title);
        entry = entry.child(
            pressable(
                row().h(40.0).px(8.0).gap(10.0).items_center(),
                "action",
                &label,
            )
            .hover(accent().alpha(0.08))
            .child(text(action).font(body(14.0, 700.0)).color(accent()))
            .child(icon(ARROW, 18.0).color(accent()))
            .on_press(move |s: &mut State| match action {
                "Abrir" => s.open(&id),
                "Cancelar" => s.cancel_transcription(&id),
                _ => s.transcribe(&id),
            }),
        );
    }
    entry
}

/// Takes the place of the row, so the question is about what was there.
fn confirm_trash(item: &Item) -> El {
    let id = item.meta.id.clone();
    row()
        .key(format!("trash-{id}"))
        .role("listitem")
        .w_full()
        .h(80.0)
        .gap(12.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], line())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(
                    text(item.meta.title.as_str())
                        .font(body(19.0, 700.0))
                        .color(ink())
                        .truncate(),
                )
                .child(
                    text("Mandar o áudio e o texto para a lixeira?")
                        .font(body(14.0, 400.0))
                        .color(muted())
                        .truncate(),
                ),
        )
        .child(
            button("trash-yes", "Mandar", ink(), white())
                .on_press(move |s: &mut State| s.trash(&id)),
        )
        .child(outlined("trash-no", "Cancelar").on_press(|s: &mut State| s.trashing = None))
}

fn poster(s: &State, narrow: bool) -> El {
    let field = || {
        row()
            .w_full()
            .h(40.0)
            .gap(8.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], ink())
    };
    let captioned = |caption: &str, field: El| {
        col()
            .w_full()
            .child(text(caption).font(body(13.0, 500.0)).color(ink()))
            .child(field)
    };
    let name = s.microphone_name();
    let microphone = field().child(
        device("microphone", &format!("Microfone: {name}"), &name, MIC).on_press(
            |s: &mut State| {
                s.find_devices();
                s.menu = Some(Menu::Microphone);
            },
        ),
    );
    let mark = el().size(20.0, 20.0).center().border(1.5, ink());
    let mark = if s.computer {
        mark.fill(ink()).child(icon(CHECK, 14.0).color(fire()))
    } else {
        mark
    };
    let name = s.output_name();
    let output = if s.computer {
        device("output", &format!("Saída de som: {name}"), &name, COMPUTER).on_press(
            |s: &mut State| {
                s.find_devices();
                s.menu = Some(Menu::Output);
            },
        )
    } else {
        row()
            .grow(1.0)
            .h_full()
            .gap(12.0)
            .items_center()
            .child(icon(COMPUTER, 20.0).color(ink()))
            .child(text("Não gravar").font(body(16.0, 400.0)).color(ink()))
    };
    let computer = field().child(output).child(
        pressable(
            row().size(40.0, 40.0).center(),
            "computer",
            "Gravar o som do computador",
        )
        .role("checkbox")
        .checked(s.computer)
        .hover(ink().alpha(0.08))
        .child(mark)
        .on_press(|s: &mut State| s.computer = !s.computer),
    );
    let start = pressable(
        row().w_full().h(50.0).px(16.0).items_center().fill(ink()),
        "start",
        "Começar a gravar",
    )
    .hover(white().alpha(0.12))
    .focus_ring(2.0, 2.0, ink())
    .child(
        text("Começar a gravar")
            .font(body(16.0, 700.0))
            .color(white())
            .grow(1.0),
    )
    .child(icon(ARROW, 20.0).color(white()))
    .on_press(State::start_recording);
    let mut poster = col()
        .w(if narrow { 330.0 } else { 400.0 })
        .h_full()
        .max_h(632.0)
        .px(if narrow { 24.0 } else { 34.0 })
        .py(34.0)
        .fill(fire())
        .gap(22.0)
        .justify_between()
        .child(text("Nova gravação").font(heading(32.0)).color(ink()))
        .child(weave())
        .child(
            col()
                .w_full()
                .gap(16.0)
                .child(captioned("Microfone", microphone))
                .child(captioned("Som do computador", computer)),
        )
        .child(start);
    match s.menu {
        Some(Menu::Microphone) => {
            let choose = |s: &mut State, name| s.microphone = name;
            let (list, chosen) = (&s.devices.microphones, s.microphone.as_deref());
            poster = poster.child(device_menu("microphone", list, chosen, choose));
        }
        Some(Menu::Output) => {
            let choose = |s: &mut State, name| s.output = name;
            let (list, chosen) = (&s.devices.outputs, s.output.as_deref());
            poster = poster.child(device_menu("output", list, chosen, choose));
        }
        _ => {}
    }
    poster
}

/// The button that shows the device in use and opens the list.
fn device(key: &str, label: &str, name: &str, glyph: &'static rune::Icon) -> El {
    pressable(
        row().grow(1.0).min_w(0.0).h_full().gap(12.0).items_center(),
        key,
        label,
    )
    .hover(ink().alpha(0.08))
    .child(icon(glyph, 20.0).color(ink()))
    .child(
        text(name)
            .font(body(16.0, 700.0))
            .color(ink())
            .truncate()
            .grow(1.0),
    )
    .child(icon(DOWN, 18.0).color(ink()))
}

fn device_menu(
    anchor: &str,
    devices: &[Device],
    chosen: Option<&str>,
    choose: fn(&mut State, Option<String>),
) -> El {
    let pick = |name: Option<String>| {
        move |s: &mut State| {
            choose(s, name.clone());
            s.menu = None;
        }
    };
    let default = devices
        .iter()
        .find(|d| d.default)
        .map_or("Padrão do sistema".into(), |d| {
            format!("Padrão do sistema ({})", d.description)
        });
    let mut items =
        vec![menu_item("device-default", &default, chosen.is_none()).on_press(pick(None))];
    for (i, d) in devices.iter().enumerate() {
        items.push(
            menu_item(
                &format!("device-{i}"),
                &d.description,
                chosen == Some(&d.name),
            )
            .on_press(pick(Some(d.name.clone()))),
        );
    }
    menu(anchor, 332.0, items).anchored(anchor, Side::Bottom, rune::Align::Start, 4.0)
}

fn model_strip(s: &State) -> El {
    let strip = row()
        .key("model")
        .w_full()
        .px(54.0)
        .py(14.0)
        .gap(18.0)
        .items_center()
        .fill(rgb(0xf0eff1));
    let message = |t: String| {
        text(t)
            .font(body(15.0, 500.0).lh(22.0))
            .color(ink())
            .wrap()
            .grow(1.0)
    };
    match &s.installing {
        Some(job) => strip
            .child(message(match job.percent() {
                100 => "Conferindo o modelo de fala…".into(),
                percent => format!("Trazendo o modelo de fala · {percent}%"),
            }))
            .child(progress(job.percent(), 246.0))
            .child(outlined("model-cancel", "Cancelar").on_press(|s: &mut State| {
                if let Some(job) = &s.installing {
                    job.cancel();
                }
            })),
        None => strip
            .child(message(
                "Para transcrever, falta o modelo de fala: 528 MB, uma vez só. Depois disso, nada precisa de internet.".into(),
            ))
            .child(outlined("model-file", "Usar um arquivo").on_press(|_: &mut State, tx: &mut Tx| {
                let options = FileDialogOptions::new().filter("Modelo", &["gguf"]);
                tx.open_file(options, |s: &mut State, answer, _| match answer {
                    Ok(Some(path)) => s.install_model(Some(path)),
                    Ok(None) => {}
                    Err(e) => s.notice = Some(format!("Não deu para escolher o arquivo: {e}")),
                });
            }))
            .child(button("model-download", "Baixar", ink(), white()).on_press(|s: &mut State| s.install_model(None))),
    }
}
