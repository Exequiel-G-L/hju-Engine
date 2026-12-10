//! Estado de teclado y mouse. Se actualiza con los eventos de winit y se limpia al final
//! de cada fotograma. Los HashSet se reservan al crearse, así que no asignan en el bucle.

use std::collections::HashSet;

use hju_core::glam::Vec2;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::KeyCode;

pub struct Input {
    teclas_abajo: HashSet<KeyCode>,
    teclas_pulsadas: HashSet<KeyCode>,
    teclas_soltadas: HashSet<KeyCode>,
    botones_abajo: HashSet<MouseButton>,
    botones_pulsados: HashSet<MouseButton>,
    botones_soltados: HashSet<MouseButton>,
    cursor: Vec2,
    /// Movimiento acumulado del mouse en este fotograma (sin límites de pantalla).
    delta_mouse: Vec2,
    rueda: f32,
}

impl Input {
    pub fn new() -> Self {
        Self {
            teclas_abajo: HashSet::with_capacity(64),
            teclas_pulsadas: HashSet::with_capacity(64),
            teclas_soltadas: HashSet::with_capacity(64),
            botones_abajo: HashSet::with_capacity(8),
            botones_pulsados: HashSet::with_capacity(8),
            botones_soltados: HashSet::with_capacity(8),
            cursor: Vec2::ZERO,
            delta_mouse: Vec2::ZERO,
            rueda: 0.0,
        }
    }

    // ------------------------------------------------------------- Consultas

    /// La tecla está mantenida pulsada.
    pub fn key_down(&self, tecla: KeyCode) -> bool {
        self.teclas_abajo.contains(&tecla)
    }

    /// La tecla se pulsó en este fotograma.
    pub fn key_pressed(&self, tecla: KeyCode) -> bool {
        self.teclas_pulsadas.contains(&tecla)
    }

    /// La tecla se soltó en este fotograma.
    pub fn key_released(&self, tecla: KeyCode) -> bool {
        self.teclas_soltadas.contains(&tecla)
    }

    pub fn mouse_down(&self, boton: MouseButton) -> bool {
        self.botones_abajo.contains(&boton)
    }

    pub fn mouse_pressed(&self, boton: MouseButton) -> bool {
        self.botones_pulsados.contains(&boton)
    }

    pub fn mouse_released(&self, boton: MouseButton) -> bool {
        self.botones_soltados.contains(&boton)
    }

    /// Posición del cursor en píxeles físicos, con el origen en la esquina superior izquierda.
    pub fn mouse_position(&self) -> Vec2 {
        self.cursor
    }

    /// Cuánto se movió el mouse en este fotograma, en píxeles (X a la derecha, Y hacia abajo).
    /// Viene del mouse "en crudo", así que sigue funcionando aunque el cursor esté capturado
    /// o pegado al borde de la ventana. Úsalo para mirar con la cámara.
    pub fn mouse_delta(&self) -> Vec2 {
        self.delta_mouse
    }

    /// Desplazamiento de la rueda en este fotograma (positivo = hacia arriba).
    pub fn scroll(&self) -> f32 {
        self.rueda
    }

    // ----------------------------------------------- Uso interno (desde app.rs)

    pub(crate) fn on_key(&mut self, tecla: KeyCode, estado: ElementState) {
        match estado {
            ElementState::Pressed => {
                // `insert` devuelve false si ya estaba: así ignoramos la repetición automática.
                if self.teclas_abajo.insert(tecla) {
                    self.teclas_pulsadas.insert(tecla);
                }
            }
            ElementState::Released => {
                if self.teclas_abajo.remove(&tecla) {
                    self.teclas_soltadas.insert(tecla);
                }
            }
        }
    }

    pub(crate) fn on_mouse_button(&mut self, boton: MouseButton, estado: ElementState) {
        match estado {
            ElementState::Pressed => {
                if self.botones_abajo.insert(boton) {
                    self.botones_pulsados.insert(boton);
                }
            }
            ElementState::Released => {
                if self.botones_abajo.remove(&boton) {
                    self.botones_soltados.insert(boton);
                }
            }
        }
    }

    pub(crate) fn on_cursor(&mut self, x: f32, y: f32) {
        self.cursor = Vec2::new(x, y);
    }

    pub(crate) fn on_mouse_motion(&mut self, dx: f32, dy: f32) {
        self.delta_mouse += Vec2::new(dx, dy);
    }

    pub(crate) fn on_scroll(&mut self, delta: MouseScrollDelta) {
        match delta {
            MouseScrollDelta::LineDelta(_, y) => self.rueda += y,
            MouseScrollDelta::PixelDelta(p) => self.rueda += p.y as f32 / 120.0,
        }
    }

    /// Al perder el foco soltamos todo para no dejar teclas "pegadas".
    pub(crate) fn clear(&mut self) {
        self.teclas_abajo.clear();
        self.teclas_pulsadas.clear();
        self.teclas_soltadas.clear();
        self.botones_abajo.clear();
        self.botones_pulsados.clear();
        self.botones_soltados.clear();
        self.rueda = 0.0;
        self.delta_mouse = Vec2::ZERO;
    }

    /// Borra los eventos de "este fotograma". Se llama al final de cada fotograma.
    pub(crate) fn end_frame(&mut self) {
        self.teclas_pulsadas.clear();
        self.teclas_soltadas.clear();
        self.botones_pulsados.clear();
        self.botones_soltados.clear();
        self.rueda = 0.0;
        self.delta_mouse = Vec2::ZERO;
    }
}

impl Default for Input {
    fn default() -> Self {
        Self::new()
    }
}
