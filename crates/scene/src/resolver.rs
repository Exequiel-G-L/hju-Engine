//! `AssetResolver`: convierte las descripciones guardadas (`MeshRendererAsset`, `SpriteAsset`)
//! en recursos reales de la GPU y añade a las entidades los componentes que el renderer usa.
//!
//! Guarda una caché: la misma malla, material o textura se crea UNA sola vez aunque la usen
//! cien entidades o se recargue la escena varias veces.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hju_assets::{load_gltf, Assets};
use hju_core::ecs::{Entity, World};
use hju_core::glam::Vec2;
use hju_render::{
    Color, Material, MaterialId, MeshData, MeshId, MeshRenderer, Renderer, SpriteRenderer, TextureFilter,
    TextureId,
};

use crate::refs::{MaterialRef, MeshRef, MeshRendererAsset, SpriteAsset};

/// Una entidad cuyo recurso no se pudo crear.
#[derive(Debug)]
pub struct ResolveError {
    pub entity: Entity,
    pub message: String,
}

/// Resultado de `resolve`.
#[derive(Debug, Default)]
pub struct ResolveReport {
    /// Cuántas entidades recibieron un `MeshRenderer`.
    pub meshes: usize,
    /// Cuántas entidades recibieron un `SpriteRenderer`.
    pub sprites: usize,
    /// Las que fallaron (ruta que no existe, parte de glTF inexistente...). El resto sí se resolvió.
    pub errors: Vec<ResolveError>,
}

/// Crea y recuerda los recursos de GPU que piden las escenas.
#[derive(Default)]
pub struct AssetResolver {
    texturas: Assets,
    mallas: HashMap<String, MeshId>,
    modelos: HashMap<PathBuf, Vec<(MeshId, [f32; 4])>>,
    materiales: HashMap<String, MaterialId>,
    blanca: Option<TextureId>,
}

