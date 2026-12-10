//! Componentes "de datos" que hacen guardables los recursos de dibujo.
//!
//! `MeshRenderer` y `SpriteRenderer` guardan identificadores de la GPU que solo valen durante una
//! ejecución, así que no se pueden guardar en un archivo. Para eso existen estos componentes
//! gemelos, que describen el recurso con datos (una forma, una ruta de archivo, un color):
//!
//! - `MeshRendererAsset` describe qué malla y qué material dibujar.
//! - `SpriteAsset` describe un sprite.
//!
//! Después de cargar una escena, `AssetResolver::resolve` crea los recursos en la GPU y añade
//! los componentes reales (`MeshRenderer`, `SpriteRenderer`) a cada entidad. Es la misma idea que en Unity:
//! el archivo guarda REFERENCIAS a recursos, no los recursos en sí.
//! Las rutas son relativas a la carpeta de la escena.

use serde::{Deserialize, Serialize};

fn blanco() -> [f32; 4] {
    [1.0; 4]
}
fn uno_2() -> [f32; 2] {
    [1.0; 2]
}
fn segmentos_defecto() -> u32 {
    32
}
fn anillos_defecto() -> u32 {
    16
}
fn specular_defecto() -> f32 {
    0.3
}
fn brillo_defecto() -> f32 {
    32.0
}

/// De dónde sale la malla.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MeshRef {
    /// Cubo centrado en el origen. `side` es la longitud de la arista.
    Cube { side: f32 },
    /// Plano horizontal (en XZ) centrado en el origen.
    Plane { width: f32, depth: f32 },
    Sphere {
        radius: f32,
        #[serde(default = "segmentos_defecto")]
        segments: u32,
        #[serde(default = "anillos_defecto")]
        rings: u32,
    },
    /// Una parte de un modelo glTF. `part` es el número de malla dentro del modelo (empieza en 0).
    /// El modelo se coloca tal como viene en el archivo: usa el `Transform` para moverlo o escalarlo.
    Gltf {
        path: String,
        #[serde(default)]
        part: usize,
    },
}

/// Cómo se ve la superficie.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialRef {
    /// Color base RGBA (0 a 1). En una malla glTF se multiplica por el color del propio modelo.
    pub color: [f32; 4],
    /// Ruta de la textura (PNG o JPEG), si tiene.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    /// Fuerza del brillo especular (0 = mate).
    pub specular: f32,
    /// Dureza del brillo: más alto = punto de brillo más pequeño.
    pub shininess: f32,
}

impl Default for MaterialRef {
    fn default() -> Self {
        Self {
            color: blanco(),
            texture: None,
            specular: specular_defecto(),
            shininess: brillo_defecto(),
        }
    }
}

impl MaterialRef {
    /// Material mate de un color liso.
    pub fn color(r: f32, g: f32, b: f32) -> Self {
        Self {
            color: [r, g, b, 1.0],
            ..Self::default()
        }
    }

    pub fn with_texture(mut self, ruta: &str) -> Self {
        self.texture = Some(ruta.to_string());
        self
    }

    pub fn with_specular(mut self, specular: f32, shininess: f32) -> Self {
        self.specular = specular;
        self.shininess = shininess;
        self
    }
}

/// Qué malla y qué material dibuja la entidad (versión guardable de `MeshRenderer`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshRendererAsset {
    pub mesh: MeshRef,
    #[serde(default)]
    pub material: MaterialRef,
}

impl MeshRendererAsset {
    pub fn new(mesh: MeshRef, material: MaterialRef) -> Self {
        Self { mesh, material }
    }
}

/// Un sprite 2D (versión guardable de `SpriteRenderer`). Sin textura es un rectángulo del color indicado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpriteAsset {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    /// Tamaño en unidades de mundo.
    pub size: [f32; 2],
    pub color: [f32; 4],
    /// Capa de dibujo en [-100, 100]. Mayor = se dibuja encima.
    pub z: f32,
}

impl Default for SpriteAsset {
    fn default() -> Self {
        Self {
            texture: None,
            size: uno_2(),
            color: blanco(),
            z: 0.0,
        }
    }
}
