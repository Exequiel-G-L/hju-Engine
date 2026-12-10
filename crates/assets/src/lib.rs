//! Carga de assets de H J U Engine: imágenes PNG/JPEG y modelos glTF 2.0.
//!
//! - Imágenes: `load_image`, `load_image_bytes` y `load_texture` (la sube a la GPU).
//! - Modelos: `load_gltf` y `load_gltf_bytes`; después `GltfModel::upload` crea las mallas
//!   y materiales en el renderer.
//! - `Assets`: guarda las texturas ya cargadas para no cargar dos veces el mismo archivo.

mod error;
mod imagen;
mod modelo;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hju_render::{Renderer, TextureFilter, TextureId};

pub use error::AssetError;
pub use imagen::{load_image, load_image_bytes, load_texture, ImageRgba};
pub use modelo::{load_gltf, load_gltf_bytes, GltfMesh, GltfModel};

/// Caché de texturas por ruta de archivo.
#[derive(Default)]
pub struct Assets {
    texturas: HashMap<PathBuf, TextureId>,
}

impl Assets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Devuelve la textura de un archivo, cargándola solo la primera vez.
    /// (El filtro que se use la primera vez es el que queda para ese archivo.)
    pub fn texture(
        &mut self,
        renderer: &mut Renderer,
        ruta: impl AsRef<Path>,
        filtro: TextureFilter,
    ) -> Result<TextureId, AssetError> {
        let ruta = ruta.as_ref();
        if let Some(&id) = self.texturas.get(ruta) {
            return Ok(id);
        }
        let id = load_texture(renderer, ruta, filtro)?;
        self.texturas.insert(ruta.to_path_buf(), id);
        Ok(id)
    }

    /// Cuántas texturas distintas hay en la caché.
    pub fn texture_count(&self) -> usize {
        self.texturas.len()
    }
}
