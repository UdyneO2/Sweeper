//! Mode Mata: wajah robot layar penuh. Seluruh tampilan murni CSS, jadi tetap jalan
//! tanpa internet. Mata bereaksi ke status agen, proses berpikir, dan suara.

use crate::state::{AppState, Page};
use crate::voice;
use dioxus::prelude::*;
use sweeper_core::presence::Status;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mood {
    Idle,
    Think,
    Talk,
    Sleep,
    Coffee,
    Lunch,
}

impl Mood {
    fn class(self) -> &'static str {
        match self {
            Mood::Idle => "idle",
            Mood::Think => "think",
            Mood::Talk => "talk",
            Mood::Sleep => "sleep",
            Mood::Coffee => "coffee",
            Mood::Lunch => "lunch",
        }
    }
}

#[component]
pub fn EyesView() -> Element {
    let mut st = use_context::<AppState>();
    let mut typing = use_signal(|| false);
    let mut input = use_signal(String::new);
    let mut listening = use_signal(|| false);

    use_hook(voice::enter_immersive);

    let speaking = st.speaking.read().clone();
    let busy = *st.busy.read();
    let working = st.working.read().clone();
    let leader_status = st
        .agents
        .read()
        .iter()
        .find(|a| a.is_leader)
        .map(|a| st.status_of(a))
        .unwrap_or(Status::Working);

    let mood = if speaking.is_some() {
        Mood::Talk
    } else if busy {
        Mood::Think
    } else {
        match leader_status {
            Status::Sleeping => Mood::Sleep,
            Status::Coffee => Mood::Coffee,
            Status::Lunch => Mood::Lunch,
            Status::Working => Mood::Idle,
        }
    };

    let label = match (&speaking, &working, mood) {
        (Some(n), _, _) => format!("{n} berbicara"),
        (None, Some(n), Mood::Think) => format!("{n} sedang berpikir"),
        (None, None, Mood::Think) => "Sedang berpikir".to_string(),
        (_, _, Mood::Sleep) => "Zzz… ketuk untuk membangunkan".to_string(),
        (_, _, Mood::Coffee) => "Sedang ngopi".to_string(),
        (_, _, Mood::Lunch) => "Sedang makan siang".to_string(),
        _ => "Ketuk untuk bicara".to_string(),
    };
    let subtitle = st.subtitle.read().clone();
    let note = st.voice_note.read().clone();
    let auto = st.tts.read().auto_speak;

    let mut submit = move || {
        let text = input.read().trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(e) = st.precheck() {
            st.voice_note.set(Some(e));
            return;
        }
        input.set(String::new());
        typing.set(false);
        st.subtitle.set(None);
        st.voice_note.set(None);
        spawn(async move {
            st.send(text).await;
            if let Some(e) = st.error.peek().clone() {
                st.voice_note.set(Some(e));
            }
        });
    };

    // Input suara: dengarkan sekali, lalu kirim transkripnya seperti diketik.
    let mut submit_for_voice = submit;
    let mut start_listen = move || {
        if *listening.peek() {
            return;
        }
        listening.set(true);
        st.voice_note.set(None);
        spawn(async move {
            let heard = voice::listen("id-ID").await;
            listening.set(false);
            match heard {
                Ok(text) => {
                    input.set(text);
                    typing.set(true);
                    submit_for_voice();
                }
                Err(e) => st.voice_note.set(Some(format!("Suara gagal: {e}"))),
            }
        });
    };

    // Saat Mode Mata dibuka, langsung dengarkan satu perintah tanpa perlu menekan 🎤.
    let mut auto_listen = start_listen;
    use_effect(move || auto_listen());

    rsx! {
        div { class: "eyes mood-{mood.class()}",
            div {
                class: "eyes-stage",
                onclick: move |_| {
                    if !*typing.peek() {
                        typing.set(true);
                    }
                },
                div { class: "eye left", div { class: "pupil" } div { class: "lid" } }
                div { class: "eye right", div { class: "pupil" } div { class: "lid" } }
                if mood == Mood::Sleep {
                    div { class: "zzz", "z z Z" }
                }
                if mood == Mood::Coffee {
                    div { class: "prop", "☕" }
                }
                if mood == Mood::Lunch {
                    div { class: "prop", "🍽️" }
                }
            }
            div { class: "eyes-label", "{label}" }
            if let Some(t) = subtitle {
                div { class: "eyes-sub", "{t}" }
            }
            if let Some(n) = note {
                div { class: "eyes-note", "{n}" }
            }
            div { class: "eyes-bar",
                button {
                    class: "eyes-btn",
                    aria_label: "Keluar dari Mode Mata",
                    onclick: move |_| {
                        voice::stop();
                        voice::exit_immersive();
                        st.goto(Page::Chat);
                    },
                    "✕"
                }
                button {
                    class: if *listening.read() { "eyes-btn on" } else { "eyes-btn" },
                    aria_label: "Bicara lewat mikrofon",
                    onclick: move |_| start_listen(),
                    if *listening.read() { "…" } else { "🎤" }
                }
                button {
                    class: if auto { "eyes-btn on" } else { "eyes-btn" },
                    aria_label: "Suara otomatis",
                    onclick: move |_| {
                        st.tts.with_mut(|t| t.auto_speak = !t.auto_speak);
                        st.save_tts();
                        if !st.tts.peek().auto_speak {
                            voice::stop();
                        }
                    },
                    if auto { "🔊" } else { "🔇" }
                }
            }
            if *typing.read() {
                div { class: "eyes-input",
                    textarea {
                        rows: "1",
                        autofocus: true,
                        placeholder: "Ketik atau tekan 🎤 untuk bicara dengan Sweeper…",
                        value: "{input}",
                        oninput: move |e| input.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter && !e.modifiers().shift() {
                                e.prevent_default();
                                submit();
                            }
                            if e.key() == Key::Escape {
                                typing.set(false);
                            }
                        },
                    }
                    button { class: "send", aria_label: "Kirim", onclick: move |_| submit(), "↑" }
                    button { class: "eyes-btn", aria_label: "Tutup", onclick: move |_| typing.set(false), "▾" }
                }
            }
        }
    }
}
