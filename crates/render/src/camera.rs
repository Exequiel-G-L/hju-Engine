//! Cámara 2D ortográfica. 1 unidad de mundo = 1 píxel físico cuando `zoom` = 1.
//! El origen está en el centro de la pantalla, X hacia la derecha e Y hacia arriba.

use hju_core::glam::{Mat4, Vec2};

#[derive(Clone, Copy, Debug)]
pub struct Camera2D {
    pub position: Vec2,
    /// Rotación en radianes (antihoraria).
    pub rotation: f32,
    /// Zoom: 2.0 = todo se ve el doble de grande.
    pub zoom: f32,
}

impl Camera2D {
    pub fn new() -> Self {
        Self {
            position: Vec2::ZERO,
            rotation: 0.0,
            zoom: 1.0,
        }
    }

    /// Matriz proyección * vista para un viewport dado (en píxeles).
    /// El rango visible en Z es [-100, 100].
    pub fn view_proj(&self, viewport: Vec2) -> Mat4 {
        let mitad = viewport * 0.5 / self.zoom;
        let proyeccion =
            Mat4::orthographic_rh(-mitad.x, mitad.x, -mitad.y, mitad.y, -100.0, 100.0);
        let vista = Mat4::from_rotation_z(-self.rotation)
            * Mat4::from_translation((-self.position).extend(0.0));
        proyeccion * vista
    }

    /// Convierte una posición de pantalla (píxeles, origen arriba-izquierda) a coordenadas de mundo.
    pub fn screen_to_world(&self, pantalla: Vec2, viewport: Vec2) -> Vec2 {
        let ndc = Vec2::new(
            pantalla.x / viewport.x * 2.0 - 1.0,
            1.0 - pantalla.y / viewport.y * 2.0,
        );
        self.view_proj(viewport)
            .inverse()
            .transform_point3(ndc.extend(0.0))
            .truncate()
    }
}

impl Default for Camera2D {
    fn default() -> Self {
        Self::new()
    }
}
