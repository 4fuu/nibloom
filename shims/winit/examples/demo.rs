//! Small demo of the winit-on-NSH shim.
//!
//! Run under Xvfb:
//! `cargo run -p winit --example demo`

use nsh_core::prelude::*;
use nsh_core::Color as NshColor;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

#[component]
fn DemoRoot() -> impl IntoElement {
    winit::nsh::root()
}

#[derive(Default)]
struct Demo {
    window: Option<Window>,
    cursor: Option<PhysicalPosition<f64>>,
    last_key: String,
    last_mouse: String,
    last_ime: String,
}

impl ApplicationHandler for Demo {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let monitors: Vec<_> = event_loop.available_monitors().collect();
        println!(
            "monitors: {} primary: {:?}",
            monitors.len(),
            event_loop.primary_monitor().map(|monitor| (
                monitor.name(),
                monitor.size(),
                monitor.position(),
                monitor.scale_factor()
            ))
        );
        let attributes = Window::default_attributes()
            .with_title("winit on NSH demo")
            .with_inner_size(LogicalSize::new(900.0, 600.0))
            .with_min_inner_size(LogicalSize::new(400.0, 300.0));
        match event_loop.create_window(attributes) {
            Ok(window) => {
                println!("window created: {:?}", window.id());
                println!(
                    "window monitor: {:?}",
                    window
                        .current_monitor()
                        .map(|monitor| (monitor.name(), monitor.size()))
                );
                self.last_key = "none yet".to_owned();
                self.last_mouse = "none yet".to_owned();
                self.last_ime = "none yet".to_owned();
                window.set_ime_allowed(true);
                window.set_ime_cursor_area(
                    LogicalPosition::new(72.0, 280.0),
                    LogicalSize::new(300.0, 24.0),
                );
                window.request_redraw();
                self.window = Some(window);
            }
            Err(error) => {
                eprintln!("create_window failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                println!("close requested");
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(size) => {
                println!("resized: {}x{}", size.width, size.height);
                self.request_redraw();
            }
            WindowEvent::Moved(position) => {
                println!("moved: ({}, {})", position.x, position.y);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                println!("scale factor: {scale_factor}");
            }
            WindowEvent::Focused(focused) => println!("focused: {focused}"),
            WindowEvent::Occluded(occluded) => println!("occluded: {occluded}"),
            WindowEvent::ModifiersChanged(modifiers) => {
                println!("modifiers: {:?}", modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } => {
                println!(
                    "key {:?}: logical={:?} physical={:?} text={:?} repeat={}",
                    event.state, event.logical_key, event.physical_key, event.text, event.repeat
                );
                self.last_key = format!("{:?} {:?}", event.state, event.logical_key);
                if event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Escape)
                {
                    println!("Escape pressed, exiting");
                    event_loop.exit();
                }
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                println!("cursor: ({:.1}, {:.1})", position.x, position.y);
                self.cursor = Some(position);
                self.last_mouse = format!("move ({:.0}, {:.0})", position.x, position.y);
                self.request_redraw();
            }
            WindowEvent::CursorEntered { .. } => println!("cursor entered"),
            WindowEvent::CursorLeft { .. } => {
                println!("cursor left");
                self.last_mouse = "left".to_owned();
                self.request_redraw();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                println!("mouse {state:?} {button:?}");
                self.last_mouse = format!("{state:?} {button:?}");
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                println!("wheel {delta:?}");
                self.last_mouse = format!("wheel {delta:?}");
                self.request_redraw();
            }
            WindowEvent::Ime(ime) => {
                println!("ime: {ime:?}");
                self.last_ime = format!("{ime:?}");
                self.request_redraw();
            }
            other => println!("event: {other:?}"),
        }
    }
}

impl Demo {
    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn draw(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let scale = window.scale_factor();
        let size = window.inner_size();
        let width = (f64::from(size.width) / scale) as f32;
        let height = (f64::from(size.height) / scale) as f32;
        if width < 2.0 || height < 2.0 {
            return;
        }
        let info = format!("window: {width:.0} x {height:.0} points, scale {scale:.2}");
        let key = format!("last key: {}", self.last_key);
        let mouse = format!("last mouse: {}", self.last_mouse);
        let ime = format!("ime: {}", self.last_ime);
        let mut painter = Painter::new()
            .fill_color(NshColor::rgba(18, 22, 30, 255))
            .fill_rect(px(0.0), px(0.0), px(width), px(height))
            .fill_color(NshColor::rgba(50, 105, 190, 255))
            .fill_rect(px(36.0), px(36.0), px(width - 72.0), px(height - 72.0))
            .fill_color(NshColor::rgba(24, 30, 42, 255))
            .fill_rect(px(40.0), px(40.0), px(width - 80.0), px(height - 80.0))
            .font("600 26px sans-serif")
            .fill_color(NshColor::rgba(240, 246, 255, 255))
            .fill_text("winit on NSH", px(72.0), px(92.0))
            .font("16px sans-serif")
            .fill_color(NshColor::rgba(170, 190, 220, 255))
            .fill_text(
                "Press Esc to close. Type keys and move/click the mouse.",
                px(72.0),
                px(128.0),
            )
            .fill_color(NshColor::rgba(205, 220, 240, 255))
            .fill_text(&info, px(72.0), px(170.0))
            .fill_text(&key, px(72.0), px(200.0))
            .fill_text(&mouse, px(72.0), px(230.0))
            .fill_text(&ime, px(72.0), px(260.0))
            .fill_text(
                "Type text (IME commits), keys, controls; Esc closes.",
                px(72.0),
                px(300.0),
            );
        if let Some(position) = self.cursor {
            let x = (position.x / scale) as f32;
            let y = (position.y / scale) as f32;
            painter = painter
                .fill_color(NshColor::rgba(255, 205, 80, 255))
                .fill_rect(px(x - 6.0), px(y - 6.0), px(12.0), px(12.0));
        }
        window.present_painter(painter);
    }
}

fn assert_send_sync<T: Send + Sync>() {}

fn main() {
    assert_send_sync::<Window>();
    assert_send_sync::<winit::event_loop::EventLoopProxy<()>>();
    let starter = Box::new(|| {
        #[cfg(target_os = "linux")]
        use nsh_platform_linux as platform;
        #[cfg(target_os = "macos")]
        use nsh_platform_macos as platform;
        #[cfg(target_os = "windows")]
        use nsh_platform_windows as platform;
        let options = platform::AppOptions {
            title: "winit on NSH demo".to_owned(),
            size: (900, 600),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "dev.nibloom.app.winit-demo".to_owned(),
            ..Default::default()
        };
        let _ = platform::run_app(
            platform::AppSource::Rust(platform::Root::of::<DemoRoot>()),
            options,
        );
    });
    winit::nsh::start(starter, || {
        let mut builder = EventLoop::<()>::with_user_event();
        let event_loop = match builder.build() {
            Ok(event_loop) => event_loop,
            Err(error) => {
                eprintln!("event loop failed: {error}");
                std::process::exit(1);
            }
        };
        let mut demo = Demo::default();
        if let Err(error) = event_loop.run_app(&mut demo) {
            eprintln!("event loop error: {error}");
            std::process::exit(1);
        }
    });
}