impl AssetResolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resuelve todas las entidades que tengan `MeshRendererAsset` (y aún no `MeshRenderer`) o
    /// `SpriteAsset` (y aún no `SpriteRenderer`). Las rutas se leen respecto a `carpeta_base`.
    ///
    /// Llámalo después de cargar o instanciar una escena (no hace falta cada fotograma).
    /// Si cambias el `MeshRendererAsset` de una entidad que ya fue resuelta, quítale el
    /// `MeshRenderer` (`mundo.remove::<MeshRenderer>(e)`) y vuelve a llamar.
    pub fn resolve(
        &mut self,
        mundo: &mut World,
        renderer: &mut Renderer,
        carpeta_base: &Path,
    ) -> ResolveReport {
        let mut informe = ResolveReport::default();

        let mut mallas: Vec<(Entity, MeshRendererAsset)> = Vec::new();
        let mut sprites: Vec<(Entity, SpriteAsset)> = Vec::new();
        {
            let lectura: &World = mundo;
            lectura.each::<MeshRendererAsset>(|e, datos| {
                if !lectura.has::<MeshRenderer>(e) {
                    mallas.push((e, datos.clone()));
                }
            });
            lectura.each::<SpriteAsset>(|e, datos| {
                if !lectura.has::<SpriteRenderer>(e) {
                    sprites.push((e, datos.clone()));
                }
            });
        }

        for (entidad, datos) in mallas {
            match self.resolver_malla(&datos, renderer, carpeta_base) {
                Ok((malla, material)) => {
                    mundo.insert(entidad, MeshRenderer::new(malla, material));
                    informe.meshes += 1;
                }
                Err(mensaje) => informe.errors.push(ResolveError {
                    entity: entidad,
                    message: mensaje,
                }),
            }
        }
        for (entidad, datos) in sprites {
            match self.resolver_sprite(&datos, renderer, carpeta_base) {
                Ok(sprite) => {
                    mundo.insert(entidad, sprite);
                    informe.sprites += 1;
                }
                Err(mensaje) => informe.errors.push(ResolveError {
                    entity: entidad,
                    message: mensaje,
                }),
            }
        }
        informe
    }

    fn resolver_malla(
        &mut self,
        datos: &MeshRendererAsset,
        renderer: &mut Renderer,
        carpeta_base: &Path,
    ) -> Result<(MeshId, MaterialId), String> {
        let (malla, color_modelo) = self.malla(&datos.mesh, renderer, carpeta_base)?;
        let material = self.material(&datos.material, color_modelo, renderer, carpeta_base)?;
        Ok((malla, material))
    }

    /// Devuelve la malla y el color propio del modelo (blanco en las formas básicas).
    fn malla(
        &mut self,
        referencia: &MeshRef,
        renderer: &mut Renderer,
        carpeta_base: &Path,
    ) -> Result<(MeshId, [f32; 4]), String> {
        if let Some(datos) = primitiva(referencia) {
            let clave = serde_json::to_string(referencia).map_err(|e| e.to_string())?;
            let id = match self.mallas.get(&clave) {
                Some(&id) => id,
                None => {
                    let id = renderer.create_mesh(&datos);
                    self.mallas.insert(clave, id);
                    id
                }
            };
            return Ok((id, [1.0; 4]));
        }

        match referencia {
            MeshRef::Gltf { path, part } => {
                let ruta = carpeta_base.join(path);
                if !self.modelos.contains_key(&ruta) {
                    let modelo = load_gltf(&ruta).map_err(|e| e.to_string())?;
                    let partes = modelo
                        .meshes
                        .iter()
                        .map(|m| (renderer.create_mesh(&m.data), m.base_color))
                        .collect();
                    self.modelos.insert(ruta.clone(), partes);
                }
                let partes = &self.modelos[&ruta];
                partes.get(*part).copied().ok_or_else(|| {
                    format!(
                        "el modelo '{path}' no tiene la parte {part} (tiene {})",
                        partes.len()
                    )
                })
            }
            _ => Err("tipo de malla no soportado".to_string()),
        }
    }

    fn material(
        &mut self,
        referencia: &MaterialRef,
        color_modelo: [f32; 4],
        renderer: &mut Renderer,
        carpeta_base: &Path,
    ) -> Result<MaterialId, String> {
        let clave = format!(
            "{}|{:?}",
            serde_json::to_string(referencia).map_err(|e| e.to_string())?,
            color_modelo
        );
        if let Some(&id) = self.materiales.get(&clave) {
            return Ok(id);
        }

        let [r, g, b, a] = multiplicar_colores(referencia.color, color_modelo);
        let mut material =
            Material::new(Color::rgba(r, g, b, a)).with_specular(referencia.specular, referencia.shininess);
        if let Some(ruta) = &referencia.texture {
            let textura = self
                .texturas
                .texture(renderer, carpeta_base.join(ruta), TextureFilter::Linear)
                .map_err(|e| e.to_string())?;
            material = material.with_texture(textura);
        }
        let id = renderer.create_material(&material);
        self.materiales.insert(clave, id);
        Ok(id)
    }

    fn resolver_sprite(
        &mut self,
        datos: &SpriteAsset,
        renderer: &mut Renderer,
        carpeta_base: &Path,
    ) -> Result<SpriteRenderer, String> {
        let textura = match &datos.texture {
            Some(ruta) => self
                .texturas
                .texture(renderer, carpeta_base.join(ruta), TextureFilter::Linear)
                .map_err(|e| e.to_string())?,
            // Sin textura: un píxel blanco que el color del sprite tiñe.
            None => *self.blanca.get_or_insert_with(|| {
                renderer.create_texture_rgba(1, 1, &[255, 255, 255, 255], TextureFilter::Nearest)
            }),
        };
        let [r, g, b, a] = datos.color;
        Ok(SpriteRenderer::new(textura, Vec2::from_array(datos.size))
            .with_color(Color::rgba(r, g, b, a))
            .with_z(datos.z))
    }
}

/// Datos de malla para las formas básicas (`None` si la referencia es un archivo glTF).
pub(crate) fn primitiva(referencia: &MeshRef) -> Option<MeshData> {
    match referencia {
        MeshRef::Cube { side } => Some(MeshData::cube(*side)),
        MeshRef::Plane { width, depth } => Some(MeshData::plane(*width, *depth)),
        MeshRef::Sphere {
            radius,
            segments,
            rings,
        } => Some(MeshData::sphere(*radius, *segments, *rings)),
        MeshRef::Gltf { .. } => None,
    }
}

/// Multiplica dos colores canal por canal (para teñir el color de un modelo glTF).
pub(crate) fn multiplicar_colores(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}
