//! Bucle principal: crea la ventana, traduce eventos de winit a `Input`
//! y llama a tu `App` (init, fixed_update, update, render, resized).

use std::error::Error;
use std::sync::Arc;

use hju_core::time::{Clock, Time};
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, Event, KeyEvent, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowBuilder};

use crate::input::Input;

/// Opciones de la ventana y del reloj.
pub struct WindowConfig {
    pub title: String,
    /// Tamaño inicial en píxeles lógicos.
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
    /// Pasos de lógica fija por segundo.
    pub fixed_hz: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "H J U Engine".to_string(),
            width: 1280,
            height: 720,
            resizable: true,
            fixed_hz: 60,
        }
    }
}

/// Lo que recibe tu juego en cada llamada.
pub struct Context<'a> {
    /// Ventana (en `Arc` para poder dársela a wgpu).
    pub window: &'a Arc<Window>,
    pub input: &'a Input,
    pub time: Time,
    salir: bool,
}

impl<'a> Context<'a> {
    fn new(window: &'a Arc<Window>, input: &'a Input, time: Time) -> Self {
        Self {
            window,
            input,
            time,
            salir: false,
        }
    }

    /// Pide cerrar el juego al terminar este fotograma.
    pub fn request_exit(&mut self) {
        self.salir = true;
    }

    /// Captura o libera el cursor (para mirar con el mouse en un juego 3D).
    ///
    /// - `true`: oculta el cursor y lo mantiene dentro de la ventana. Lee el movimiento
    ///   con `ctx.input.mouse_delta()`.
    /// - `false`: lo vuelve a mostrar y lo libera.
    ///
    /// Cada sistema operativo admite un modo de captura distinto (Windows y Linux/X11:
    /// "confinado"; macOS y Wayland: "bloqueado"), así que probamos ambos. Si ninguno
    /// funciona, el cursor al menos queda oculto.
    pub fn set_cursor_captured(&self, capturar: bool) {
        if capturar {
            let _ = self
                .window
                .set_cursor_grab(CursorGrabMode::Confined)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Locked));
            self.window.set_cursor_visible(false);
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
            self.window.set_cursor_visible(true);
        }
    }

    /// Tamaño de la ventana en píxeles físicos.
    pub fn size(&self) -> (u32, u32) {
        let s = self.window.inner_size();
        (s.width, s.height)
    }
}

/// Implementa este trait para tu juego.
pub trait App {
    /// Una vez, con la ventana ya creada (aquí se crea el renderer).
    fn init(&mut self, ctx: &mut Context);

    /// Cero o más veces por fotograma, a paso fijo (`ctx.time.fixed_delta_time`).
    fn fixed_update(&mut self, _ctx: &mut Context) {}

    /// Una vez por fotograma, con delta variable (`ctx.time.delta_time`).
    fn update(&mut self, ctx: &mut Context);

    /// Una vez por fotograma, después de `update`.
    fn render(&mut self, ctx: &mut Context);

    /// La ventana cambió de tamaño (píxeles físicos).
    fn resized(&mut self, _ctx: &mut Context, _ancho: u32, _alto: u32) {}
}

/// Crea la ventana y ejecuta el bucle principal hasta que se cierre.
pub fn run<A: App + 'static>(config: WindowConfig, mut app: A) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    // Poll: el bucle corre continuamente (lo que queremos en un juego).
    event_loop.set_control_flow(ControlFlow::Poll);

    let window = Arc::new(
        WindowBuilder::new()
            .with_title(config.title.clone())
            .with_inner_size(LogicalSize::new(config.width as f64, config.height as f64))
            .with_resizable(config.resizable)
            .build(&event_loop)?,
    );

    let mut input = Input::new();
    let mut clock = Clock::new(config.fixed_hz);

    {
        let mut ctx = Context::new(&window, &input, clock.time());
        app.init(&mut ctx);
    }

    event_loop.run(move |evento, elwt| match evento {
        Event::WindowEvent {
            window_id,
            event: evento_ventana,
        } if window_id == window.id() => match evento_ventana {
            WindowEvent::CloseRequested => elwt.exit(),

            WindowEvent::Resized(tam) => {
                let mut ctx = Context::new(&window, &input, clock.time());
                app.resized(&mut ctx, tam.width, tam.height);
            }

            WindowEvent::Focused(false) => input.clear(),

            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(tecla),
                        state,
                        ..
                    },
                ..
            } => input.on_key(tecla, state),

            WindowEvent::MouseInput { state, button, .. } => input.on_mouse_button(button, state),

            WindowEvent::CursorMoved { position, .. } => {
                input.on_cursor(position.x as f32, position.y as f32)
            }

            WindowEvent::MouseWheel { delta, .. } => input.on_scroll(delta),

            WindowEvent::RedrawRequested => {
                clock.tick();

                let tam = window.inner_size();
                let minimizada = tam.width == 0 || tam.height == 0;
                let mut salir = false;

                if !minimizada {
                    let mut ctx = Context::new(&window, &input, clock.time());
                    while clock.consume_fixed_step() {
                        app.fixed_update(&mut ctx);
                    }
                    ctx.time = clock.time();
                    app.update(&mut ctx);
                    app.render(&mut ctx);
                    salir = ctx.salir;
                }

                input.end_frame();
                if salir {
                    elwt.exit();
                }
            }

            _ => {}
        },

        // Movimiento "en crudo" del mouse (no depende de la posición del cursor).
        Event::DeviceEvent {
            event: DeviceEvent::MouseMotion { delta },
            ..
        } => input.on_mouse_motion(delta.0 as f32, delta.1 as f32),

        // Cuando no quedan eventos pendientes, pedimos dibujar el siguiente fotograma.
        Event::AboutToWait => window.request_redraw(),

        _ => {}
    })?;

    Ok(())
}
