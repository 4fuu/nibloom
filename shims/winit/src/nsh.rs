//! The NSH side of the winit shim: the root element, the starter handoff,
//! windows, input routing and the event pump.
//!
//! # Threading and extra windows
//!
//! `EventLoop::run_app` runs on the main thread, installs the pump created by
//! `run_app` into `PENDING_PUMP`, and calls the starter registered by
//! [`start`]. The starter calls NSH's `run_app`, which keeps the main thread
//! in the toolkit loop. NSH calls [`root`] on its engine thread; the root
//! declares the main window, takes the pending pump and spawns it on the
//! engine thread.
//!
//! The handler is `!Send` and lives on the main thread's stack. On Linux and
//! Windows it is moved to the engine thread once through [`SendAppPtr`]; the
//! main thread stays blocked in NSH until the engine signals quit, and NSH
//! joins the engine thread before `run_app` returns.
//!
//! On macOS AppKit must own the UI work on the main thread, so the handler
//! stays registered there. The engine pump collects bounded batches (at most
//! 64 events) and awaits `nsh_core::element::run_on_main_thread`, which runs
//! one batch at a time on the main thread. That callback validates the
//! installation generation and a non-reentrant borrow before borrowing the
//! handler, then reports `MainThreadError` back to the pump. Main-thread
//! display queries read a cache refreshed by the engine between batches, and
//! extra window creation is queued to the engine rather than opening a
//! window from a main-thread AppKit callback.
//!
//! For Winc on macOS, the first main-thread dispatch also aliases NSH's app
//! delegate object as `WinitApplicationDelegate` (same instance layout) so
//! Winc's AppKit hooks can attach menu and quit callbacks, and strips NSH's
//! standalone Edit/Window menus because Winc installs its own. AppKit's
//! `applicationWillTerminate:` delivers `ApplicationHandler::exiting` once
//! before NSH's own termination handler runs.
//!
//! Every NSH window has its own content task on the engine (in NSH 0.10 all
//! windows render on the same engine thread; the channels keep the boundary
//! explicit and make the split portable to a per-window engine):
//!
//! - The host pump owns the handler. Each window's content task receives
//!   window mutations and finished frames (`WindowControl`) from the host
//!   through a tokio channel, and presents drawings in its `canvas` painter.
//! - Input handlers on each window's root view translate NSH events and send
//!   them over the internal tokio channel to the host pump. Extra windows
//!   forward their input over that same channel; the host pump delivers it
//!   to the `ApplicationHandler` under the extra window's `WindowId` and
//!   routes any window mutations for it back over its `WindowControl`
//!   channel. Thus an extra window's content task never owns application
//!   state; it only mirrors the host's window and presents its drawings.
//!
//! # Input notes
//!
//! On NSH's Linux backend a primary mouse press arrives as
//! `on_press_down` (`on_press` fires at release), the secondary button's
//! press arrives as `on_context_menu`, and other buttons only report release /
//! `on_aux_click` (their press is synthesized around the release). Touch
//! events are mapped only for `PointerType::Touch`, because NSH also reports
//! mouse pointers to views that listen to `on_touch`.
//!
//! Each window carries a transparent focus stop positioned at the winit IME
//! cursor area and focused while IME is allowed (`ime.rs`). NSH delivers its
//! committed text and composition through `on_text_input` and
//! `on_composition_change`. While the stop is focused, a window-scoped keymap
//! forwards named keys and modified character keys to the winit panel as
//! synthetic key events, and lets unmodified characters reach the input
//! method.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(target_os = "linux")]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use nsh_core::element::desktop::window as app_window;
use nsh_core::element::{FileDragEvent, FileDropEvent};
use nsh_core::prelude::*;
use nsh_core::{
    AuxClickEvent, ContextMenuEvent, Cursor as NshCursor, KeyEvent as NshKeyEvent, MouseEvent,
    PinchEvent, PressEvent, TouchEvent, WheelEvent,
};
use nsh_core::desktop::{
    DisplayId, TitleBarOptions, TitleBarStyle, WindowAttributes as NshWindowAttributes, WindowFrame, WindowFrameStyle,
    WindowKind, WindowLevel as NshWindowLevel, WindowMode, WindowPosition, WindowState,
};
use nsh_core::geometry::{point, px, Points, Size as NshSize};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender, error::TryRecvError};

use crate::application::ApplicationHandler;
use crate::error::ExternalError;
#[cfg(target_os = "linux")]
use crate::error::NotSupportedError;
use crate::event::{ElementState, InnerSizeWriter, Modifiers, MouseButton, StartCause, WindowEvent};
use crate::event_loop::{ActiveEventLoop, ControlFlow};
use crate::window::{
    cursor_to_nsh, nsh_level, Cursor, Fullscreen, Icon, ResizeDirection, Theme, Window,
    WindowAttributes, WindowButtons, WindowId, WindowLevel,
};

type NshWindowRef = nsh_core::element::desktop::WindowRef;

static HOST: Mutex<Option<Arc<LoopShared>>> = Mutex::new(None);
static PENDING_PUMP: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);

pub(crate) fn install_host(shared: Arc<LoopShared>) {
    *HOST.lock().expect("host lock") = Some(shared);
}

pub(crate) fn finish_run() {
    PENDING_PUMP.lock().expect("pump lock").take();
    *HOST.lock().expect("host lock") = None;
}

pub(crate) fn install_pump(pump: Box<dyn FnOnce() + Send>) {
    *PENDING_PUMP.lock().expect("pump lock") = Some(pump);
}

/// Starts NSH's runner on the calling thread when the event loop runs.
pub fn take_starter() -> Option<Box<dyn FnOnce()>> {
    STARTER.with(|slot| slot.borrow_mut().take())
}

thread_local! {
    /// The NSH runner registered by [`start`] on the main thread.
    static STARTER: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Arranges for `EventLoop::run_app` to run `run` after starting NSH's main
/// loop with `starter`.
///
/// `starter` must call the platform's `run_app` (for example
/// `nsh_platform_linux::run_app(AppSource::Rust(Root::of::<App>()), options)`),
/// where the root component returns [`root`]. `run` is the application entry
/// (`winc_app::run`).
pub fn start(starter: Box<dyn FnOnce()>, run: impl FnOnce()) {
    STARTER.with(|slot| *slot.borrow_mut() = Some(starter));
    run();
}

/// Moves the `!Send` handler pointer to NSH's engine thread once.
///
/// # Safety
///
/// The pointer is only dereferenced by the pump task spawned on the engine
/// thread. The main thread calls `starter` immediately after installing the
/// pump and remains inside NSH's toolkit loop until the pump has finished
/// using the pointer, called `ApplicationHandler::exiting`, dropped every
/// borrow of the handler and called `nsh_core::element::desktop::quit()`. NSH
/// joins the engine thread before its `run_app` returns, so the borrow is
/// over before `run_app` returns to its caller. No other task or thread
/// accesses the handler pointer.
#[cfg(not(target_os = "macos"))]
pub(crate) struct SendAppPtr<A>(*mut A);

// SAFETY: see the type's documentation; the main thread stays blocked while
// the single engine pump borrows the handler, and the pump ends before quit.
#[cfg(not(target_os = "macos"))]
unsafe impl<A> Send for SendAppPtr<A> {}

#[cfg(target_os = "macos")]
use std::cell::{Cell, RefCell};

#[cfg(target_os = "macos")]
use nsh_platform_macos::objc2::ffi;
#[cfg(target_os = "macos")]
use nsh_platform_macos::objc2::{msg_send, sel};
#[cfg(target_os = "macos")]
use nsh_platform_macos::objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
#[cfg(target_os = "macos")]
use nsh_platform_macos::objc2_app_kit::NSApplication;

#[cfg(not(target_os = "macos"))]
impl<A> SendAppPtr<A> {
    pub(crate) fn new(ptr: *mut A) -> Self {
        Self(ptr)
    }
}

#[cfg(target_os = "macos")]
struct MainRegistration {
    generation: u64,
    app: *mut (),
    shared: Arc<LoopShared>,
    exiting: fn(*mut (), &ActiveEventLoop),
}

#[cfg(target_os = "macos")]
thread_local! {
    static MAIN_HANDLER: RefCell<Option<MainRegistration>> = const { RefCell::new(None) };
    static MAIN_DISPATCH_DEPTH: Cell<u32> = const { Cell::new(0) };
    static EXITING_DISPATCHED: Cell<bool> = const { Cell::new(false) };
}

#[cfg(target_os = "macos")]
static MAIN_GENERATION: AtomicU64 = AtomicU64::new(1);

#[cfg(target_os = "macos")]
static ORIGINAL_WILL_TERMINATE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// NSH installs its own standard Edit and Window menus for standalone NSH
/// apps. Winc's macOS integration builds those menus itself (and expects only
/// the app menu to exist when it starts), so remove the NSH-created trailing
/// menus before the first application callback. The app menu and its services
/// stay in place.
#[cfg(target_os = "macos")]
fn strip_nsh_standard_menus() {
    thread_local! {
        static STRIPPED: Cell<bool> = const { Cell::new(false) };
    }
    STRIPPED.with(|stripped| {
        if stripped.get() {
            return;
        }
        let Some(mtm) = nsh_platform_macos::objc2::MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        // SAFETY: on the main thread, the main menu and its items are AppKit
        // objects; only counts and indexes are passed to removeItemAtIndex:.
        let main_menu: *mut AnyObject = unsafe { msg_send![&*app, mainMenu] };
        if main_menu.is_null() {
            return;
        }
        let count: isize = unsafe { msg_send![main_menu, numberOfItems] };
        if count <= 0 {
            return;
        }
        for index in (1..count).rev() {
            let _: () = unsafe { msg_send![main_menu, removeItemAtIndex: index] };
        }
        stripped.set(true);
    });
}

/// Winc's macOS integration looks up winit's delegate class by name and adds
/// its menu, quit and lifecycle callbacks to it. NSH creates an equivalent
/// `NshAppDelegate`; reclass that instance (same size, no added ivars) as a
/// subclass named `WinitApplicationDelegate` before application callbacks run.
#[cfg(target_os = "macos")]
fn ensure_winit_delegate_alias() {
    thread_local! {
        static ALIASED: Cell<bool> = const { Cell::new(false) };
    }
    ALIASED.with(|aliased| {
        if aliased.get() {
            return;
        }
        let Some(mtm) = nsh_platform_macos::objc2::MainThreadMarker::new() else {
            return;
        };
        // SAFETY: AppKit calls run on the main thread (the marker above).
        // NSApplication's delegate property is read-only here; the pointer is
        // checked before use.
        let delegate: *mut AnyObject = unsafe {
            let app = NSApplication::sharedApplication(mtm);
            msg_send![&*app, delegate]
        };
        if delegate.is_null() {
            return;
        }
        let current = unsafe { ffi::object_getClass(delegate) };
        if current.is_null() {
            return;
        }
        let name = c"WinitApplicationDelegate";
        let alias = match AnyClass::get(name) {
            Some(class) => class as *const AnyClass,
            None => {
                let raw = unsafe { ffi::objc_allocateClassPair(current, name.as_ptr(), 0) };
                if raw.is_null() {
                    log::warn!("winit-nsh: could not create the winit app delegate class");
                    return;
                }
                // Keep NSH's shutdown behaviour, and deliver winit's exiting
                // callback before AppKit terminates the process.
                let selector = sel!(applicationWillTerminate:);
                let method = unsafe { ffi::class_getInstanceMethod(current, selector) };
                if let Some(method) = unsafe { method.as_ref() } {
                    if let Some(imp) = unsafe { ffi::method_getImplementation(method) } {
                        ORIGINAL_WILL_TERMINATE.store(imp as usize, Ordering::Release);
                    }
                }
                type WillTerminate =
                    extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);
                let will_terminate: WillTerminate = application_will_terminate;
                // SAFETY: the signature is `v@:@`, matching NSApplicationDelegate.
                let imp = unsafe { std::mem::transmute::<WillTerminate, Imp>(will_terminate) };
                let added = unsafe {
                    ffi::class_addMethod(
                        raw,
                        selector,
                        imp,
                        c"v@:@".as_ptr(),
                    )
                };
                if !added.as_bool() {
                    log::warn!("winit-nsh: could not install applicationWillTerminate:");
                }
                // The alias adds only methods, never ivars, so switching the
                // existing delegate object to it preserves its layout.
                unsafe { ffi::objc_registerClassPair(raw) };
                raw as *const AnyClass
            }
        };
        // SAFETY: the alias is either the subclass just registered for this
        // object's class or a class already installed for the delegate; it has
        // no extra ivars, matching the object's allocation.
        unsafe { ffi::object_setClass(delegate, alias) };
        aliased.set(true);
    });
}

