//! Renderer 2D de sprites y renderer 3D (profundidad, mallas, materiales y luces) con wgpu.
//!
//! - Solo 2D: `Renderer::submit_world` + `Renderer::render`.
//! - 3D y/o 2D desde el ECS: `Renderer::render_frame`.

mod camera;
mod color;
mod depth;
mod error;
mod light;
mod material;
mod mesh;
mod mesh_renderer;
mod pipeline3d;
mod renderer;
mod sprite;
mod texture;

pub use camera::Camera2D;
pub use color::Color;
pub use depth::DEPTH_FORMAT;
pub use error::RenderError;
pub use material::{Material, MaterialId};
pub use mesh::{MeshData, MeshId, Vertex3D};
pub use mesh_renderer::MeshRenderer;
pub use renderer::Renderer;
pub use sprite::SpriteRenderer;
pub use texture::{TextureFilter, TextureId};
