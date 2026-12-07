//! The floating mic HUD: a small always-on-top mic button over every app.
//!
//! Settings › Floating mic shows it; tapping it starts or stops dictation
//! exactly as the hotkey toggle would, dragging moves it anywhere and it
//! stays there, its close button hides it, and the tray menu brings it back.
//! The button carries a red dot while a dictation records. It rests in the
//! top-right corner, offset by what the last drag left in settings.

use std::sync::Arc;
use std::sync::mpsc::SyncSender;

use rune::{Align, Cursor, Cx, Drag, El, OverlayHandle, OverlaySpec, Phase, ScreenEdge, Tx, row};
use rune_kit::{ControlSize, IconButton, IconButtonVariant};

use super::controls::{CAPSULE, status_dot};
use super::glass;
use super::icons::{CIRCLE_X, MIC};
use crate::desktop::i18n::tr;

/// The mic button's window, in points: the mic and its close in one pill.
const WINDOW: (f32, f32) = (116.0, 52.0);
/// Its rest margin from the screen's top-right corner.
const MARGIN: f32 = 12.0;

/// Moves the overlay window to an offset from its corner.
type Place = Arc<dyn Fn((f32, f32)) + Send + Sync>;
/// Saves the dragged offset to settings.
type SaveOffset = Arc<dyn Fn((f32, f32)) + Send + Sync>;
/// Hides the overlay window.
type Hide = Arc<dyn Fn() + Send + Sync>;

/// What a tap on the floating mic asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FloatingMicCommand {
    /// The mic button: start dictation when idle, stop it while recording.
    ToggleDictation,
    /// The close button: hide the button (the tray menu brings it back).
    Hide,
}

/// The floating mic overlay's state: whether a dictation records, and where
/// the last drag left it.
pub(crate) struct FloatingMic {
    recording: bool,
    offset: (f32, f32),
    /// The offset at the drag's press, so a move follows the pointer.
    drag_from: Option<(f32, f32)>,
    commands: SyncSender<FloatingMicCommand>,
    /// Moves the overlay window to an offset from its corner.
    place: Option<Place>,
    /// Saves the dragged offset to settings.
    save_offset: Option<SaveOffset>,
    /// Hides the overlay window.
    hide: Option<Hide>,
}

impl FloatingMic {
    fn send(&self, command: FloatingMicCommand) -> bool {
        self.commands.try_send(command).is_ok()
    }

    /// Moves the overlay window to `offset` from its top-right corner.
    fn place(&self, offset: (f32, f32)) {
        if let Some(place) = &self.place {
            place(offset);
        }
    }

    /// Sets where the button rests, moving its window there.
    fn set_offset(&mut self, offset: (f32, f32)) {
        self.offset = offset;
        self.place(offset);
    }

    /// The drag that moves the button: it follows the pointer one to one,
    /// and the release keeps it where it was let go, saving that spot.
    fn drag(&mut self, drag: &Drag, _tx: &mut Tx) {
        match drag.phase {
            Phase::Down => self.drag_from = Some(self.offset),
            Phase::Move => {
                let Some(from) = self.drag_from else {
                    return;
                };
                let offset = (from.0 + drag.dx, from.1 + drag.dy);
                self.offset = offset;
                self.place(offset);
            }
            Phase::Up => {
                self.drag_from = None;
                if drag.cancelled() {
                    // Escape or a lost pointer: back to where it rested.
                    self.place(self.offset);
                } else if let Some(save) = &self.save_offset {
                    save(self.offset);
                }
            }
        }
    }
}

fn poll(_mic: &mut FloatingMic, _now: f64, _tx: &mut Tx) -> bool {
    // Nothing moves on its own: the button only changes on a tap, a drag,
    // or a recording starting or stopping.
    false
}

fn view(mic: &FloatingMic, cx: &mut Cx<FloatingMic>) -> El {
    let p = glass::paint(cx.system_dark(), cx.env().scale);
    let mic_label = if mic.recording {
        tr("Stop dictation")
    } else {
        tr("Start dictation")
    };
    let mut button = IconButton::new(&MIC)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Large)
        .label(mic_label)
        .help(mic_label)
        .expanded(mic.recording)
        .on_press(|mic: &mut FloatingMic| {
            mic.send(FloatingMicCommand::ToggleDictation);
        })
        .build(p.k)
        .key("floating-mic-button");
    if mic.recording {
        button = button.child(status_dot(p.danger()).absolute(19.0, 4.0));
    }
    let close = IconButton::new(&CIRCLE_X)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Large)
        .label(tr("Hide floating mic"))
        .help(tr("Hide floating mic"))
        .on_press(|mic: &mut FloatingMic| {
            if mic.send(FloatingMicCommand::Hide)
                && let Some(hide) = &mic.hide
            {
                hide();
            }
        })
        .build(p.k)
        .key("floating-mic-close");
    let body = row()
        .key("floating-mic-pill")
        .h_full()
        .gap(4.0)
        .px(8.0)
        .center_y()
        .radius(CAPSULE.radius);
    let body = glass::dress(body, glass::Lift::Pill, |body| {
        let c = &p.k.c;
        body.fill(c.bg_base).border(p.hair, c.border_base)
    })
    .child(button)
    .child(close)
    // Only the pill takes the pointer, not the window around it; dragging
    // the pill moves the button.
    .hit()
    .cursor(Cursor::Grab)
    .on_drag(|mic: &mut FloatingMic, drag, tx| mic.drag(drag, tx));
    row()
        .key("floating-mic")
        .w_full()
        .h_full()
        .px(6.0)
        .py(6.0)
        .child(body)
}

