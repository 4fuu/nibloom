//! The `TerminalPane` component: NSH's `Terminal` fed by either route.

use std::rc::Rc;

use nsh_base::{
    Terminal, TerminalApi, TerminalEmulatorFactory, TerminalEvent, terminal, theme,
};
use nsh_core::prelude::*;

use crate::pty_backend::{PtyEvent, PtySession};
use crate::winc_backend::{WincConfig, WincEmulator, WincSession, helper_path};

/// The props of [`TerminalPane`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct TerminalPaneProps {
    /// `"pty"` for a raw pseudo-terminal into NSH's emulator, `"winc"` for
    /// Winc's helper behind the NSH emulator adapter.
    pub mode: Prop<SharedString>,
}

/// The events of a [`TerminalPane`].
#[derive(Debug, Clone, PartialEq, Event)]
pub enum TerminalPaneEvent {
    /// The program set the terminal title.
    #[args(title)]
    Title(SharedString),
    /// The shell exited.
    #[args(code)]
    Exit(i32),
    /// The terminal backend reported an error.
    #[args(message)]
    Error(SharedString),
}

#[derive(Clone)]
enum Backend {
    Pty(Rc<PtySession>),
    Winc(Rc<WincSession>),
    Failed,
}

impl Backend {
    fn resize(&self, cols: u16, rows: u16) {
        match self {
            Backend::Pty(session) => session.resize(cols, rows),
            Backend::Winc(session) => session.resize(cols, rows),
            Backend::Failed => {}
        }
    }
}

/// A terminal fed by one of the two routes. `mode` is read once: switch the
/// element's key in TSX to change routes.
#[component]
pub fn TerminalPane(props: TerminalPaneProps, cx: Scope<TerminalPaneEvent>) -> impl IntoElement {
    let mode = props.mode.get_untracked();
    let term_ref = component_ref::<Terminal>();
    let title = signal(String::new());
    let exit = signal(Option::<i32>::None);
    let error = signal(Option::<String>::None);

    let backend = if mode == "winc" {
        match helper_path() {
            Some(path) => match WincSession::start(&path, WincConfig::shell(2000)) {
                Ok((session, mut wake_rx)) => {
                    let factory_session = session.clone();
                    provide_context(TerminalEmulatorFactory::new(move |_size, _scrollback| {
                        Box::new(WincEmulator::new(factory_session.clone()))
                    }));
                    let pump_session = session.clone();
                    let pump_term = term_ref;
                    spawn(async move {
                        while wake_rx.recv().await.is_some() {
                            let outcome = pump_session.pump();
                            if outcome.dirty
                                && let Some(api) = pump_term.api::<TerminalApi>()
                            {
                                api.write_bytes(b"");
                            }
                            if let Some(code) = outcome.exit {
                                exit.set(Some(code));
                                cx.emit(TerminalPaneEvent::Exit(code));
                            }
                            if let Some(message) = outcome.error {
                                error.set(Some(message.clone()));
                                cx.emit(TerminalPaneEvent::Error(message.into()));
                            }
                            if outcome.closed {
                                break;
                            }
                        }
                    });
                    let cleanup_session = session.clone();
                    cleanup(move || cleanup_session.shutdown());
                    Backend::Winc(session)
                }
                Err(message) => report_error(&error, &cx, format!("winc-pty failed: {message}")),
            },
            None => report_error(
                &error,
                &cx,
                "winc-pty helper not found (set WINC_PTY or build it with scripts/build-winc-pty.sh)"
                    .to_owned(),
            ),
        }
    } else {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<PtyEvent>();
        match PtySession::spawn(tx, None) {
            Ok(session) => {
                let session = Rc::new(session);
                let pump_term = term_ref;
                spawn(async move {
                    while let Some(event) = rx.recv().await {
                        match event {
                            PtyEvent::Output(bytes) => {
                                if let Some(api) = pump_term.api::<TerminalApi>() {
                                    api.write_bytes(&bytes);
                                }
                            }
                            PtyEvent::Exited(code) => {
                                exit.set(Some(code));
                                cx.emit(TerminalPaneEvent::Exit(code));
                            }
                            PtyEvent::Error(message) => {
                                error.set(Some(message.clone()));
                                cx.emit(TerminalPaneEvent::Error(message.into()));
                            }
                        }
                    }
                });
                let cleanup_session = session.clone();
                cleanup(move || cleanup_session.close());
                Backend::Pty(session)
            }
            Err(message) => report_error(&error, &cx, message),
        }
    };

    let data_backend = backend.clone();
    let resize_backend = backend.clone();
    let term = terminal()
        .font_family("monospace")
        .font_size(px(13.0))
        .line_height(px(18.0))
        .scrollback(2000)
        .accessibility_label("Shell")
        .component_ref(&term_ref)
        .on_data(move |data: &SharedString| match &data_backend {
            Backend::Pty(session) => session.write(data.as_bytes()),
            Backend::Winc(session) => {
                let bytes = session.encode_input(data);
                session.write(&bytes);
            }
            Backend::Failed => {}
        })
        .on_resize(move |event: &TerminalEvent| {
            if let TerminalEvent::Resize(cols, rows) = event {
                resize_backend.resize(*cols as u16, *rows as u16);
            }
        })
        .on_title_change(move |value: &SharedString| {
            let text = value.to_string();
            title.set(text.clone());
            cx.emit(TerminalPaneEvent::Title(text.into()));
        })
        .flex_1();

    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap(px(8.0))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .rounded(px(8.0))
                .overflow_hidden()
                .border(px(1.0))
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .p(px(8.0))
                .child(term),
        )
        .child(when(
            move || error.get().is_some(),
            move || {
                text(move || error.get().unwrap_or_default())
                    .text_color(move || theme().destructive)
            },
        ))
}

fn report_error(error: &Signal<Option<String>>, cx: &Scope<TerminalPaneEvent>, message: String) -> Backend {
    error.set(Some(message.clone()));
    cx.emit(TerminalPaneEvent::Error(message.into()));
    Backend::Failed
}