#[cfg(target_os = "macos")]
pub(crate) fn install_main_handler<A, T>(app: *mut A, shared: Arc<LoopShared>) -> u64
where
    A: ApplicationHandler<T> + 'static,
    T: 'static,
{
    assert!(
        nsh_platform_macos::objc2::MainThreadMarker::new().is_some(),
        "winit-nsh: EventLoop::run_app must run on the main thread"
    );
    let generation = MAIN_GENERATION.fetch_add(1, Ordering::SeqCst);
    MAIN_DISPATCH_DEPTH.with(|depth| assert_eq!(depth.get(), 0, "winit-nsh: nested dispatch"));
    EXITING_DISPATCHED.with(|exiting| exiting.set(false));
    MAIN_HANDLER.with(|slot| {
        let mut slot = slot.borrow_mut();
        assert!(
            slot.is_none(),
            "winit-nsh: an ApplicationHandler is already installed on this thread"
        );
        *slot = Some(MainRegistration {
            generation,
            app: app.cast(),
            shared,
            exiting: call_exiting::<A, T>,
        });
    });
    generation
}

#[cfg(target_os = "macos")]
fn call_exiting<A, T>(app: *mut (), active: &ActiveEventLoop)
where
    A: ApplicationHandler<T> + 'static,
    T: 'static,
{
    // SAFETY: the pointer and this function are registered together by
    // `install_main_handler` for the same handler type and generation.
    let app = unsafe { &mut *app.cast::<A>() };
    app.exiting(active);
}

/// Delivers `ApplicationHandler::exiting` from AppKit's termination path.
/// AppKit uses this path for Cmd+Q when Winc allows the quit; winit calls
/// `LoopExiting` here before backing out of `NSApplication::run`.
#[cfg(target_os = "macos")]
fn deliver_exiting_on_main() {
    assert!(
        nsh_platform_macos::objc2::MainThreadMarker::new().is_some(),
        "winit-nsh: applicationWillTerminate: must run on the main thread"
    );
    let depth = MAIN_DISPATCH_DEPTH.with(|depth| depth.get());
    if depth != 0 {
        log::error!("winit-nsh: applicationWillTerminate: arrived during an ApplicationHandler callback");
        return;
    }
    let Some((app, shared, exiting)) = MAIN_HANDLER.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref()
            .map(|registration| {
                (
                    registration.app,
                    registration.shared.clone(),
                    registration.exiting,
                )
            })
    }) else {
        return;
    };
    shared.exit_requested.store(true, Ordering::SeqCst);
    if EXITING_DISPATCHED.with(|dispatched| dispatched.replace(true)) {
        log::debug!("winit-nsh: exiting was already dispatched before termination");
        return;
    }
    MAIN_DISPATCH_DEPTH.with(|depth| depth.set(1));
    struct ResetDepth;
    impl Drop for ResetDepth {
        fn drop(&mut self) {
            MAIN_DISPATCH_DEPTH.with(|depth| depth.set(0));
        }
    }
    let _reset = ResetDepth;
    log::debug!("winit-nsh: dispatching ApplicationHandler::exiting from applicationWillTerminate");
    exiting(app, &ActiveEventLoop::new(shared));
}

#[cfg(target_os = "macos")]
extern "C-unwind" fn application_will_terminate(
    this: *mut AnyObject,
    cmd: Sel,
    notification: *mut AnyObject,
) {
    deliver_exiting_on_main();
    let original = ORIGINAL_WILL_TERMINATE.load(Ordering::Acquire);
    if original != 0 {
        // SAFETY: the IMP was read from NSH's applicationWillTerminate:
        // method, whose Objective-C signature is `v@:@`.
        let original = unsafe {
            std::mem::transmute::<
                usize,
                unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject),
            >(original)
        };
        unsafe { original(this, cmd, notification) };
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn invalidate_main_handler(generation: u64) {
    assert!(
        nsh_platform_macos::objc2::MainThreadMarker::new().is_some(),
        "winit-nsh: EventLoop::run_app must finish on the main thread"
    );
    MAIN_HANDLER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|registration| registration.generation == generation)
        {
            *slot = None;
        }
    });
}

#[cfg(target_os = "macos")]
enum MainEvent<T> {
    NewEvents(StartCause),
    Resumed,
    WindowEvent {
        window_id: WindowId,
        event: WindowEvent,
    },
    UserEvent(T),
    AboutToWait,
    Exiting,
}

#[cfg(target_os = "macos")]
struct MainBatch<T> {
    events: Vec<MainEvent<T>>,
}

#[cfg(target_os = "macos")]
fn dispatch_batch_main<A, T>(generation: u64, batch: MainBatch<T>) -> bool
where
    A: ApplicationHandler<T> + 'static,
    T: 'static,
{
    assert!(
        nsh_platform_macos::objc2::MainThreadMarker::new().is_some(),
        "winit-nsh: ApplicationHandler callbacks must run on the main thread"
    );
    ensure_winit_delegate_alias();
    strip_nsh_standard_menus();
    let Some((app, shared)) = MAIN_HANDLER.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref()
            .filter(|registration| registration.generation == generation)
            .map(|registration| (registration.app, registration.shared.clone()))
    }) else {
        return false;
    };
    let depth = MAIN_DISPATCH_DEPTH.with(|depth| {
        let current = depth.get();
        if current == 0 {
            depth.set(1);
        }
        current
    });
    assert_eq!(
        depth, 0,
        "winit-nsh: ApplicationHandler callback entered recursively on the main thread"
    );
    struct ResetDepth;
    impl Drop for ResetDepth {
        fn drop(&mut self) {
            MAIN_DISPATCH_DEPTH.with(|depth| depth.set(0));
        }
    }
    let _reset = ResetDepth;

    let active = ActiveEventLoop::new(shared.clone());
    // SAFETY: `app` is the pointer installed by `EventLoop::run_app` for this
    // exact handler type and generation. That call keeps `&mut A` on its stack
    // while the starter blocks NSH's main loop, no engine task dereferences the
    // pointer, and the pump awaits each main-thread batch before sending the
    // next. `ResetDepth` rejects re-entry, and invalidation prevents a stale
    // generation from borrowing the handler after `run_app` returns.
    let app = unsafe { &mut *app.cast::<A>() };

    for event in batch.events {
        if shared.exit_requested.load(Ordering::SeqCst)
            && !matches!(&event, MainEvent::Exiting)
        {
            break;
        }
        match event {
            MainEvent::NewEvents(cause) => app.new_events(&active, cause),
            MainEvent::Resumed => app.resumed(&active),
            MainEvent::WindowEvent { window_id, event } => {
                let scale_change = match &event {
                    WindowEvent::ScaleFactorChanged { scale_factor, .. } => Some(*scale_factor),
                    _ => None,
                };
                app.window_event(&active, window_id, event);
                if let Some(scale) = scale_change {
                    finish_scale_factor_change(&shared, window_id, scale);
                }
            }
            MainEvent::UserEvent(event) => app.user_event(&active, event),
            MainEvent::AboutToWait => app.about_to_wait(&active),
            MainEvent::Exiting => {
                if EXITING_DISPATCHED.with(|dispatched| dispatched.replace(true)) {
                    log::debug!("winit-nsh: skipping a duplicate ApplicationHandler::exiting");
                } else {
                    log::debug!("winit-nsh: dispatching ApplicationHandler::exiting");
                    app.exiting(&active);
                }
            }
        }
    }
    true
}

