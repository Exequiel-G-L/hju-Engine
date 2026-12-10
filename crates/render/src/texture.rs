//! Identificador de textura y modo de filtrado.

/// Identificador de una textura creada con `Renderer::create_texture_rgba`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub(crate) u32);

/// Cómo se muestrea la textura al escalarla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureFilter {
    /// Píxeles nítidos (pixel art).
    Nearest,
    /// Suavizado.
    Linear,
}
