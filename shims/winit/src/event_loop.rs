//! The winit 0.30 event loop API, backed by NSH's desktop loop.
//!
//! `EventLoop::run_app` starts NSH on the calling thread through the starter
//! registered by [`crate::nsh::start`]. NSH's root then spawns one pump task on
//! the engine thread; the pump owns the `ApplicationHandler` events, windows
//! and timers. User events and window events travel through tokio channels.

use std::error;
use std::fmt;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use raw_window_handle::{HandleError, HasDisplayHandle};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::application::ApplicationHandler;
use crate::error::{EventLoopError, NotSupportedError, OsError};
use crate::event::Event;
use crate::monitor::MonitorHandle;
use crate::nsh::LoopShared;
use crate::window::{
    CustomCursor, CustomCursorSource, Window, WindowAttributes, WindowId,
};

/// A unique identifier of an async request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AsyncRequestSerial {
    serial: usize,
}

/// The event loop of one application.
pub struct EventLoop<T: 'static> {
    pub(crate) shared: Arc<LoopShared>,
    user_tx: UnboundedSender<T>,
    user_rx: Option<UnboundedReceiver<T>>,
    _marker: PhantomData<*mut ()>,
}

impl<T: 'static> fmt::Debug for EventLoop<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad("EventLoop { .. }")
    }
}

/// A view of the event loop while it is running.
pub struct ActiveEventLoop {
    pub(crate) shared: Arc<LoopShared>,
    _marker: PhantomData<*mut ()>,
}

impl fmt::Debug for ActiveEventLoop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad("ActiveEventLoop { .. }")
    }
}

impl ActiveEventLoop {
    pub(crate) fn new(shared: Arc<LoopShared>) -> Self {
        Self {
            shared,
            _marker: PhantomData,
        }
    }

    pub fn create_window(&self, window_attributes: WindowAttributes) -> Result<Window, OsError> {
        self.shared.create_window(window_attributes)
    }

    pub fn create_custom_cursor(&self, custom_cursor: CustomCursorSource) -> CustomCursor {
        custom_cursor.into_cursor()
    }

    pub fn available_monitors(&self) -> impl Iterator<Item = MonitorHandle> {
        crate::monitor::all_monitors().into_iter()
    }

    pub fn primary_monitor(&self) -> Option<MonitorHandle> {
        crate::monitor::primary_monitor()
    }

    pub fn listen_device_events(&self, allowed: DeviceEvents) {
        log::debug!("winit-nsh: listen_device_events({allowed:?}) is a no-op");
    }

    pub fn system_theme(&self) -> Option<crate::window::Theme> {
        None
    }

    pub fn set_control_flow(&self, control_flow: ControlFlow) {
        *self.shared.control_flow.lock().expect("control flow lock") = control_flow;
    }

    pub fn control_flow(&self) -> ControlFlow {
        *self.shared.control_flow.lock().expect("control flow lock")
    }

    pub fn exit(&self) {
        self.shared.exit_requested.store(true, Ordering::SeqCst);
    }

    pub fn exiting(&self) -> bool {
        self.shared.exit_requested.load(Ordering::SeqCst)
    }

    pub fn owned_display_handle(&self) -> OwnedDisplayHandle {
        OwnedDisplayHandle
    }
}

impl HasDisplayHandle for ActiveEventLoop {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// Options for building an event loop.
pub struct EventLoopBuilder<T: 'static> {
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Default for EventLoopBuilder<T> {
    fn default() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl EventLoopBuilder<()> {
    #[deprecated = "use `EventLoop::builder` instead"]
    pub fn new() -> Self {
        EventLoop::builder()
    }
}

static EVENT_LOOP_CREATED: AtomicBool = AtomicBool::new(false);

impl<T: 'static> EventLoopBuilder<T> {
    pub fn build(&mut self) -> Result<EventLoop<T>, EventLoopError> {
        if EVENT_LOOP_CREATED.swap(true, Ordering::Relaxed) {
            return Err(EventLoopError::RecreationAttempt);
        }
        let shared = LoopShared::new();
        crate::nsh::install_host(shared.clone());
        let (user_tx, user_rx) = unbounded_channel();
        Ok(EventLoop {
            shared,
            user_tx,
            user_rx: Some(user_rx),
            _marker: PhantomData,
        })
    }
}

/// How the event loop should wait for the next batch of events.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ControlFlow {
    Poll,
    #[default]
    Wait,
    WaitUntil(Instant),
}

impl ControlFlow {
    pub fn wait_duration(timeout: Duration) -> Self {
        match Instant::now().checked_add(timeout) {
            Some(instant) => Self::WaitUntil(instant),
            None => Self::Wait,
        }
    }
}

/// Whether device events are delivered.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub enum DeviceEvents {
    Always,
    #[default]
    WhenFocused,
    Never,
}

/// A proxy that wakes the event loop with user events.
pub struct EventLoopProxy<T: 'static> {
    tx: UnboundedSender<T>,
}

impl<T: 'static> Clone for EventLoopProxy<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
        }
    }
}

impl<T: 'static> fmt::Debug for EventLoopProxy<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad("EventLoopProxy { .. }")
    }
}

// The sender side of a tokio channel can be shared between threads when the
// sent payload is Send; the engine thread awaits the receiver.
unsafe impl<T: Send + 'static> Send for EventLoopProxy<T> {}
unsafe impl<T: Send + 'static> Sync for EventLoopProxy<T> {}

