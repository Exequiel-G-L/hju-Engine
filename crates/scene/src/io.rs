//! Lectura y escritura de archivos de escena (JSON).

use std::fmt;
use std::fs;
use std::path::Path;

use hju_core::scene::{SceneData, SceneError};

/// Errores al leer o escribir un archivo de escena.
#[derive(Debug)]
pub enum SceneFileError {
    /// No se pudo leer o escribir el archivo.
    Io { path: String, reason: String },
    /// El contenido no es una escena válida.
    Scene { path: String, error: SceneError },
}

impl fmt::Display for SceneFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneFileError::Io { path, reason } => {
                write!(f, "no se pudo acceder a '{path}': {reason}")
            }
            SceneFileError::Scene { path, error } => write!(f, "'{path}': {error}"),
        }
    }
}

impl std::error::Error for SceneFileError {}

/// Lee una escena (o un prefab) desde un archivo JSON.
pub fn read_scene(ruta: impl AsRef<Path>) -> Result<SceneData, SceneFileError> {
    let ruta = ruta.as_ref();
    let nombre = ruta.display().to_string();
    let texto = fs::read_to_string(ruta).map_err(|e| SceneFileError::Io {
        path: nombre.clone(),
        reason: e.to_string(),
    })?;
    SceneData::from_json(&texto).map_err(|error| SceneFileError::Scene { path: nombre, error })
}

/// Guarda una escena (o un prefab) en un archivo JSON.
pub fn write_scene(ruta: impl AsRef<Path>, datos: &SceneData) -> Result<(), SceneFileError> {
    let ruta = ruta.as_ref();
    let nombre = ruta.display().to_string();
    let texto = datos.to_json().map_err(|error| SceneFileError::Scene {
        path: nombre.clone(),
        error,
    })?;
    fs::write(ruta, texto).map_err(|e| SceneFileError::Io {
        path: nombre,
        reason: e.to_string(),
    })
}
