//! Componente `SpriteRenderer`: qué dibujar. Dónde dibujarlo lo dice el `Transform2D` de la entidad.

use hju_core::glam::Vec2;

use crate::color::Color;
use crate::texture::TextureId;

#[derive(Clone, Copy, Debug)]
pub struct SpriteRenderer {
    pub texture: TextureId,
    /// Tamaño en unidades de mundo (se multiplica por `Transform2D::scale`).
    pub size: Vec2,
    /// Tinte que multiplica al color de la textura.
    pub color: Color,
    /// Región de la textura: [u, v, ancho, alto] en coordenadas normalizadas (v=0 es arriba).
    pub uv_rect: [f32; 4],
    /// Capa de dibujo en [-100, 100]. Mayor = se dibuja encima.
    pub z: f32,
}

impl SpriteRenderer {
    pub fn new(texture: TextureId, size: Vec2) -> Self {
        Self {
            texture,
            size,
            color: Color::WHITE,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            z: 0.0,
        }
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn with_z(mut self, z: f32) -> Self {
        self.z = z;
        self
    }

    pub fn with_uv_rect(mut self, uv_rect: [f32; 4]) -> Self {
        self.uv_rect = uv_rect;
        self
    }
}