#[cfg(target_os = "macos")]
async fn dispatch_batch_to_main<A, T>(generation: u64, batch: MainBatch<T>) -> bool
where
    A: ApplicationHandler<T> + 'static,
    T: Send + 'static,
{
    match nsh_core::element::run_on_main_thread(move || {
        dispatch_batch_main::<A, T>(generation, batch)
    })
    .await
    {
        Ok(true) => true,
        Ok(false) => {
            log::debug!("winit-nsh: stopping the pump for an invalidated handler");
            false
        }
        Err(error) => {
            log::error!("winit-nsh: main-thread dispatch failed: {error}");
            false
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn spawn_pump_on_main<A, T>(
    shared: Arc<LoopShared>,
    user_rx: UnboundedReceiver<T>,
    generation: u64,
) where
    A: ApplicationHandler<T> + 'static,
    T: Send + 'static,
{
    nsh_core::element::spawn(async move {
        if let Some(internal_rx) = shared.take_internal_rx() {
            pump_on_main::<A, T>(&shared, internal_rx, user_rx, generation).await;
        }
        nsh_core::element::desktop::quit();
    });
}

#[cfg(target_os = "macos")]
async fn pump_on_main<A, T>(
    shared: &Arc<LoopShared>,
    mut internal_rx: UnboundedReceiver<InternalEvent>,
    mut user_rx: UnboundedReceiver<T>,
    generation: u64,
) where
    A: ApplicationHandler<T> + 'static,
    T: Send + 'static,
{
    crate::monitor::refresh_displays();

    if let Some(mut jobs_rx) = shared.take_jobs_rx() {
        let jobs_shared = Arc::clone(shared);
        nsh_core::element::spawn(async move {
            while let Some(job) = jobs_rx.recv().await {
                if job.shared.closed.load(Ordering::Acquire) {
                    continue;
                }
                let nsh_id = format!("winit-{}", job.id.0);
                if let Err(error) =
                    open_extra_window_on_engine(nsh_id, job.init, job.shared.clone())
                {
                    log::error!(
                        "winit-nsh: could not open window {:?}: {error}",
                        job.id
                    );
                    job.shared.closed.store(true, Ordering::Release);
                    jobs_shared.remove_window(job.id);
                }
            }
        });
    }

    let mut pending_internal: Option<InternalEvent> = None;
    let mut pending_user: Option<T> = None;
    let mut user_open = true;
    let mut cause = Some(StartCause::Init);
    let mut needs_resumed = true;
    let mut alive = true;

    while alive && !shared.exit_requested.load(Ordering::SeqCst) {
        crate::monitor::refresh_displays();
        let mut batch = MainBatch {
            events: Vec::with_capacity(16),
        };
        if let Some(cause) = cause.take() {
            batch.events.push(MainEvent::NewEvents(cause));
        }
        if needs_resumed {
            batch.events.push(MainEvent::Resumed);
            needs_resumed = false;
        }
        const MAX_BATCH_EVENTS: usize = 64;
        let mut full = false;
        loop {
            if batch.events.len() >= MAX_BATCH_EVENTS {
                full = true;
                break;
            }
            if let Some(event) = pending_internal.take() {
                if let Some(event) = main_event_from_internal(shared, event) {
                    batch.events.push(event);
                }
                continue;
            }
            if let Some(event) = pending_user.take() {
                batch.events.push(MainEvent::UserEvent(event));
                continue;
            }
            match internal_rx.try_recv() {
                Ok(event) => {
                    if let Some(event) = main_event_from_internal(shared, event) {
                        batch.events.push(event);
                    }
                    continue;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
            if user_open {
                match user_rx.try_recv() {
                    Ok(event) => {
                        batch.events.push(MainEvent::UserEvent(event));
                        continue;
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => user_open = false,
                }
            }
            break;
        }
        if !full {
            batch.events.push(MainEvent::AboutToWait);
        }
        if !dispatch_batch_to_main::<A, T>(generation, batch).await {
            alive = false;
            break;
        }
        if shared.exit_requested.load(Ordering::SeqCst) {
            break;
        }
        if full {
            continue;
        }
        let flow = *shared
            .control_flow
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        match wait_for_events(
            &mut internal_rx,
            &mut user_rx,
            &mut user_open,
            &mut pending_internal,
            &mut pending_user,
            flow,
        )
        .await
        {
            Some(next_cause) => cause = Some(next_cause),
            None => {
                alive = false;
                break;
            }
        }
    }

    if alive {
        let batch = MainBatch {
            events: vec![MainEvent::Exiting],
        };
        let _ = dispatch_batch_to_main::<A, T>(generation, batch).await;
    }
}

#[cfg(target_os = "macos")]
fn main_event_from_internal<T>(
    shared: &Arc<LoopShared>,
    event: InternalEvent,
) -> Option<MainEvent<T>> {
    match event {
        InternalEvent::WindowEvent { window_id, event } => Some(MainEvent::WindowEvent {
            window_id,
            event,
        }),
        InternalEvent::RedrawRequested(window_id) => {
            let window = shared.window(window_id)?;
            window
                .redraw_pending
                .swap(false, Ordering::AcqRel)
                .then_some(MainEvent::WindowEvent {
                    window_id,
                    event: WindowEvent::RedrawRequested,
                })
        }
    }
}

pub(crate) enum InternalEvent {
    WindowEvent {
        window_id: WindowId,
        event: WindowEvent,
    },
    RedrawRequested(WindowId),
}

#[derive(Clone)]
pub(crate) struct WindowInit {
    pub(crate) title: String,
    pub(crate) size: Option<NshSize<Points>>,
    pub(crate) min_size: Option<NshSize<Points>>,
    pub(crate) max_size: Option<NshSize<Points>>,
    pub(crate) position: Option<WindowPosition>,
    pub(crate) resizable: bool,
    pub(crate) decorations: bool,
    pub(crate) fullsize_title_bar: bool,
    pub(crate) transparent: bool,
    pub(crate) content_protected: bool,
    pub(crate) level: NshWindowLevel,
    pub(crate) buttons: WindowButtons,
    pub(crate) visible: bool,
    pub(crate) active: bool,
    pub(crate) maximized: bool,
    pub(crate) fullscreen: bool,
}

impl WindowInit {
    pub(crate) fn from_attributes(attrs: &WindowAttributes, scale: f64) -> Self {
        let size = attrs
            .inner_size
            .map(|size| size_to_points(size, scale))
            .or_else(|| Some(NshSize::new(px(800.0), px(600.0))));
        let min_size = attrs.min_inner_size.map(|size| size_to_points(size, scale));
        let max_size = attrs.max_inner_size.map(|size| size_to_points(size, scale));
        let position = attrs.position.map(|position| {
            let logical = position.to_logical::<f64>(scale);
            WindowPosition::At(point(px(logical.x as f32), px(logical.y as f32)))
        });
        Self {
            title: attrs.title.clone(),
            size,
            min_size,
            max_size,
            position,
            resizable: attrs.resizable,
            decorations: attrs.decorations,
            fullsize_title_bar: attrs.platform_specific.fullsize_content_view
                && attrs.platform_specific.titlebar_transparent
                && attrs.platform_specific.title_hidden,
            transparent: attrs.transparent,
            content_protected: attrs.content_protected,
            level: nsh_level(attrs.window_level),
            buttons: attrs.enabled_buttons,
            visible: attrs.visible,
            active: attrs.active,
            maximized: attrs.maximized,
            fullscreen: attrs.fullscreen.is_some(),
        }
    }
}

fn size_to_points(size: dpi::Size, scale: f64) -> NshSize<Points> {
    let logical = size.to_logical::<f64>(scale);
    NshSize::new(
        px(logical.width.max(1.0) as f32),
        px(logical.height.max(1.0) as f32),
    )
}

pub(crate) enum WindowControl {
    Present(nsh_core::canvas::Drawing),
    Configure(WindowInit),
    SetTitle(String),
    SetVisible(bool),
    SetInnerSize { width: f32, height: f32 },
    SetPosition { x: f32, y: f32 },
    SetBounds {
        x: Option<f32>,
        y: Option<f32>,
        width: Option<f32>,
        height: Option<f32>,
    },
    SetMinSize(Option<NshSize<Points>>),
    SetMaxSize(Option<NshSize<Points>>),
    SetResizable(bool),
    SetDecorations(bool),
    SetTransparent(bool),
    SetMaximized(bool),
    SetMinimized(bool),
    SetFullscreen(bool),
    SetWindowLevel(NshWindowLevel),
    SetContentProtected(bool),
    SetEnabledButtons(WindowButtons),
    SetCursor,
    SetCursorVisible,
    Focus,
    SetImeAllowed(bool),
    SetImeCursorArea { x: f32, y: f32, width: f32, height: f32 },
    FocusIme,
    RequestAttention { critical: bool },
    Close,
}

pub(crate) struct WindowCache {
    pub(crate) title: String,
    pub(crate) inner_size: dpi::PhysicalSize<u32>,
    pub(crate) outer_size: dpi::PhysicalSize<u32>,
    pub(crate) outer_position: dpi::PhysicalPosition<i32>,
    pub(crate) scale_factor: f64,
    pub(crate) maximized: bool,
    pub(crate) minimized: bool,
    pub(crate) visible: bool,
    pub(crate) focused: bool,
    pub(crate) fullscreen: Option<Fullscreen>,
    pub(crate) decorations: bool,
    pub(crate) resizable: bool,
    pub(crate) enabled_buttons: WindowButtons,
    pub(crate) window_level: WindowLevel,
    pub(crate) theme: Option<Theme>,
    pub(crate) cursor: Cursor,
    pub(crate) cursor_visible: bool,
    pub(crate) ime_allowed: bool,
    pub(crate) transparent: bool,
    pub(crate) content_protected: bool,
    pub(crate) resize_increments: Option<dpi::PhysicalSize<u32>>,
    pub(crate) window_icon: Option<Icon>,
    pub(crate) display: Option<DisplayId>,
    reported_inner: Option<dpi::PhysicalSize<u32>>,
    reported_outer_position: Option<dpi::PhysicalPosition<i32>>,
    reported_focus: Option<bool>,
    reported_minimized: Option<bool>,
    nsh_mode: Option<WindowMode>,
}

impl WindowCache {
    fn new(title: String) -> Self {
        Self {
            title,
            inner_size: dpi::PhysicalSize::new(800, 600),
            outer_size: dpi::PhysicalSize::new(800, 600),
            outer_position: dpi::PhysicalPosition::new(0, 0),
            scale_factor: 1.0,
            maximized: false,
            minimized: false,
            visible: true,
            focused: false,
            fullscreen: None,
            decorations: true,
            resizable: true,
            enabled_buttons: WindowButtons::all(),
            window_level: WindowLevel::Normal,
            theme: None,
            cursor: Cursor::default(),
            cursor_visible: true,
            ime_allowed: false,
            transparent: false,
            content_protected: false,
            resize_increments: None,
            window_icon: None,
            display: None,
            reported_inner: None,
            reported_outer_position: None,
            reported_focus: None,
            reported_minimized: None,
            nsh_mode: None,
        }
    }
}

pub(crate) struct InputState {
    pub(crate) modifiers: Modifiers,
    pub(crate) pressed_mods: crate::keyboard::ModifiersKeys,
    pub(crate) cursor: dpi::PhysicalPosition<f64>,
    pub(crate) cursor_inside: bool,
    pub(crate) pressed_buttons: std::collections::HashSet<MouseButton>,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            modifiers: Modifiers::default(),
            pressed_mods: crate::keyboard::ModifiersKeys::empty(),
            cursor: dpi::PhysicalPosition::new(0.0, 0.0),
            cursor_inside: false,
            pressed_buttons: std::collections::HashSet::new(),
        }
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(target_os = "linux", allow(dead_code))]
enum PointerDragMode {
    Move {
        grab: (f64, f64),
    },
    Resize {
        direction: ResizeDirection,
        start_origin: (f64, f64),
        start_size: (f64, f64),
        start_pointer: (f64, f64),
    },
}

#[derive(Clone, Copy)]
struct PointerDrag {
    mode: PointerDragMode,
    last_origin: (f64, f64),
    scale: f64,
}

pub(crate) struct WindowShared {
    pub(crate) id: WindowId,
    pub(crate) loop_ref: Weak<LoopShared>,
    pub(crate) internal_tx: UnboundedSender<InternalEvent>,
    control_tx: UnboundedSender<WindowControl>,
    control_rx: Mutex<Option<UnboundedReceiver<WindowControl>>>,
    cache: Mutex<WindowCache>,
    pub(crate) redraw_pending: AtomicBool,
    pub(crate) closed: AtomicBool,
    #[cfg(target_os = "linux")]
    root_node: AtomicU32,
    pointer_drag: Mutex<Option<PointerDrag>>,
    pub(crate) input: Mutex<InputState>,
    pub(crate) ime: Mutex<crate::ime::ImeState>,
    pending_scale_writers: Mutex<VecDeque<(Arc<Mutex<dpi::PhysicalSize<u32>>>, dpi::PhysicalSize<u32>)>>,
    #[cfg(target_os = "macos")]
    pub(crate) dialog_queue: Arc<crate::dialog::FileDialogQueue>,
}

impl WindowShared {
    fn new(
        id: WindowId,
        loop_ref: Weak<LoopShared>,
        internal_tx: UnboundedSender<InternalEvent>,
        cache: WindowCache,
    ) -> Arc<Self> {
        let (control_tx, control_rx) = unbounded_channel();
        Arc::new(Self {
            id,
            loop_ref,
            internal_tx,
            control_tx,
            control_rx: Mutex::new(Some(control_rx)),
            cache: Mutex::new(cache),
            redraw_pending: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            #[cfg(target_os = "linux")]
            root_node: AtomicU32::new(0),
            pointer_drag: Mutex::new(None),
            input: Mutex::new(InputState::default()),
            ime: Mutex::new(crate::ime::ImeState::default()),
            pending_scale_writers: Mutex::new(VecDeque::new()),
            #[cfg(target_os = "macos")]
            dialog_queue: crate::dialog::FileDialogQueue::new(),
        })
    }

    pub(crate) fn cache(&self) -> std::sync::MutexGuard<'_, WindowCache> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn send(&self, control: WindowControl) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        let _ = self.control_tx.send(control);
    }

    pub(crate) fn take_control_rx(&self) -> Option<UnboundedReceiver<WindowControl>> {
        self.control_rx.lock().ok()?.take()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn show_file_dialog(
        &self,
        options: crate::platform::macos::FileDialogOptions<'_>,
        done: impl FnOnce(Option<std::path::PathBuf>) + Send + 'static,
    ) -> bool {
        self.dialog_queue.show(options, done)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn set_root_node(&self, node: nsh_core::NodeId) {
        self.root_node.store(node, Ordering::Release);
    }

    pub(crate) fn start_window_drag(
        self: &Arc<Self>,
        resize: Option<ResizeDirection>,
    ) -> Result<(), ExternalError> {
        #[cfg(target_os = "linux")]
        {
            let node = self.root_node.load(Ordering::Acquire);
            if node == 0 {
                log::warn!("winit-nsh: window drag requested before the window was rendered");
                return Err(ExternalError::NotSupported(NotSupportedError::new()));
            }
            let scale = self.cache().scale_factor;
            let cursor = self
                .input
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cursor;
            let x = (cursor.x / scale) as f32;
            let y = (cursor.y / scale) as f32;
            log::debug!(
                "winit-nsh: drag start resize={resize:?} node={node} cursor=({}, {}) logical=({x:.1}, {y:.1})",
                cursor.x, cursor.y
            );
            let shared = Arc::clone(self);
            let _ = nsh_core::element::run_on_main_thread(move || {
                let held = shared
                    .input
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pressed_buttons
                    .contains(&MouseButton::Left);
                if !held {
                    log::debug!("winit-nsh: skipping window drag; the pointer was released");
                    return;
                }
                begin_native_drag(node, x, y, resize);
            });
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            log::debug!("winit-nsh: pointer drag start resize={resize:?}");
            self.start_pointer_drag(resize);
            Ok(())
        }
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    fn start_pointer_drag(&self, resize: Option<ResizeDirection>) {
        let (origin, size, scale) = {
            let cache = self.cache();
            if cache.maximized || cache.fullscreen.is_some() {
                log::debug!("winit-nsh: ignoring pointer drag in the window's current mode");
                return;
            }
            if resize.is_some() && !cache.resizable {
                log::debug!("winit-nsh: ignoring pointer resize on a fixed-size window");
                return;
            }
            let scale = cache.scale_factor;
            let scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            };
            (
                (
                    f64::from(cache.outer_position.x),
                    f64::from(cache.outer_position.y),
                ),
                (
                    f64::from(cache.outer_size.width),
                    f64::from(cache.outer_size.height),
                ),
                scale,
            )
        };
        let cursor = self
            .input
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cursor;
        let mode = match resize {
            None => PointerDragMode::Move {
                grab: (cursor.x, cursor.y),
            },
            Some(direction) => {
                if size.0 < 1.0 || size.1 < 1.0 {
                    log::debug!("winit-nsh: ignoring pointer resize before the window has a size");
                    return;
                }
                PointerDragMode::Resize {
                    direction,
                    start_origin: origin,
                    start_size: size,
                    start_pointer: (origin.0 + cursor.x, origin.1 + cursor.y),
                }
            }
        };
        *self
            .pointer_drag
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(PointerDrag {
            mode,
            last_origin: origin,
            scale,
        });
    }

    /// Applies an active pointer-emulated move or resize from the latest cursor
    /// position, updating the optimistic window bounds and sending one
    /// combined frame to NSH.
    pub(crate) fn apply_pointer_drag(&self) {
        let (cursor, held) = {
            let input = self.input.lock().unwrap_or_else(|e| e.into_inner());
            (input.cursor, input.pressed_buttons.contains(&MouseButton::Left))
        };
        if !held {
            self.clear_pointer_drag();
            return;
        }
        let mut guard = self.pointer_drag.lock().unwrap_or_else(|e| e.into_inner());
        let Some(drag) = guard.as_mut() else {
            return;
        };
        let global = (
            drag.last_origin.0 + cursor.x,
            drag.last_origin.1 + cursor.y,
        );
        let (new_origin, new_size) = match &drag.mode {
            PointerDragMode::Move { grab } => ((global.0 - grab.0, global.1 - grab.1), None),
            PointerDragMode::Resize {
                direction,
                start_origin,
                start_size,
                start_pointer,
            } => {
                let dx = global.0 - start_pointer.0;
                let dy = global.1 - start_pointer.1;
                let (mut left, mut top) = *start_origin;
                let (mut right, mut bottom) =
                    (start_origin.0 + start_size.0, start_origin.1 + start_size.1);
                let west = matches!(
                    direction,
                    ResizeDirection::West
                        | ResizeDirection::NorthWest
                        | ResizeDirection::SouthWest
                );
                let east = matches!(
                    direction,
                    ResizeDirection::East
                        | ResizeDirection::NorthEast
                        | ResizeDirection::SouthEast
                );
                let north = matches!(
                    direction,
                    ResizeDirection::North
                        | ResizeDirection::NorthEast
                        | ResizeDirection::NorthWest
                );
                let south = matches!(
                    direction,
                    ResizeDirection::South
                        | ResizeDirection::SouthEast
                        | ResizeDirection::SouthWest
                );
                if west {
                    left = (start_origin.0 + dx).min(right - 1.0);
                } else if east {
                    right = (start_origin.0 + start_size.0 + dx).max(left + 1.0);
                }
                if north {
                    top = (start_origin.1 + dy).min(bottom - 1.0);
                } else if south {
                    bottom = (start_origin.1 + start_size.1 + dy).max(top + 1.0);
                }
                ((left, top), Some((right - left, bottom - top)))
            }
        };
        let nx = new_origin.0.round() as i32;
        let ny = new_origin.1.round() as i32;
        let next_size = new_size.map(|(w, h)| {
            dpi::PhysicalSize::new(
                w.round().max(1.0) as u32,
                h.round().max(1.0) as u32,
            )
        });
        let scale = drag.scale;
        drag.last_origin = (f64::from(nx), f64::from(ny));
        drop(guard);

        let next_position = dpi::PhysicalPosition::new(nx, ny);
        let mut cache = self.cache();
        let changed = cache.outer_position != next_position
            || next_size.is_some_and(|size| cache.outer_size != size);
        if !changed {
            return;
        }
        cache.outer_position = next_position;
        if let Some(size) = next_size {
            cache.outer_size = size;
        }
        drop(cache);
        self.send(WindowControl::SetBounds {
            x: Some((f64::from(next_position.x) / scale) as f32),
            y: Some((f64::from(next_position.y) / scale) as f32),
            width: next_size.map(|size| (f64::from(size.width) / scale) as f32),
            height: next_size.map(|size| (f64::from(size.height) / scale) as f32),
        });
    }

    pub(crate) fn clear_pointer_drag(&self) {
        self.pointer_drag
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
    }

    pub(crate) fn emit_window_event(&self, event: WindowEvent) {
        let _ = self.internal_tx.send(InternalEvent::WindowEvent {
            window_id: self.id,
            event,
        });
    }

    pub(crate) fn request_redraw(&self) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        if !self.redraw_pending.swap(true, Ordering::AcqRel) {
            let _ = self
                .internal_tx
                .send(InternalEvent::RedrawRequested(self.id));
        }
    }

    pub(crate) fn close_from_handle(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(shared) = self.loop_ref.upgrade() {
            shared.remove_window(self.id);
        }
        let _ = self.control_tx.send(WindowControl::Close);
    }

    fn apply_attributes_to_cache(&self, attrs: &WindowAttributes, scale: f64) {
        let mut cache = self.cache();
        cache.title = attrs.title.clone();
        if scale.is_finite() && scale > 0.0 {
            cache.scale_factor = scale;
        }
        if let Some(size) = attrs.inner_size {
            let physical = size.to_physical::<u32>(scale);
            cache.inner_size = physical;
            cache.outer_size = physical;
        }
        if let Some(position) = attrs.position {
            cache.outer_position = position.to_physical::<i32>(scale);
        }
        cache.maximized = attrs.maximized;
        cache.fullscreen = attrs.fullscreen.clone();
        cache.visible = attrs.visible;
        cache.decorations = attrs.decorations;
        cache.resizable = attrs.resizable;
        cache.enabled_buttons = attrs.enabled_buttons;
        cache.window_level = attrs.window_level;
        cache.theme = attrs.preferred_theme;
        cache.cursor = attrs.cursor.clone();
        cache.transparent = attrs.transparent;
        cache.content_protected = attrs.content_protected;
        cache.window_icon = attrs.window_icon.clone();
        cache.resize_increments = attrs
            .resize_increments
            .map(|size| size.to_physical::<u32>(scale));
    }

    pub(crate) fn apply_nsh_state(&self, state: WindowState) {
        let scale = if state.scale_factor.is_finite() && state.scale_factor > 0.0 {
            f64::from(state.scale_factor)
        } else {
            1.0
        };
        let mut events = Vec::new();
        let mut focus_ime = false;
        {
            let mut cache = self.cache();
            let old_scale = cache.scale_factor;
            if (old_scale - scale).abs() > f64::EPSILON * 4.0 {
                let width = if old_scale > 0.0 {
                    cache.inner_size.width as f64 / old_scale * scale
                } else {
                    state.content_bounds.size.width.0 as f64 * scale
                };
                let height = if old_scale > 0.0 {
                    cache.inner_size.height as f64 / old_scale * scale
                } else {
                    state.content_bounds.size.height.0 as f64 * scale
                };
                let suggested = dpi::PhysicalSize::new(
                    width.round().max(1.0) as u32,
                    height.round().max(1.0) as u32,
                );
                let slot = Arc::new(Mutex::new(suggested));
                self.pending_scale_writers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push_back((slot.clone(), suggested));
                cache.scale_factor = scale;
                cache.reported_inner = None;
                events.push(WindowEvent::ScaleFactorChanged {
                    scale_factor: scale,
                    inner_size_writer: InnerSizeWriter::new(Arc::downgrade(&slot)),
                });
            }

            let outer_width = (state.bounds.size.width.0 as f64 * scale).round();
            let outer_height = (state.bounds.size.height.0 as f64 * scale).round();
            if outer_width > 0.0 && outer_height > 0.0 {
                cache.outer_size = dpi::PhysicalSize::new(
                    outer_width.max(0.0) as u32,
                    outer_height.max(0.0) as u32,
                );
            }

            if cache.display != state.display {
                cache.display = state.display;
            }

            let previous_mode = cache.nsh_mode;
            if previous_mode != Some(state.mode) {
                match state.mode {
                    WindowMode::Maximized => {
                        cache.maximized = true;
                    }
                    WindowMode::FullScreen => {
                        if cache.fullscreen.is_none() {
                            cache.fullscreen = Some(Fullscreen::Borderless(None));
                        }
                    }
                    WindowMode::Normal => {
                        if previous_mode == Some(WindowMode::Maximized) {
                            cache.maximized = false;
                        }
                        if previous_mode == Some(WindowMode::FullScreen) {
                            cache.fullscreen = None;
                        }
                    }
                }
                cache.nsh_mode = Some(state.mode);
            }

            if cache.reported_minimized != Some(state.minimized) {
                let notify = state.minimized || cache.reported_minimized.is_some();
                cache.reported_minimized = Some(state.minimized);
                cache.minimized = state.minimized;
                if notify {
                    events.push(WindowEvent::Occluded(state.minimized));
                }
            }

            if cache.reported_focus != Some(state.focused) {
                cache.reported_focus = Some(state.focused);
                cache.focused = state.focused;
                if state.focused {
                    focus_ime = cache.ime_allowed;
                }
                events.push(WindowEvent::Focused(state.focused));
            }

            if !state.minimized {
                let content_width = (state.content_bounds.size.width.0 as f64 * scale).round();
                let content_height = (state.content_bounds.size.height.0 as f64 * scale).round();
                if content_width > 0.0 && content_height > 0.0 {
                    let inner = dpi::PhysicalSize::new(
                        content_width.max(0.0) as u32,
                        content_height.max(0.0) as u32,
                    );
                    if cache.reported_inner != Some(inner) {
                        cache.inner_size = inner;
                        cache.reported_inner = Some(inner);
                        events.push(WindowEvent::Resized(inner));
                    }
                }

                let x = (state.bounds.origin.x.0 as f64 * scale).round() as i32;
                let y = (state.bounds.origin.y.0 as f64 * scale).round() as i32;
                let position = dpi::PhysicalPosition::new(x, y);
                if cache.reported_outer_position != Some(position) {
                    cache.outer_position = position;
                    cache.reported_outer_position = Some(position);
                    events.push(WindowEvent::Moved(position));
                }
            }
        }
        for event in events {
            self.emit_window_event(event);
        }
        if focus_ime {
            self.send(WindowControl::FocusIme);
        }
    }

    pub(crate) fn take_scale_writer(
        &self,
    ) -> Option<Arc<Mutex<dpi::PhysicalSize<u32>>>> {
        self.pending_scale_writers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
            .map(|(slot, _)| slot)
    }

    pub(crate) fn finish_scale_writer(
        &self,
        slot: Arc<Mutex<dpi::PhysicalSize<u32>>>,
        initial: dpi::PhysicalSize<u32>,
        scale: f64,
    ) {
        let requested = *slot.lock().unwrap_or_else(|e| e.into_inner());
        if requested == initial {
            return;
        }
        self.cache().inner_size = requested;
        self.send(WindowControl::SetInnerSize {
            width: (requested.width as f64 / scale) as f32,
            height: (requested.height as f64 / scale) as f32,
        });
    }
}

/// Starts a native GDK toplevel move or resize on the main thread.
///
/// NSH 0.10's Linux backend ignores window origins in `set_bounds`, and its
/// `window_drag`/`window_resize` view props only act when the press itself is
/// routed. Asking the NSH-owned GTK toplevel to start the same GDK operation
/// lets a press that Winc handled become a real system move or resize.
#[cfg(target_os = "linux")]
fn begin_native_drag(
    node: nsh_core::NodeId,
    x: f32,
    y: f32,
    resize: Option<ResizeDirection>,
) {
    use nsh_platform_linux::gtk4;
    use nsh_platform_linux::gtk4::gdk;
    use nsh_platform_linux::gtk4::prelude::*;

    let Some(view) = nsh_platform_linux::native_view(node) else {
        log::warn!("winit-nsh: window drag found no view for node {node}");
        return;
    };
    let Some(window) = view.root().and_downcast::<gtk4::Window>() else {
        log::warn!("winit-nsh: window drag found no GTK window");
        return;
    };
    let Some(toplevel) = window.surface().and_downcast::<gdk::Toplevel>() else {
        log::warn!("winit-nsh: window drag found no GDK toplevel");
        return;
    };
    let Some(pointer) = gdk::Display::default()
        .and_then(|display| display.default_seat())
        .and_then(|seat| seat.pointer())
    else {
        log::warn!("winit-nsh: window drag found no pointer device");
        return;
    };
    let (ox, oy) = view
        .compute_bounds(&window)
        .map_or((0.0, 0.0), |bounds| (bounds.x(), bounds.y()));
    let (x, y) = (f64::from(x + ox), f64::from(y + oy));
    log::debug!(
        "winit-nsh: native drag resize={resize:?} window=({}, {}) offset=({ox:.1}, {oy:.1}) at=({x:.1}, {y:.1})",
        window.width(),
        window.height()
    );
    match resize {
        None => toplevel.begin_move(
            &pointer,
            gdk::BUTTON_PRIMARY as i32,
            x,
            y,
            gdk::CURRENT_TIME,
        ),
        Some(direction) => {
            let edge = match direction {
                ResizeDirection::North => gdk::SurfaceEdge::North,
                ResizeDirection::South => gdk::SurfaceEdge::South,
                ResizeDirection::East => gdk::SurfaceEdge::East,
                ResizeDirection::West => gdk::SurfaceEdge::West,
                ResizeDirection::NorthEast => gdk::SurfaceEdge::NorthEast,
                ResizeDirection::NorthWest => gdk::SurfaceEdge::NorthWest,
                ResizeDirection::SouthEast => gdk::SurfaceEdge::SouthEast,
                ResizeDirection::SouthWest => gdk::SurfaceEdge::SouthWest,
            };
            toplevel.begin_resize(
                edge,
                Some(&pointer),
                gdk::BUTTON_PRIMARY as i32,
                x,
                y,
                gdk::CURRENT_TIME,
            );
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) struct ExtraWindowJob {
    pub(crate) id: WindowId,
    pub(crate) init: WindowInit,
    pub(crate) shared: Arc<WindowShared>,
}

pub(crate) struct LoopShared {
    pub(crate) internal_tx: UnboundedSender<InternalEvent>,
    internal_rx: Mutex<Option<UnboundedReceiver<InternalEvent>>>,
    pub(crate) control_flow: Mutex<ControlFlow>,
    pub(crate) exit_requested: AtomicBool,
    windows: Mutex<HashMap<WindowId, Arc<WindowShared>>>,
    main_window: Mutex<Option<Arc<WindowShared>>>,
    main_claimed: AtomicBool,
    main_attached: AtomicBool,
    next_window_id: AtomicU64,
    #[cfg(target_os = "macos")]
    jobs_tx: UnboundedSender<ExtraWindowJob>,
    #[cfg(target_os = "macos")]
    jobs_rx: Mutex<Option<UnboundedReceiver<ExtraWindowJob>>>,
}

impl LoopShared {
    pub(crate) fn new() -> Arc<Self> {
        let (internal_tx, internal_rx) = unbounded_channel();
        #[cfg(target_os = "macos")]
        let (jobs_tx, jobs_rx) = unbounded_channel();
        Arc::new(Self {
            internal_tx,
            internal_rx: Mutex::new(Some(internal_rx)),
            control_flow: Mutex::new(ControlFlow::Wait),
            exit_requested: AtomicBool::new(false),
            windows: Mutex::new(HashMap::new()),
            main_window: Mutex::new(None),
            main_claimed: AtomicBool::new(false),
            main_attached: AtomicBool::new(false),
            next_window_id: AtomicU64::new(2),
            #[cfg(target_os = "macos")]
            jobs_tx,
            #[cfg(target_os = "macos")]
            jobs_rx: Mutex::new(Some(jobs_rx)),
        })
    }

    #[cfg(target_os = "macos")]
    fn take_jobs_rx(&self) -> Option<UnboundedReceiver<ExtraWindowJob>> {
        self.jobs_rx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub(crate) fn begin_run(&self) {
        self.exit_requested.store(false, Ordering::SeqCst);
        *self.control_flow.lock().expect("control flow lock") = ControlFlow::Wait;
    }

    fn take_internal_rx(&self) -> Option<UnboundedReceiver<InternalEvent>> {
        self.internal_rx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub(crate) fn remove_window(&self, id: WindowId) {
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        let mut main = self.main_window.lock().unwrap_or_else(|e| e.into_inner());
        if main.as_ref().is_some_and(|window| window.id == id) {
            *main = None;
        }
    }

    fn window(&self, id: WindowId) -> Option<Arc<WindowShared>> {
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
    }

    pub(crate) fn ensure_main_window(self: &Arc<Self>) -> Arc<WindowShared> {
        let mut slot = self.main_window.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(window) = slot.as_ref() {
            return window.clone();
        }
        let window = WindowShared::new(
            WindowId(1),
            Arc::downgrade(self),
            self.internal_tx.clone(),
            WindowCache::new(String::new()),
        );
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(window.id, window.clone());
        *slot = Some(window.clone());
        window
    }

    pub(crate) fn create_window(self: &Arc<Self>, attrs: WindowAttributes) -> Result<Window, crate::error::OsError> {
        let scale = crate::monitor::display_scale(None);
        let init = WindowInit::from_attributes(&attrs, scale);
        if !self.main_claimed.swap(true, Ordering::SeqCst) {
            let shared = self.ensure_main_window();
            shared.apply_attributes_to_cache(&attrs, scale);
            shared.send(WindowControl::Configure(init));
            return Ok(Window { shared });
        }
        self.create_extra_window(attrs, init, scale)
    }

    fn create_extra_window(
        self: &Arc<Self>,
        attrs: WindowAttributes,
        init: WindowInit,
        scale: f64,
    ) -> Result<Window, crate::error::OsError> {
        let id = WindowId(self.next_window_id.fetch_add(1, Ordering::SeqCst));
        let cache = WindowCache::new(attrs.title.clone());
        let shared = WindowShared::new(
            id,
            Arc::downgrade(self),
            self.internal_tx.clone(),
            cache,
        );
        // Initialize the cache with the requested attributes at the engine's
        // scale before the first NSH state report arrives.
        {
            let mut c = shared.cache();
            c.title = init.title.clone();
            if let Some(size) = init.size {
                let w = (size.width.0 * scale as f32).round().max(0.0) as u32;
                let h = (size.height.0 * scale as f32).round().max(0.0) as u32;
                c.inner_size = dpi::PhysicalSize::new(w, h);
                c.outer_size = c.inner_size;
            }
            if let Some(WindowPosition::At(position)) = init.position {
                c.outer_position = dpi::PhysicalPosition::new(
                    (position.x.0 * scale as f32).round() as i32,
                    (position.y.0 * scale as f32).round() as i32,
                );
            }
            c.scale_factor = scale;
            c.maximized = init.maximized;
            c.fullscreen = attrs.fullscreen.clone();
            c.visible = init.visible;
            c.decorations = init.decorations;
            c.resizable = init.resizable;
            c.transparent = init.transparent;
            c.enabled_buttons = init.buttons;
            c.theme = attrs.preferred_theme;
            c.cursor = attrs.cursor.clone();
            c.window_icon = attrs.window_icon;
            c.window_level = attrs.window_level;
            c.content_protected = attrs.content_protected;
            c.resize_increments = attrs
                .resize_increments
                .map(|size| size.to_physical::<u32>(scale));
        }
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, shared.clone());
        shared.send(WindowControl::Configure(init.clone()));

        #[cfg(target_os = "macos")]
        {
            let job = ExtraWindowJob {
                id,
                init,
                shared: shared.clone(),
            };
            if self.jobs_tx.send(job).is_err() {
                self.remove_window(id);
                shared.closed.store(true, Ordering::Release);
                return Err(crate::error::OsError::new(
                    "NSH could not schedule an extra window",
                ));
            }
            Ok(Window { shared })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let nsh_id = format!("winit-{}", id.0);
            if let Err(error) = open_extra_window_on_engine(nsh_id, init, shared.clone()) {
                self.remove_window(id);
                shared.closed.store(true, Ordering::Release);
                return Err(error);
            }
            Ok(Window { shared })
        }
    }
}

fn open_extra_window_on_engine(
    nsh_id: String,
    init: WindowInit,
    shared: Arc<WindowShared>,
) -> Result<(), crate::error::OsError> {
    let content_shared = shared.clone();
    let default_size = init
        .size
        .unwrap_or_else(|| NshSize::new(px(800.0), px(600.0)));
    let default_position = init.position.unwrap_or(WindowPosition::Center);
    let default_mode = if init.fullscreen {
        WindowMode::FullScreen
    } else if init.maximized {
        WindowMode::Maximized
    } else {
        WindowMode::Normal
    };
    let builder = nsh_core::element::desktop::window()
        .id(nsh_id)
        .kind(WindowKind::Normal)
        .title(init.title.clone())
        .default_size(default_size)
        .default_position(default_position)
        .default_mode(default_mode)
        .restore_bounds(false)
        .attributes(nsh_attributes_from_init(&init))
        .content(move || window_content(content_shared.clone()));
    let Some(window_ref) = nsh_core::element::desktop::open_window(builder) else {
        return Err(crate::error::OsError::new(
            "NSH could not open an extra window",
        ));
    };
    if !init.visible {
        window_ref.hide();
    }
    Ok(())
}

pub(crate) fn base_window_attributes() -> NshWindowAttributes {
    let mut attrs = NshWindowAttributes::default();
    attrs.close_on_press = Some(false);
    attrs.close_on_escape = Some(false);
    attrs.close_on_blur = Some(false);
    attrs.activate = Some(true);
    attrs
}

fn nsh_attributes_from_init(init: &WindowInit) -> NshWindowAttributes {
    let mut attrs = base_window_attributes();
    attrs.title = Some(init.title.clone());
    attrs.frame = Some(if init.decorations {
        WindowFrameStyle::Default
    } else {
        WindowFrameStyle::None
    });
    if init.fullsize_title_bar {
        // Match Winc's macOS TrafficLights placement when no NSWindow handle is available.
        let mut bar = TitleBarOptions::default();
        bar.style = TitleBarStyle::Hidden;
        bar.height = Some(px(52.0));
        bar.controls_offset = Some(point(px(20.0), px(19.0)));
        attrs.title_bar = Some(bar);
    }
    attrs.min_size = Some(init.min_size);
    attrs.max_size = Some(init.max_size);
    attrs.resizable = Some(init.resizable);
    attrs.movable = Some(true);
    attrs.minimizable = Some(init.buttons.contains(WindowButtons::MINIMIZE));
    attrs.maximizable = Some(init.buttons.contains(WindowButtons::MAXIMIZE));
    attrs.closable = Some(init.buttons.contains(WindowButtons::CLOSE));
    attrs.focusable = Some(true);
    attrs.activate = Some(init.active);
    attrs.level = Some(init.level);
    attrs.transparent = Some(init.transparent);
    attrs.capture = Some(!init.content_protected);
    attrs
}

#[test]
fn content_protection_disables_native_capture_only_when_requested() {
    let attrs = WindowAttributes::default();
    let init = WindowInit::from_attributes(&attrs, 1.0);
    assert_eq!(nsh_attributes_from_init(&init).capture, Some(true));
    let init = WindowInit::from_attributes(&attrs.with_content_protected(true), 1.0);
    assert_eq!(nsh_attributes_from_init(&init).capture, Some(false));
}

#[test]
fn fullsize_macos_content_keeps_system_controls_without_a_second_title_bar() {
    use crate::platform::macos::WindowAttributesExtMacOS;
    use nsh_core::desktop::TitleBarControls;

    let attrs = WindowAttributes::default();
    let native = nsh_attributes_from_init(&WindowInit::from_attributes(&attrs, 2.0));
    assert!(native.title_bar.is_none());

    let attrs = attrs
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true);
    let window = nsh_attributes_from_init(&WindowInit::from_attributes(&attrs, 2.0));
    assert_eq!(window.frame, Some(WindowFrameStyle::Default));
    let bar = window.title_bar.unwrap();
    assert_eq!(bar.style, TitleBarStyle::Hidden);
    assert_eq!(bar.controls, TitleBarControls::System);
    assert_eq!(bar.controls_offset, Some(point(px(20.0), px(19.0))));
}

#[cfg(test)]
fn drain_ime_events(rx: &mut UnboundedReceiver<InternalEvent>) -> Vec<crate::event::Ime> {
    let mut events = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(InternalEvent::WindowEvent {
                event: WindowEvent::Ime(ime),
                ..
            }) => events.push(ime),
            Ok(_) => {}
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => break,
        }
    }
    events
}

#[cfg(test)]
fn composition(composing: bool, text: &str) -> nsh_core::element::Composition {
    let mut composition = nsh_core::element::Composition::default();
    composition.composing = composing;
    composition.text = text.to_owned();
    composition
}

#[test]
fn ime_text_input_commits_directly_and_compositions_end_once() {
    use crate::event::Ime;

    let host = LoopShared::new();
    let shared = host.ensure_main_window();
    let mut rx = host.take_internal_rx().expect("internal receiver");
    shared.cache().ime_allowed = true;

    shared.on_ime_focus();
    assert_eq!(drain_ime_events(&mut rx), vec![Ime::Enabled]);

    shared.on_ime_text("a");
    shared.on_ime_composition(&composition(true, "ni"));
    shared.on_ime_composition(&composition(true, "nihao"));
    shared.on_ime_text("你好");
    shared.on_ime_composition(&composition(false, ""));
    shared.on_ime_composition(&composition(false, ""));
    shared.on_ime_text("");

    assert_eq!(
        drain_ime_events(&mut rx),
        vec![
            Ime::Commit("a".into()),
            Ime::Preedit("ni".into(), Some((2, 2))),
            Ime::Preedit("nihao".into(), Some((5, 5))),
            Ime::Commit("你好".into()),
            Ime::Preedit(String::new(), None),
        ]
    );
}

#[test]
fn ime_commits_during_a_multi_clause_composition_are_not_held() {
    use crate::event::Ime;

    let host = LoopShared::new();
    let shared = host.ensure_main_window();
    let mut rx = host.take_internal_rx().expect("internal receiver");
    shared.cache().ime_allowed = true;
    shared.on_ime_focus();
    rx.try_recv().expect("Enabled");

    shared.on_ime_composition(&composition(true, "a"));
    assert!(!shared.ime_forwards_keys());
    shared.on_ime_text("甲");
    assert_eq!(
        drain_ime_events(&mut rx),
        vec![
            Ime::Preedit("a".into(), Some((1, 1))),
            Ime::Commit("甲".into()),
        ]
    );
    shared.on_ime_composition(&composition(true, "b"));
    shared.on_ime_text("乙");
    shared.on_ime_composition(&composition(false, ""));
    assert!(shared.ime_forwards_keys());
    assert_eq!(
        drain_ime_events(&mut rx),
        vec![
            Ime::Preedit("b".into(), Some((1, 1))),
            Ime::Commit("乙".into()),
            Ime::Preedit(String::new(), None),
        ]
    );
}

#[test]
fn ime_cancel_clears_preedit_without_committing_and_disallowed_input_is_ignored() {
    use crate::event::Ime;

    let host = LoopShared::new();
    let shared = host.ensure_main_window();
    let mut rx = host.take_internal_rx().expect("internal receiver");
    shared.cache().ime_allowed = true;
    shared.on_ime_focus();
    rx.try_recv().expect("Enabled");

    shared.on_ime_composition(&composition(true, "zhong"));
    shared.on_ime_composition(&composition(false, ""));
    assert_eq!(
        drain_ime_events(&mut rx),
        vec![
            Ime::Preedit("zhong".into(), Some((5, 5))),
            Ime::Preedit(String::new(), None),
        ]
    );

    shared.cache().ime_allowed = false;
    shared.on_ime_text("x");
    shared.on_ime_composition(&composition(true, "x"));
    shared.on_ime_composition(&composition(false, ""));
    assert!(drain_ime_events(&mut rx).is_empty());

    shared.on_ime_blur();
    assert_eq!(drain_ime_events(&mut rx), vec![Ime::Disabled]);
}

/// The app root: declares NSH's main window and starts the event pump once.
pub fn root() -> impl IntoElement {
    let host = HOST.lock().ok().and_then(|slot| slot.clone());
    let main = host.as_ref().map(|host| host.ensure_main_window());
    if let Some(host) = &host {
        if !host.main_attached.swap(true, Ordering::SeqCst) {
            let pump = PENDING_PUMP
                .lock()
                .ok()
                .and_then(|mut slot| slot.take());
            if let Some(pump) = pump {
                pump();
            }
        }
    }
    let content_shared = main.clone();
    app_window()
        .id("main")
        .kind(WindowKind::Normal)
        .attributes(base_window_attributes())
        .content(move || match &content_shared {
            Some(shared) => window_content(shared.clone()),
            None => view().size_full().flex_1().into_element(),
        })
}

fn window_content(shared: Arc<WindowShared>) -> AnyElement {
    let window_ref = nsh_core::element::desktop::current_window();
    let painter = signal_with(Painter::new(), SignalEquals::Never);
    let cursor = signal(NshCursor::Default);
    let ime_signals = crate::ime::ImeSignals::new();
    let ime_ref = element_ref();
    #[cfg(target_os = "linux")]
    let root_ref = element_ref();
    let ime_handles = crate::ime::register_keymap(shared.clone());

    let task_shared = shared.clone();
    let task_window = window_ref.clone();
    let task_painter = painter;
    let task_cursor = cursor;
    let task_ime_signals = ime_signals;
    let task_ime_ref = ime_ref;
    nsh_core::element::spawn(async move {
        window_control_task(
            task_shared,
            task_window,
            task_painter,
            task_cursor,
            task_ime_signals,
            task_ime_ref,
        )
        .await;
    });

    #[cfg(target_os = "macos")]
    if let Some(rx) = shared.dialog_queue.take_rx() {
        nsh_core::element::spawn(crate::dialog::run(rx));
    }

    let state_shared = shared.clone();
    let state_window = window_ref.clone();
    nsh_core::element::effect(move || {
        if let Some(state) = state_window.state() {
            state_shared.apply_nsh_state(state);
        }
    });

    let close_shared = shared.clone();
    window_ref.on_close_press(move |_reason| {
        close_shared.emit_window_event(WindowEvent::CloseRequested);
    });

    let key_down = shared.clone();
    let key_up = shared.clone();
    let press_down = shared.clone();
    let mouse_up = shared.clone();
    let mouse_enter = shared.clone();
    let mouse_move = shared.clone();
    let mouse_leave = shared.clone();
    let context_menu = shared.clone();
    let aux_click = shared.clone();
    let wheel = shared.clone();
    let pinch = shared.clone();
    let touch = shared.clone();
    let file_enter = shared.clone();
    let file_leave = shared.clone();
    let file_drop = shared.clone();

    let root_view = view()
        .size_full()
        .flex_1()
        .cursor(cursor)
        .capture_keys(KeyCapture::All)
        .on_key_down(move |event: &NshKeyEvent| key_down.handle_key(event, ElementState::Pressed))
        .on_key_up(move |event: &NshKeyEvent| key_up.handle_key(event, ElementState::Released))
        .on_press_down(move |event: &PressEvent| press_down.handle_press_down(event))
        .on_mouse_up(move |event: &MouseEvent| mouse_up.handle_mouse_up(event))
        .on_mouse_enter(move |event: &MouseEvent| mouse_enter.handle_mouse_enter(event))
        .on_mouse_move(move |event: &MouseEvent| mouse_move.handle_mouse_move(event))
        .on_mouse_leave(move |event: &MouseEvent| mouse_leave.handle_mouse_leave(event))
        .on_context_menu(move |event: &ContextMenuEvent| {
            context_menu.handle_context_menu(event)
        })
        .on_aux_click(move |event: &AuxClickEvent| aux_click.handle_aux_click(event))
        .on_wheel(move |event: &WheelEvent| wheel.handle_wheel(event))
        .on_pinch(move |event: &PinchEvent| pinch.handle_pinch(event))
        .on_touch(move |event: &TouchEvent| touch.handle_touch(event))
        .on_file_drag_enter(move |event: &FileDragEvent| file_enter.handle_file_drag_enter(event))
        .on_file_drag_leave(move |_event: &()| file_leave.handle_file_drag_leave())
        .on_file_drop(move |event: &FileDropEvent| file_drop.handle_file_drop(event))
        .child(canvas(painter).size_full().flex_1())
        .child(crate::ime::overlay(
            shared.clone(),
            ime_signals,
            ime_ref,
            ime_handles,
        ));
    #[cfg(target_os = "linux")]
    let root_view = root_view.element_ref(&root_ref);
    #[cfg(target_os = "linux")]
    {
        let node_shared = shared.clone();
        nsh_core::element::spawn(async move {
            for _ in 0..120 {
                if let Some(node) = root_ref.node() {
                    node_shared.set_root_node(node);
                    break;
                }
                nsh_core::element::next_frame().await;
            }
        });
    }
    root_view.into_element()
}

fn apply_cursor(shared: &WindowShared, cursor_signal: &Signal<NshCursor>) {
    let cache = shared.cache();
    let cursor = if cache.cursor_visible {
        cursor_to_nsh(&cache.cursor)
    } else {
        NshCursor::None
    };
    drop(cache);
    cursor_signal.set(cursor);
}

fn apply_init(
    window_ref: &NshWindowRef,
    shared: &WindowShared,
    init: &WindowInit,
    cursor_signal: &Signal<NshCursor>,
) {
    window_ref.set(nsh_attributes_from_init(init));
    let mut frame = WindowFrame::default();
    if let Some(size) = init.size {
        frame.width = Some(size.width);
        frame.height = Some(size.height);
    }
    if let Some(WindowPosition::At(position)) = init.position {
        frame.x = Some(position.x);
        frame.y = Some(position.y);
    }
    if frame.x.is_some()
        || frame.y.is_some()
        || frame.width.is_some()
        || frame.height.is_some()
    {
        window_ref.set_bounds(frame);
    }
    if init.fullscreen {
        window_ref.set_mode(WindowMode::FullScreen);
    } else if init.maximized {
        window_ref.set_mode(WindowMode::Maximized);
    }
    if init.visible {
        window_ref.show();
    } else {
        window_ref.hide();
    }
    apply_cursor(shared, cursor_signal);
}

async fn window_control_task(
    shared: Arc<WindowShared>,
    window_ref: NshWindowRef,
    painter_signal: Signal<Painter>,
    cursor_signal: Signal<NshCursor>,
    ime_signals: crate::ime::ImeSignals,
    ime_ref: ElementRef,
) {
    let Some(mut rx) = shared.take_control_rx() else {
        return;
    };
    while let Some(control) = rx.recv().await {
        match control {
            WindowControl::Present(drawing) => {
                painter_signal.set(Painter::from(drawing));
            }
            WindowControl::Configure(init) => {
                apply_init(&window_ref, &shared, &init, &cursor_signal);
            }
            WindowControl::SetTitle(title) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.title = Some(title);
                window_ref.set(attrs);
            }
            WindowControl::SetVisible(visible) => {
                if visible {
                    window_ref.show();
                } else {
                    window_ref.hide();
                }
            }
            WindowControl::SetInnerSize { width, height } => {
                let frame = WindowFrame {
                    width: Some(px(width)),
                    height: Some(px(height)),
                    ..WindowFrame::default()
                };
                window_ref.set_bounds(frame);
            }
            WindowControl::SetPosition { x, y } => {
                let frame = WindowFrame {
                    x: Some(px(x)),
                    y: Some(px(y)),
                    ..WindowFrame::default()
                };
                window_ref.set_bounds(frame);
            }
            WindowControl::SetBounds {
                x,
                y,
                width,
                height,
            } => {
                let frame = WindowFrame {
                    x: x.map(px),
                    y: y.map(px),
                    width: width.map(px),
                    height: height.map(px),
                    ..WindowFrame::default()
                };
                window_ref.set_bounds(frame);
            }
            WindowControl::SetMinSize(size) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.min_size = Some(size);
                window_ref.set(attrs);
            }
            WindowControl::SetMaxSize(size) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.max_size = Some(size);
                window_ref.set(attrs);
            }
            WindowControl::SetResizable(resizable) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.resizable = Some(resizable);
                window_ref.set(attrs);
            }
            WindowControl::SetDecorations(decorations) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.frame = Some(if decorations {
                    WindowFrameStyle::Default
                } else {
                    WindowFrameStyle::None
                });
                window_ref.set(attrs);
            }
            WindowControl::SetTransparent(transparent) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.transparent = Some(transparent);
                window_ref.set(attrs);
            }
            WindowControl::SetMaximized(maximized) => {
                if maximized {
                    window_ref.set_mode(WindowMode::Maximized);
                } else if shared.cache().fullscreen.is_some() {
                    window_ref.set_mode(WindowMode::FullScreen);
                } else {
                    window_ref.set_mode(WindowMode::Normal);
                }
            }
            WindowControl::SetMinimized(minimized) => {
                if minimized {
                    window_ref.minimize();
                } else if window_ref.state().is_some_and(|state| state.minimized) {
                    window_ref.restore();
                }
            }
            WindowControl::SetFullscreen(fullscreen) => {
                if fullscreen {
                    window_ref.set_mode(WindowMode::FullScreen);
                } else if shared.cache().maximized {
                    window_ref.set_mode(WindowMode::Maximized);
                } else {
                    window_ref.set_mode(WindowMode::Normal);
                }
            }
            WindowControl::SetWindowLevel(level) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.level = Some(level);
                window_ref.set(attrs);
            }
            WindowControl::SetContentProtected(protected) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.capture = Some(!protected);
                window_ref.set(attrs);
            }
            WindowControl::SetEnabledButtons(buttons) => {
                let mut attrs = NshWindowAttributes::default();
                attrs.minimizable = Some(buttons.contains(WindowButtons::MINIMIZE));
                attrs.maximizable = Some(buttons.contains(WindowButtons::MAXIMIZE));
                attrs.closable = Some(buttons.contains(WindowButtons::CLOSE));
                window_ref.set(attrs);
            }
            WindowControl::SetCursor | WindowControl::SetCursorVisible => {
                apply_cursor(&shared, &cursor_signal);
            }
            WindowControl::Focus => {
                window_ref.focus();
            }
            WindowControl::SetImeAllowed(allowed) => {
                shared.reset_ime_composition();
                if allowed {
                    crate::ime::focus_overlay(&ime_ref, &shared);
                } else {
                    ime_ref.blur();
                }
            }
            WindowControl::SetImeCursorArea {
                x,
                y,
                width,
                height,
            } => {
                ime_signals.set_area(x, y, width, height);
            }
            WindowControl::FocusIme => {
                if !shared.ime_focused() {
                    shared.reset_ime_composition();
                    crate::ime::focus_overlay(&ime_ref, &shared);
                }
            }
            WindowControl::RequestAttention { critical } => {
                window_ref.request_attention(critical);
            }
            WindowControl::Close => {
                window_ref.close();
                break;
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn spawn_pump<A, T>(
    app: SendAppPtr<A>,
    shared: Arc<LoopShared>,
    user_rx: UnboundedReceiver<T>,
) where
    A: ApplicationHandler<T> + 'static,
    T: Send + 'static,
{
    nsh_core::element::spawn(async move {
        if let Some(internal_rx) = shared.take_internal_rx() {
            {
                // SAFETY: see `SendAppPtr`; the main thread stays blocked in
                // NSH's loop until this future has finished its borrow of the
                // handler and called `desktop::quit` below.
                let app_ref = unsafe { &mut *app.0 };
                pump(app_ref, shared.clone(), internal_rx, user_rx).await;
            }
        }
        // The handler borrow has ended; let the main thread return from
        // `EventLoop::run_app`.
        nsh_core::element::desktop::quit();
    });
}

#[cfg(not(target_os = "macos"))]
async fn pump<A, T>(
    app: &mut A,
    shared: Arc<LoopShared>,
    mut internal_rx: UnboundedReceiver<InternalEvent>,
    mut user_rx: UnboundedReceiver<T>,
) where
    A: ApplicationHandler<T> + 'static,
    T: Send + 'static,
{
    let active = ActiveEventLoop::new(shared.clone());
    let mut pending_internal: Option<InternalEvent> = None;
    let mut pending_user: Option<T> = None;
    let mut user_open = true;

    app.new_events(&active, StartCause::Init);
    app.resumed(&active);

    loop {
        if shared.exit_requested.load(Ordering::SeqCst) {
            break;
        }

        let mut drew_frame = false;
        loop {
            if shared.exit_requested.load(Ordering::SeqCst) {
                break;
            }
            if let Some(event) = pending_user.take() {
                app.user_event(&active, event);
                continue;
            }
            let internal = pending_internal.take().or_else(|| internal_rx.try_recv().ok());
            let had_internal = internal.is_some();
            if let Some(event) = internal {
                if matches!(event, InternalEvent::RedrawRequested(_)) {
                    if drew_frame {
                        // NSH presents between engine turns. A zero timer stays in this poll.
                        nsh_core::element::timer(Duration::from_millis(1)).await;
                    }
                    drew_frame = true;
                }
                dispatch_internal(event, app, &active, &shared);
                if active.exiting() {
                    break;
                }
            }
            match user_rx.try_recv() {
                Ok(event) => {
                    app.user_event(&active, event);
                    continue;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => user_open = false,
            }
            if !had_internal {
                break;
            }
        }

        if shared.exit_requested.load(Ordering::SeqCst) {
            break;
        }
        app.about_to_wait(&active);
        if shared.exit_requested.load(Ordering::SeqCst) {
            break;
        }

        let flow = active.control_flow();
        if let Some(cause) = wait_for_events(
            &mut internal_rx,
            &mut user_rx,
            &mut user_open,
            &mut pending_internal,
            &mut pending_user,
            flow,
        )
        .await
        {
            app.new_events(&active, cause);
        } else {
            break;
        }
    }

    app.exiting(&active);
}

#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn continuous_redraw_allows_presentation_and_user_events() {
    use crate::event::{DeviceId, MouseScrollDelta, TouchPhase};

    struct Animation {
        windows: [Arc<WindowShared>; 2],
        frames: std::rc::Rc<std::cell::Cell<usize>>,
        input_at: Option<usize>,
        wheel_at: Option<usize>,
    }

    impl ApplicationHandler for Animation {
        fn resumed(&mut self, _: &ActiveEventLoop) {
            self.windows[0].request_redraw();
            self.windows[0].emit_window_event(WindowEvent::MouseWheel {
                device_id: DeviceId::dummy(),
                delta: MouseScrollDelta::LineDelta(0.0, -1.0),
                phase: TouchPhase::Moved,
            });
        }

        fn window_event(&mut self, active: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            if matches!(event, WindowEvent::MouseWheel { .. }) {
                self.wheel_at = Some(self.frames.get());
            }
            if matches!(event, WindowEvent::RedrawRequested) {
                self.frames.set(self.frames.get() + 1);
                if self.frames.get() == 4 {
                    active.exit();
                } else {
                    self.windows[self.frames.get() % 2].request_redraw();
                }
            }
        }

        fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
            self.input_at = Some(self.frames.get());
        }
    }

    let shared = LoopShared::new();
    let internal = shared.take_internal_rx().unwrap();
    let (tx, rx) = unbounded_channel();
    tx.send(()).unwrap();
    let frames = std::rc::Rc::new(std::cell::Cell::new(0));
    let other = WindowShared::new(
        WindowId(2),
        Arc::downgrade(&shared),
        shared.internal_tx.clone(),
        WindowCache::new(String::new()),
    );
    shared.windows.lock().unwrap().insert(other.id, other.clone());
    let mut app = Animation {
        windows: [shared.ensure_main_window(), other],
        frames: frames.clone(),
        input_at: None,
        wheel_at: None,
    };
    let (_, first_yield) = tokio::join!(biased; pump(&mut app, shared, internal, rx), async {
        frames.get()
    });
    assert_eq!(first_yield, 1);
    assert_eq!(app.input_at, Some(1));
    assert_eq!(app.wheel_at, Some(1));
    assert_eq!(frames.get(), 4);
}

