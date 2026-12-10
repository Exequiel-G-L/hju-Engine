//! Material simple: color base, textura opcional y brillo especular.
//!
//! Los materiales se crean una vez con `Renderer::create_material` y se usan por
//! `MaterialId` (igual que las texturas y las mallas).

use crate::color::Color;
use crate::texture::TextureId;

/// Identificador de un material creado con `Renderer::create_material`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaterialId(pub(crate) u32);

/// Descripción de un material.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    /// Color base (se multiplica por la textura si hay una).
    pub color: Color,
    /// Textura opcional (creada con `Renderer::create_texture_rgba`).
    pub texture: Option<TextureId>,
    /// Fuerza del brillo especular: 0 = mate, 1 = muy brillante.
    pub specular: f32,
    /// Dureza del brillo: más alto = punto de brillo más pequeño y fino.
    pub shininess: f32,
}

impl Material {
    /// Material mate de un solo color.
    pub fn new(color: Color) -> Self {
        Self {
            color,
            ..Self::default()
        }
    }

    /// Devuelve una copia con textura.
    pub fn with_texture(mut self, texture: TextureId) -> Self {
        self.texture = Some(texture);
        self
    }

    /// Devuelve una copia con otro brillo especular.
    pub fn with_specular(mut self, specular: f32, shininess: f32) -> Self {
        self.specular = specular;
        self.shininess = shininess;
        self
    }
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            texture: None,
            specular: 0.3,
            shininess: 32.0,
        }
    }
}

/// Datos del material tal como viajan a la GPU (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct UniformeMaterial {
    pub color: [f32; 4],
    /// x = specular, y = shininess, z y w sin uso.
    pub params: [f32; 4],
}

impl UniformeMaterial {
    pub fn desde(material: &Material) -> Self {
        Self {
            color: material.color.to_array(),
            params: [material.specular.max(0.0), material.shininess, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_uniforme_mide_32_bytes() {
        assert_eq!(std::mem::size_of::<UniformeMaterial>(), 32);
    }

    #[test]
    fn el_material_por_defecto_es_blanco_y_sin_textura() {
        let m = Material::default();
        assert_eq!(m.color, Color::WHITE);
        assert!(m.texture.is_none());
    }

    #[test]
    fn el_uniforme_copia_color_y_brillo() {
        let m = Material::new(Color::rgb(1.0, 0.0, 0.5)).with_specular(0.8, 64.0);
        let u = UniformeMaterial::desde(&m);
        assert_eq!(u.color, [1.0, 0.0, 0.5, 1.0]);
        assert_eq!(u.params, [0.8, 64.0, 0.0, 0.0]);
    }
}
