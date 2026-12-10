//! Núcleo del motor H J U Engine: bucle de tiempo (fijo y variable), ECS, componentes base, jerarquía,
//! registro de componentes y escenas (guardar y cargar el mundo).

pub mod components;
pub mod ecs;
pub mod game_object;
pub mod hierarchy;
pub mod registry;
pub mod scene;
pub mod time;

/// Reexportamos glam para que el resto de crates use la misma versión de matemáticas.
pub use glam;

/// Importa esto para tener lo más usado a mano: `use hju_core::prelude::*;`
pub mod prelude {
    pub use crate::components::{
        Active, Camera, Light, LightKind, Name, Tag, Transform, Transform2D,
    };
    pub use crate::ecs::{Entity, Schedule, World};
    pub use crate::game_object::GameObject;
    pub use crate::hierarchy::{
        Children, GlobalTransform, HierarchyError, Parent, TransformPropagator,
    };
    pub use crate::registry::ComponentRegistry;
    pub use crate::scene::{EntityData, LoadReport, SceneData, SceneError};
    pub use crate::time::{Clock, Time};
    pub use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
}