impl<T: 'static> EventLoopProxy<T> {
    pub fn send_event(&self, event: T) -> Result<(), EventLoopClosed<T>> {
        self.tx.send(event).map_err(|error| EventLoopClosed(error.0))
    }
}

/// Returned by [`EventLoopProxy::send_event`] after the event loop ended.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct EventLoopClosed<T>(pub T);

impl<T> fmt::Display for EventLoopClosed<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Tried to wake up a closed `EventLoop`")
    }
}

impl<T: fmt::Debug> error::Error for EventLoopClosed<T> {}

/// A persistent handle to the platform display.
#[derive(Clone, Default)]
pub struct OwnedDisplayHandle;

impl fmt::Debug for OwnedDisplayHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OwnedDisplayHandle").finish_non_exhaustive()
    }
}

impl HasDisplayHandle for OwnedDisplayHandle {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl EventLoop<()> {
    pub fn new() -> Result<EventLoop<()>, EventLoopError> {
        Self::builder().build()
    }

    pub fn builder() -> EventLoopBuilder<()> {
        Self::with_user_event()
    }
}

impl<T: 'static> EventLoop<T> {
    pub fn with_user_event() -> EventLoopBuilder<T> {
        EventLoopBuilder::default()
    }

    #[deprecated = "use `EventLoop::run_app` instead"]
    pub fn run<F>(self, event_handler: F) -> Result<(), EventLoopError>
    where
        F: FnMut(Event<T>, &ActiveEventLoop) + 'static,
        T: Send + 'static,
    {
        struct ClosureApp<T: 'static, F> {
            f: F,
            _marker: PhantomData<T>,
        }
        impl<T: 'static, F: FnMut(Event<T>, &ActiveEventLoop)> ApplicationHandler<T>
            for ClosureApp<T, F>
        {
            fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: crate::event::StartCause) {
                (self.f)(Event::NewEvents(cause), event_loop);
            }

            fn resumed(&mut self, event_loop: &ActiveEventLoop) {
                (self.f)(Event::Resumed, event_loop);
            }

            fn user_event(&mut self, event_loop: &ActiveEventLoop, event: T) {
                (self.f)(Event::UserEvent(event), event_loop);
            }

            fn window_event(
                &mut self,
                event_loop: &ActiveEventLoop,
                window_id: WindowId,
                event: crate::event::WindowEvent,
            ) {
                (self.f)(
                    Event::WindowEvent { window_id, event },
                    event_loop,
                );
            }

            fn device_event(
                &mut self,
                event_loop: &ActiveEventLoop,
                device_id: crate::event::DeviceId,
                event: crate::event::DeviceEvent,
            ) {
                (self.f)(
                    Event::DeviceEvent { device_id, event },
                    event_loop,
                );
            }

            fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
                (self.f)(Event::AboutToWait, event_loop);
            }

            fn suspended(&mut self, event_loop: &ActiveEventLoop) {
                (self.f)(Event::Suspended, event_loop);
            }

            fn exiting(&mut self, event_loop: &ActiveEventLoop) {
                (self.f)(Event::LoopExiting, event_loop);
            }

            fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
                (self.f)(Event::MemoryWarning, event_loop);
            }
        }
        let mut app = ClosureApp::<T, F> {
            f: event_handler,
            _marker: PhantomData,
        };
        self.run_app(&mut app)
    }

    pub fn run_app<A: ApplicationHandler<T> + 'static>(
        mut self,
        app: &mut A,
    ) -> Result<(), EventLoopError>
    where
        T: Send + 'static,
    {
        let starter = crate::nsh::take_starter()
            .ok_or_else(|| EventLoopError::NotSupported(NotSupportedError::new()))?;
        let user_rx = self
            .user_rx
            .take()
            .ok_or(EventLoopError::RecreationAttempt)?;
        let shared = self.shared.clone();
        shared.begin_run();
        #[cfg(target_os = "macos")]
        {
            let generation = crate::nsh::install_main_handler::<A, T>(app as *mut A, shared.clone());
            let pump_shared = shared.clone();
            crate::nsh::install_pump(Box::new(move || {
                crate::nsh::spawn_pump_on_main::<A, T>(pump_shared, user_rx, generation);
            }));
            starter();
            crate::nsh::invalidate_main_handler(generation);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let app_ptr = crate::nsh::SendAppPtr::new(app as *mut A);
            let pump_shared = shared.clone();
            crate::nsh::install_pump(Box::new(move || {
                crate::nsh::spawn_pump(app_ptr, pump_shared, user_rx);
            }));
            starter();
        }
        crate::nsh::finish_run();
        Ok(())
    }

    pub fn create_proxy(&self) -> EventLoopProxy<T> {
        EventLoopProxy {
            tx: self.user_tx.clone(),
        }
    }

    pub fn owned_display_handle(&self) -> OwnedDisplayHandle {
        OwnedDisplayHandle
    }

    pub fn listen_device_events(&self, allowed: DeviceEvents) {
        log::debug!("winit-nsh: listen_device_events({allowed:?}) is a no-op");
    }

    pub fn set_control_flow(&self, control_flow: ControlFlow) {
        *self.shared.control_flow.lock().expect("control flow lock") = control_flow;
    }

    #[deprecated = "use `ActiveEventLoop::create_window` instead"]
    pub fn create_window(&self, window_attributes: WindowAttributes) -> Result<Window, OsError> {
        self.shared.create_window(window_attributes)
    }

    pub fn create_custom_cursor(&self, custom_cursor: CustomCursorSource) -> CustomCursor {
        custom_cursor.into_cursor()
    }
}

impl<T: 'static> HasDisplayHandle for EventLoop<T> {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}