#[cfg(not(target_os = "macos"))]
fn dispatch_internal<A, T>(
    event: InternalEvent,
    app: &mut A,
    active: &ActiveEventLoop,
    shared: &Arc<LoopShared>,
) where
    A: ApplicationHandler<T>,
    T: 'static,
{
    match event {
        InternalEvent::WindowEvent { window_id, event } => {
            let scale_change = match &event {
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => Some(*scale_factor),
                _ => None,
            };
            app.window_event(active, window_id, event);
            if let Some(scale) = scale_change {
                finish_scale_factor_change(shared, window_id, scale);
            }
        }
        InternalEvent::RedrawRequested(window_id) => {
            let Some(window) = shared.window(window_id) else {
                return;
            };
            if window.redraw_pending.swap(false, Ordering::AcqRel) {
                app.window_event(active, window_id, WindowEvent::RedrawRequested);
            }
        }
    }
}

fn finish_scale_factor_change(shared: &Arc<LoopShared>, window_id: WindowId, scale: f64) {
    if let Some(window) = shared.window(window_id) {
        let initial = window
            .pending_scale_writers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .front()
            .map(|(_, initial)| *initial);
        if let Some(initial) = initial {
            if let Some(slot) = window.take_scale_writer() {
                window.finish_scale_writer(slot, initial, scale);
            }
        }
    }
}

