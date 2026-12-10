//! ECS propio: entidades con generación, componentes en sparse sets (datos contiguos),
//! sistemas como closures y recursos globales.

mod entity;
mod schedule;
mod sparse_set;
mod world;

pub use entity::Entity;
pub use schedule::Schedule;
pub use sparse_set::SparseSet;
pub use world::World;
