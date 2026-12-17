mod achievements;
mod atlas;
mod epochs;
mod block;
mod hud;
mod items;
mod magic;
mod mesh;
mod mobs;
mod net;
mod npcs;
mod mods;
mod packfs;
mod noise;
mod player;
mod quests;
mod render;
mod shaders;
mod shaderpacks;
mod sound;
mod stream;
mod villagers;
mod world;

use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
#[allow(unused_imports)]
use winit::event::MouseButton as _;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowAttributes, WindowId};

use render::Renderer;

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    last: Instant,
    acc_time: f32,
}

impl App {
    fn new() -> Self {
        Self {
            window: None,
            renderer: None,
            last: Instant::now(),
            acc_time: 0.0,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("MainCraftRust")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_min_inner_size(LogicalSize::new(640.0, 360.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let renderer = pollster::block_on(Renderer::new(window.clone())).expect("init renderer");
        self.window = Some(window.clone());
        self.renderer = Some(renderer);
        self.last = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(renderer) = self.renderer.as_mut() else { return };
        let Some(window) = self.window.clone() else { return };
        match event {
            WindowEvent::CloseRequested => {
                renderer.on_exit();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => renderer.resize(size.width, size.height),
            WindowEvent::ScaleFactorChanged { .. } => {
                let s = window.inner_size();
                renderer.resize(s.width, s.height);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Some(text) = event.text.as_ref() {
                        renderer.on_text(text);
                    }
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    renderer.on_key(code, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                renderer.on_cursor_moved(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                renderer.on_mouse_button(button, state == ElementState::Pressed);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                renderer.on_scroll(d);
            }
            WindowEvent::Focused(false) => {
                renderer.on_focus(false);
            }
            WindowEvent::Focused(true) => {
                renderer.on_focus(true);
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last).as_secs_f32().min(0.1);
                self.last = now;
                self.acc_time += dt;
                renderer.frame(dt);
                window.request_redraw();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        if let Some(renderer) = self.renderer.as_mut() {
            if let DeviceEvent::MouseMotion { delta } = event {
                renderer.on_mouse_motion(delta.0 as f32, delta.1 as f32);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

fn main() {
    crate::mods::init();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    let _ = event_loop.run_app(&mut app);
}