/// The installed floating mic, for the runtime to show, hide, and keep in
/// step with the recording.
pub(crate) struct FloatingMicHandle {
    handle: OverlayHandle<FloatingMic>,
}

impl FloatingMicHandle {
    /// Shows the button over every app, or hides it.
    pub(crate) fn set_visible(&self, visible: bool) {
        if visible {
            self.handle.show();
        } else {
            self.handle.hide();
        }
    }

    /// Whether the button shows its recording dot.
    pub(crate) fn set_recording(&self, recording: bool) {
        self.handle.update(move |mic, _| {
            mic.recording = recording;
        });
    }

    /// Moves the button to a dragged offset from its corner.
    pub(crate) fn set_offset(&self, offset: (f32, f32)) {
        self.handle.update(move |mic, _| {
            mic.set_offset(offset);
        });
    }
}

/// Installs the floating mic overlay on `app`, resting at `offset` from its
/// top-right corner. `save_offset` persists a drag's landing spot; the
/// commands the mic sends arrive on `commands`' receiver, which the runtime
/// drains.
pub(crate) fn install<S: 'static>(
    app: &mut rune::App<S>,
    commands: SyncSender<FloatingMicCommand>,
    offset: (f32, f32),
    save_offset: impl Fn((f32, f32)) + Send + Sync + 'static,
) -> FloatingMicHandle {
    let spec = OverlaySpec {
        name: "Awaz floating mic",
        size: WINDOW,
        edge: ScreenEdge::Top,
        margin: MARGIN + offset.1,
        align: Align::End,
        inset: MARGIN - offset.0,
        interactive: true,
        view,
    }
    // The mic button is an Awaz control, never part of a screen recording.
    .options(rune::OverlayOptions {
        exclude_from_capture: true,
        ..Default::default()
    })
    // A hidden mic holds no GPU surface, swapchain, or window at rest.
    .release_gpu_when_hidden();
    let handle = app.overlay(
        spec.poll(poll),
        FloatingMic {
            recording: false,
            offset,
            drag_from: None,
            commands,
            place: None,
            save_offset: None,
            hide: None,
        },
    );
    // Only the drawn pill takes clicks; the window's transparent rest
    // passes them to the app beneath. Windows instead sizes each window to
    // what it draws, so the whole window may take the pointer there.
    #[cfg(not(target_os = "windows"))]
    handle.set_input(rune::OverlayInput::Regions);
    let (hide, place) = (handle.clone(), handle.clone());
    let save_offset = Arc::new(save_offset);
    handle.update(move |mic, _| {
        mic.hide = Some(Arc::new(move || hide.hide()));
        mic.place = Some(Arc::new(move |offset| {
            place.place(ScreenEdge::Top, MARGIN + offset.1);
            place.set_align(Align::End, MARGIN - offset.0);
        }));
        mic.save_offset = Some(save_offset);
    });
    FloatingMicHandle { handle }
}

/// Installs the mic on the Linux runtime and starts the thread that drains
/// its commands and keeps its window in step with the setting, the dragged
/// offset, and the recording. Windows and macOS drain it from their own
/// runtime ticks instead.
#[cfg(target_os = "linux")]
pub(crate) fn install_and_sync<S: 'static>(
    app: &mut rune::App<S>,
    host: crate::linux::app::HostHandle,
    shutdown: &'static std::sync::atomic::AtomicBool,
) {
    let (commands, receiver) = std::sync::mpsc::sync_channel(8);
    let floating_mic = install(
        app,
        commands,
        host.snapshot().settings.floating_mic_offset,
        crate::app_settings::save_floating_mic_offset,
    );
    let host = host.clone();
    std::thread::Builder::new()
        .name("hex-floating-mic".into())
        .spawn(move || {
            use std::sync::atomic::Ordering;
            let mut visible = None;
            let mut recording = None;
            let mut offset = None;
            while !shutdown.load(Ordering::Relaxed) {
                for command in receiver.try_iter() {
                    match command {
                        FloatingMicCommand::ToggleDictation => {
                            if let Err(error) = host.toggle_dictation() {
                                tracing::warn!(%error, "floating mic could not toggle dictation");
                            }
                        }
                        FloatingMicCommand::Hide => {
                            crate::app_settings::save_floating_mic_hud(false);
                            let _ = host.request(crate::linux::app::HostRequest::ReloadSettings);
                            floating_mic.set_visible(false);
                            visible = Some(false);
                        }
                    }
                }
                let snapshot = host.snapshot();
                let visible_now = snapshot.settings.floating_mic_hud;
                if visible != Some(visible_now) {
                    floating_mic.set_visible(visible_now);
                    visible = Some(visible_now);
                }
                let recording_now =
                    snapshot.desktop.activity.state.is_some_and(|state| {
                        state == crate::desktop::events::VoiceState::Dictating
                    });
                if recording != Some(recording_now) {
                    floating_mic.set_recording(recording_now);
                    recording = Some(recording_now);
                }
                let offset_now = snapshot.settings.floating_mic_offset;
                if offset != Some(offset_now) {
                    floating_mic.set_offset(offset_now);
                    offset = Some(offset_now);
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        })
        .expect("could not start the floating mic thread");
}
