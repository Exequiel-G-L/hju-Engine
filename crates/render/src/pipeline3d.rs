//! Pipeline 3D: shader Blinn-Phong, layouts de escena y material, y el buffer de la escena.
//!
//! Grupos de enlace (bind groups) del shader:
//! - grupo 0: uniform de la escena (cámara + luces), uno por fotograma.
//! - grupo 1: uniform del material (color y brillo).
//! - grupo 2: textura + muestreador (el mismo layout que usan los sprites).
//!
//! Buffers de vértices: 0 = vértices de la malla, 1 = una instancia por objeto
//! (matriz de modelo + matriz de normales).

// Parte de estas piezas se conecta al ECS en el Paso 4.
#![allow(dead_code)]

use std::mem::size_of;

use hju_core::glam::{Mat3, Mat4};

use crate::depth::DEPTH_FORMAT;
use crate::light::UniformeEscena;
use crate::mesh::Vertex3D;

/// Datos por objeto que viajan a la GPU (112 bytes): modelo (64) + normales (48).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct InstanciaMalla {
    pub modelo: [[f32; 4]; 4],
    /// Matriz 3x3 de normales; cada columna va en un vec4 (la 4ª componente no se usa).
    pub normal: [[f32; 4]; 3],
}

impl InstanciaMalla {
    pub fn new(modelo: Mat4, normal: Mat3) -> Self {
        let n = normal.to_cols_array_2d();
        Self {
            modelo: modelo.to_cols_array_2d(),
            normal: [
                [n[0][0], n[0][1], n[0][2], 0.0],
                [n[1][0], n[1][1], n[1][2], 0.0],
                [n[2][0], n[2][1], n[2][2], 0.0],
            ],
        }
    }
}

/// Atributos de instancia: ubicaciones 3-6 (modelo) y 7-9 (normales).
const ATRIBUTOS_INSTANCIA_MALLA: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x4,
    7 => Float32x4,
    8 => Float32x4,
    9 => Float32x4,
];

/// Pipeline 3D y los recursos que comparte todo el fotograma.
pub(crate) struct Pipeline3D {
    pub pipeline: wgpu::RenderPipeline,
    pub layout_material: wgpu::BindGroupLayout,
    pub buffer_escena: wgpu::Buffer,
    pub grupo_escena: wgpu::BindGroup,
}

impl Pipeline3D {
    /// `formato` es el formato de color de la superficie; `layout_textura` es el de los sprites.
    pub fn new(
        dispositivo: &wgpu::Device,
        formato: wgpu::TextureFormat,
        layout_textura: &wgpu::BindGroupLayout,
    ) -> Self {
        // --- Grupo 0: escena ---
        let layout_escena = dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layout-escena-3d"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let buffer_escena = dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforme-escena-3d"),
            size: size_of::<UniformeEscena>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grupo_escena = dispositivo.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grupo-escena-3d"),
            layout: &layout_escena,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer_escena.as_entire_binding(),
            }],
        });

        // --- Grupo 1: material ---
        let layout_material = dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layout-material-3d"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        // --- Pipeline ---
        let shader = dispositivo.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader-mallas"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/mesh.wgsl").into()),
        });
        let layout_pipeline = dispositivo.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("layout-pipeline-3d"),
            bind_group_layouts: &[&layout_escena, &layout_material, layout_textura],
            push_constant_ranges: &[],
        });
        let pipeline = dispositivo.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pipeline-3d"),
            layout: Some(&layout_pipeline),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[
                    Vertex3D::layout(),
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<InstanciaMalla>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &ATRIBUTOS_INSTANCIA_MALLA,
                    },
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: formato,
                    blend: None, // los objetos 3D son opacos
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // Triángulos antihorarios hacia fuera; se descartan las caras traseras.
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        Self {
            pipeline,
            layout_material,
            buffer_escena,
            grupo_escena,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_instancia_mide_112_bytes() {
        assert_eq!(size_of::<InstanciaMalla>(), 112);
    }

    #[test]
    fn la_instancia_copia_las_columnas_de_normales() {
        let n = Mat3::from_cols_array(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        let i = InstanciaMalla::new(Mat4::IDENTITY, n);
        assert_eq!(i.normal[0], [1.0, 2.0, 3.0, 0.0]);
        assert_eq!(i.normal[2], [7.0, 8.0, 9.0, 0.0]);
    }

    /// Valida el shader sin necesitar GPU: si hay un error de sintaxis o de tipos, falla aquí.
    #[test]
    fn el_shader_3d_es_valido() {
        let modulo = naga::front::wgsl::parse_str(include_str!("shaders/mesh.wgsl"))
            .expect("el WGSL de mesh.wgsl no se pudo leer");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&modulo)
        .expect("el shader mesh.wgsl no es válido");
    }
}
