//! Componente `MeshRenderer`: qué malla y qué material dibujar.
//! Dónde dibujarlo lo dice el `Transform` de la misma entidad.

use crate::material::MaterialId;
use crate::mesh::MeshId;

/// Une una malla con un material. Se añade a una entidad que tenga `Transform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshRenderer {
    pub mesh: MeshId,
    pub material: MaterialId,
}

impl MeshRenderer {
    pub fn new(mesh: MeshId, material: MaterialId) -> Self {
        Self { mesh, material }
    }
}