async fn wait_for_events<T>(
    internal_rx: &mut UnboundedReceiver<InternalEvent>,
    user_rx: &mut UnboundedReceiver<T>,
    user_open: &mut bool,
    pending_internal: &mut Option<InternalEvent>,
    pending_user: &mut Option<T>,
    flow: ControlFlow,
) -> Option<StartCause>
where
    T: Send + 'static,
{
    match flow {
        ControlFlow::Poll => {
            nsh_core::element::timer(Duration::ZERO).await;
            Some(StartCause::Poll)
        }
        ControlFlow::Wait => {
            let start = Instant::now();
            loop {
                let mut woke = false;
                tokio::select! {
                    maybe = internal_rx.recv() => {
                        if let Some(event) = maybe {
                            *pending_internal = Some(event);
                            woke = true;
                        }
                    }
                    maybe = user_rx.recv(), if *user_open => {
                        match maybe {
                            Some(event) => {
                                *pending_user = Some(event);
                                woke = true;
                            }
                            None => {
                                *user_open = false;
                            }
                        }
                    }
                }
                if woke {
                    return Some(StartCause::WaitCancelled {
                        start,
                        requested_resume: None,
                    });
                }
            }
        }
        ControlFlow::WaitUntil(until) => {
            let start = Instant::now();
            if Instant::now() >= until {
                return Some(StartCause::ResumeTimeReached {
                    start,
                    requested_resume: until,
                });
            }
            loop {
                let mut woke = false;
                let mut timed_out = false;
                {
                    let mut timer = Box::pin(nsh_core::element::timer_until(until));
                    tokio::select! {
                        maybe = internal_rx.recv() => {
                            if let Some(event) = maybe {
                                *pending_internal = Some(event);
                                woke = true;
                            }
                        }
                        maybe = user_rx.recv(), if *user_open => {
                            match maybe {
                                Some(event) => {
                                    *pending_user = Some(event);
                                    woke = true;
                                }
                                None => {
                                    *user_open = false;
                                }
                            }
                        }
                        _ = timer.as_mut() => {
                            timed_out = true;
                        }
                    }
                }
                if woke {
                    return Some(StartCause::WaitCancelled {
                        start,
                        requested_resume: Some(until),
                    });
                }
                if timed_out || Instant::now() >= until {
                    return Some(StartCause::ResumeTimeReached {
                        start,
                        requested_resume: until,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
fn drain_window_events(rx: &mut UnboundedReceiver<InternalEvent>) -> Vec<WindowEvent> {
    let mut events = Vec::new();
    while let Ok(InternalEvent::WindowEvent { event, .. }) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[test]
fn file_drop_events_emit_each_local_item_in_order_and_skip_other_urls() {
    let host = LoopShared::new();
    let shared = host.ensure_main_window();
    let mut rx = host.take_internal_rx().expect("internal receiver");
    let (uris, expected): (Vec<String>, Vec<std::path::PathBuf>) = if cfg!(windows) {
        (
            vec![
                "file:///C:/Users/%E4%B8%AD%E6%96%87%20dir/%E6%96%87%E4%BB%B6.txt".to_owned(),
                "https://example.com/file".to_owned(),
                "file://server/share/a.txt".to_owned(),
                "file:///C:/Users/folder".to_owned(),
                "file:///C:/Users/second%20file.md".to_owned(),
                "file:///C:/bad%2".to_owned(),
            ],
            vec![
                std::path::PathBuf::from(r"C:\Users\中文 dir\文件.txt"),
                std::path::PathBuf::from(r"C:\Users\folder"),
                std::path::PathBuf::from(r"C:\Users\second file.md"),
            ],
        )
    } else {
        (
            vec![
                "file:///tmp/%E4%B8%AD%E6%96%87%20dir/%E6%96%87%E4%BB%B6.txt".to_owned(),
                "https://example.com/file".to_owned(),
                "file://server/share/a.txt".to_owned(),
                "file:///tmp/folder".to_owned(),
                "file:///tmp/second%20file.md".to_owned(),
                "file:///tmp/bad%2".to_owned(),
            ],
            vec![
                std::path::PathBuf::from("/tmp/中文 dir/文件.txt"),
                std::path::PathBuf::from("/tmp/folder"),
                std::path::PathBuf::from("/tmp/second file.md"),
            ],
        )
    };

    let mut drag = FileDragEvent::default();
    drag.uris = uris.clone();
    shared.handle_file_drag_enter(&drag);
    assert_eq!(
        drain_window_events(&mut rx),
        expected
            .iter()
            .cloned()
            .map(WindowEvent::HoveredFile)
            .collect::<Vec<_>>()
    );

    let mut drop = FileDropEvent::default();
    drop.uris = uris;
    shared.handle_file_drop(&drop);
    assert_eq!(
        drain_window_events(&mut rx),
        expected
            .iter()
            .cloned()
            .map(WindowEvent::DroppedFile)
            .collect::<Vec<_>>()
    );
}
