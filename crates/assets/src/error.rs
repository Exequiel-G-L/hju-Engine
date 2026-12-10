//! Errores de carga de assets.

use std::fmt;

/// Qué puede salir mal al cargar un asset.
#[derive(Debug)]
pub enum AssetError {
    /// No se pudo abrir o leer el archivo.
    File { path: String, reason: String },
    /// El archivo existe pero no es una imagen válida.
    Image { path: String, reason: String },
    /// El archivo existe pero no es un glTF válido.
    Gltf { path: String, reason: String },
    /// El glTF es válido pero no contiene ninguna malla de triángulos.
    EmptyModel { path: String },
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::File { path, reason } => {
                write!(f, "no se pudo abrir '{path}': {reason}")
            }
            AssetError::Image { path, reason } => {
                write!(f, "imagen no válida en '{path}': {reason}")
            }
            AssetError::Gltf { path, reason } => {
                write!(f, "glTF no válido en '{path}': {reason}")
            }
            AssetError::EmptyModel { path } => {
                write!(f, "'{path}' no contiene mallas de triángulos")
            }
        }
    }
}

impl std::error::Error for AssetError {}
