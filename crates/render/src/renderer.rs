//! Renderer 2D: acumula sprites durante el fotograma, los ordena por capa y textura,
//! y los dibuja instanciados (una llamada de dibujo por tanda de misma textura).
//!
//! Rendimiento: los vectores de trabajo se reutilizan entre fotogramas (sin asignar en el
//! bucle una vez calentados) y el buffer de instancias solo se reasigna si hay que crecer.
//!
//! Fase 2: además dibuja la escena 3D (mallas instanciadas con profundidad y luces) desde el ECS
//! con `render_frame`, y encima los sprites 2D. La API 2D original (`render`) sigue igual.

use std::mem::size_of;

use hju_core::components::{
    Active, Camera, Light, LightKind, Transform, Transform2D,
};
use hju_core::ecs::{Entity, World};
use hju_core::glam::{Vec2, Vec3};
use hju_core::hierarchy::GlobalTransform;
use wgpu::util::DeviceExt;

use crate::camera::Camera2D;
use crate::color::Color;
use crate::depth::Profundidad;
use crate::error::RenderError;
use crate::light::UniformeEscena;
use crate::material::{Material, MaterialId, UniformeMaterial};
use crate::mesh::{MeshData, MeshId};
use crate::mesh_renderer::MeshRenderer;
use crate::pipeline3d::{InstanciaMalla, Pipeline3D};
use crate::sprite::SpriteRenderer;
use crate::texture::{TextureFilter, TextureId};

/// Datos por sprite que viajan a la GPU (56 bytes).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanciaSprite {
    posicion: [f32; 2],
    tamano: [f32; 2],
    rot_z: [f32; 2],
    uv_rect: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UniformeCamara {
    view_proj: [[f32; 4]; 4],
}

/// Esquina del quad unitario.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VerticeQuad {
    esquina: [f32; 2],
}

const VERTICES_QUAD: [VerticeQuad; 4] = [
    VerticeQuad { esquina: [-0.5, -0.5] },
    VerticeQuad { esquina: [0.5, -0.5] },
    VerticeQuad { esquina: [0.5, 0.5] },
    VerticeQuad { esquina: [-0.5, 0.5] },
];
const INDICES_QUAD: [u16; 6] = [0, 1, 2, 0, 2, 3];

const ATRIBUTOS_QUAD: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x2];
const ATRIBUTOS_INSTANCIA: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    1 => Float32x2, // posición
    2 => Float32x2, // tamaño
    3 => Float32x2, // rotación y z
    4 => Float32x4, // uv_rect
    5 => Float32x4, // color
];

const CAPACIDAD_INICIAL: usize = 1024;

/// SpriteRenderer pendiente de dibujar en este fotograma.
struct ElementoDibujo {
    z: f32,
    textura: u32,
    instancia: InstanciaSprite,
}

/// Tanda de instancias consecutivas que comparten textura.
struct Tanda {
    textura: u32,
    inicio: u32,
    fin: u32,
}

struct TexturaGpu {
    bind_group: wgpu::BindGroup,
    tamano: (u32, u32),
}

/// Objeto 3D pendiente de dibujar en este fotograma.
struct ElementoMalla {
    malla: u32,
    material: u32,
    instancia: InstanciaMalla,
}

/// Tanda de instancias consecutivas con la misma malla y el mismo material.
struct TandaMalla {
    malla: u32,
    material: u32,
    inicio: u32,
    fin: u32,
}

/// Malla 3D ya subida a la GPU.
struct MallaGpu {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    num_indices: u32,
}

/// Material ya subido a la GPU: su uniform (color y brillo) y la textura que usa.
struct MaterialGpu {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// `None` = se usa la textura blanca por defecto.
    textura: Option<TextureId>,
}

pub struct Renderer {
    superficie: wgpu::Surface<'static>,
    dispositivo: wgpu::Device,
    cola: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,

    /// Buffer de profundidad para el pase 3D; se recrea al cambiar el tamaño.
    profundidad: Profundidad,

    pipeline: wgpu::RenderPipeline,
    buffer_camara: wgpu::Buffer,
    grupo_camara: wgpu::BindGroup,
    layout_textura: wgpu::BindGroupLayout,
    muestreador_nearest: wgpu::Sampler,
    muestreador_linear: wgpu::Sampler,

    vertices_quad: wgpu::Buffer,
    indices_quad: wgpu::Buffer,
    buffer_instancias: wgpu::Buffer,
    capacidad_instancias: usize,

    texturas: Vec<TexturaGpu>,
    mallas: Vec<MallaGpu>,
    materiales: Vec<MaterialGpu>,

    /// Textura 1x1 blanca para los materiales sin textura.
    textura_blanca: TexturaGpu,
    /// Pipeline 3D, uniform de escena y layouts.
    pipeline3d: Pipeline3D,
    /// Instancias (modelo + normales) de los objetos 3D; se reutiliza entre fotogramas.
    buffer_instancias_malla: wgpu::Buffer,
    capacidad_instancias_malla: usize,

    // Vectores de trabajo reutilizados en cada fotograma.
    elementos: Vec<ElementoDibujo>,
    instancias: Vec<InstanciaSprite>,
    tandas: Vec<Tanda>,

    // Vectores de trabajo del pase 3D, también reutilizados en cada fotograma.
    elementos_malla: Vec<ElementoMalla>,
    instancias_malla: Vec<InstanciaMalla>,
    tandas_malla: Vec<TandaMalla>,

    /// Color de fondo.
    pub clear_color: Color,
    /// Luz ambiente de la escena 3D (la luz mínima que recibe todo, incluso en sombra).
    pub ambient_light: Color,
}

impl Renderer {
    /// Crea el renderer sobre una ventana (por ejemplo `Arc<winit::window::Window>`).
    /// `ancho` y `alto` en píxeles físicos. `vsync = true` limita a la frecuencia del monitor.
    pub async fn new<W>(
        ventana: W,
        ancho: u32,
        alto: u32,
        vsync: bool,
    ) -> Result<Self, RenderError>
    where
        W: Into<wgpu::SurfaceTarget<'static>>,
    {
        let ancho = ancho.max(1);
        let alto = alto.max(1);

        let instancia = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let superficie = instancia.create_surface(ventana)?;

        let adaptador = instancia
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&superficie),
                force_fallback_adapter: false,
            })
            .await
            .ok_or(RenderError::SinAdaptador)?;

        let (dispositivo, cola) = adaptador
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("hju-engine-dispositivo"),
                    required_features: wgpu::Features::empty(),
                    // Límites modestos (compatibles con GPUs viejas y con web más adelante).
                    required_limits: wgpu::Limits::downlevel_defaults()
                        .using_resolution(adaptador.limits()),
                },
                None,
            )
            .await?;

        let capacidades = superficie.get_capabilities(&adaptador);
        let formato = capacidades
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(capacidades.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: formato,
            width: ancho,
            height: alto,
            present_mode: if vsync {
                wgpu::PresentMode::AutoVsync
            } else {
                wgpu::PresentMode::AutoNoVsync
            },
            alpha_mode: capacidades.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        superficie.configure(&dispositivo, &config);

        // --- Profundidad (para el pase 3D) ---
        let profundidad = Profundidad::new(&dispositivo, ancho, alto);

        // --- Cámara (grupo 0) ---
        let layout_camara = dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layout-camara"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let buffer_camara = dispositivo.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("uniforme-camara"),
            contents: bytemuck::bytes_of(&UniformeCamara {
                view_proj: hju_core::glam::Mat4::IDENTITY.to_cols_array_2d(),
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let grupo_camara = dispositivo.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grupo-camara"),
            layout: &layout_camara,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer_camara.as_entire_binding(),
            }],
        });

        // --- Textura (grupo 1) ---
        let layout_textura = dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layout-textura"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let muestreador_nearest = dispositivo.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("muestreador-nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let muestreador_linear = dispositivo.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("muestreador-linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // --- Pipeline ---
        let shader = dispositivo.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader-sprites"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/sprite.wgsl").into()),
        });

        let layout_pipeline = dispositivo.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("layout-pipeline-sprites"),
            bind_group_layouts: &[&layout_camara, &layout_textura],
            push_constant_ranges: &[],
        });

        let pipeline = dispositivo.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pipeline-sprites"),
            layout: Some(&layout_pipeline),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<VerticeQuad>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &ATRIBUTOS_QUAD,
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<InstanciaSprite>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &ATRIBUTOS_INSTANCIA,
                    },
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: formato,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // --- Pipeline 3D y textura blanca por defecto ---
        let pipeline3d = Pipeline3D::new(&dispositivo, formato, &layout_textura);
        let textura_blanca = crear_textura_blanca(
            &dispositivo,
            &cola,
            &layout_textura,
            &muestreador_nearest,
        );

        let buffer_instancias_malla =
            crear_buffer_instancias_malla(&dispositivo, CAPACIDAD_INICIAL);

        // --- Geometría fija del quad ---
        let vertices_quad = dispositivo.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertices-quad"),
            contents: bytemuck::cast_slice(&VERTICES_QUAD),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices_quad = dispositivo.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indices-quad"),
            contents: bytemuck::cast_slice(&INDICES_QUAD),
            usage: wgpu::BufferUsages::INDEX,
        });

        let buffer_instancias = crear_buffer_instancias(&dispositivo, CAPACIDAD_INICIAL);

        Ok(Self {
            superficie,
            dispositivo,
            cola,
            config,
            profundidad,
            pipeline,
            buffer_camara,
            grupo_camara,
            layout_textura,
            muestreador_nearest,
            muestreador_linear,
            vertices_quad,
            indices_quad,
            buffer_instancias,
            capacidad_instancias: CAPACIDAD_INICIAL,
            texturas: Vec::new(),
            mallas: Vec::new(),
            materiales: Vec::new(),
            textura_blanca,
            pipeline3d,
            buffer_instancias_malla,
            capacidad_instancias_malla: CAPACIDAD_INICIAL,
            elementos: Vec::with_capacity(CAPACIDAD_INICIAL),
            instancias: Vec::with_capacity(CAPACIDAD_INICIAL),
            tandas: Vec::with_capacity(16),
            elementos_malla: Vec::with_capacity(CAPACIDAD_INICIAL),
            instancias_malla: Vec::with_capacity(CAPACIDAD_INICIAL),
            tandas_malla: Vec::with_capacity(16),
            clear_color: Color::rgb(0.05, 0.05, 0.08),
            ambient_light: Color::rgb(0.12, 0.12, 0.14),
        })
    }

    /// Tamaño actual de la superficie en píxeles.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Reconfigura la superficie (y recrea la profundidad) tras un cambio de tamaño de la ventana.
    pub fn resize(&mut self, ancho: u32, alto: u32) {
        if ancho == 0 || alto == 0 {
            return; // ventana minimizada
        }
        self.config.width = ancho;
        self.config.height = alto;
        self.superficie.configure(&self.dispositivo, &self.config);
        // La profundidad debe medir lo mismo que la superficie.
        self.profundidad = Profundidad::new(&self.dispositivo, ancho, alto);
    }

    /// Sube una malla 3D a la GPU y devuelve su identificador.
    ///
    /// Se llama una vez al cargar (no en cada fotograma). Las mallas no se
    /// liberan todavía; eso se resolverá junto con la carga de assets (Fase 3).
    pub fn create_mesh(&mut self, datos: &MeshData) -> MeshId {
        assert!(
            !datos.vertices.is_empty() && !datos.indices.is_empty(),
            "una malla necesita al menos un triángulo"
        );
        let vertices = self
            .dispositivo
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("vertices-malla"),
                contents: bytemuck::cast_slice(&datos.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let indices = self
            .dispositivo
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("indices-malla"),
                contents: bytemuck::cast_slice(&datos.indices),
                usage: wgpu::BufferUsages::INDEX,
            });

        let id = MeshId(self.mallas.len() as u32);
        self.mallas.push(MallaGpu {
            vertices,
            indices,
            num_indices: datos.indices.len() as u32,
        });
        id
    }

    /// Crea un material (color, textura opcional y brillo) y devuelve su identificador.
    ///
    /// Si el material usa una textura, esta debe haberse creado antes con `create_texture_rgba`.
    pub fn create_material(&mut self, material: &Material) -> MaterialId {
        self.comprobar_textura_de_material(material.texture);

        let buffer = self
            .dispositivo
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("uniforme-material"),
                contents: bytemuck::bytes_of(&UniformeMaterial::desde(material)),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let bind_group = self.dispositivo.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grupo-material"),
            layout: &self.pipeline3d.layout_material,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });

        let id = MaterialId(self.materiales.len() as u32);
        self.materiales.push(MaterialGpu {
            buffer,
            bind_group,
            textura: material.texture,
        });
        id
    }

    /// Cambia un material ya creado (por ejemplo su color). Si el id no existe, no hace nada.
    pub fn update_material(&mut self, id: MaterialId, material: &Material) {
        self.comprobar_textura_de_material(material.texture);
        let Some(actual) = self.materiales.get_mut(id.0 as usize) else {
            return;
        };
        actual.textura = material.texture;
        self.cola.write_buffer(
            &actual.buffer,
            0,
            bytemuck::bytes_of(&UniformeMaterial::desde(material)),
        );
    }

    /// Avisa con un mensaje claro si un material pide una textura que no existe.
    fn comprobar_textura_de_material(&self, textura: Option<TextureId>) {
        if let Some(id) = textura {
            assert!(
                (id.0 as usize) < self.texturas.len(),
                "el material usa una textura que no existe (créala antes con create_texture_rgba)"
            );
        }
    }

    /// Sube una imagen RGBA8 (4 bytes por píxel, filas de arriba a abajo) a la GPU.
    /// Los colores se interpretan como sRGB.
    pub fn create_texture_rgba(
        &mut self,
        ancho: u32,
        alto: u32,
        rgba: &[u8],
        filtro: TextureFilter,
    ) -> TextureId {
        assert_eq!(
            rgba.len(),
            (ancho as usize) * (alto as usize) * 4,
            "los datos RGBA deben medir ancho * alto * 4 bytes"
        );

        let tamano = wgpu::Extent3d {
            width: ancho,
            height: alto,
            depth_or_array_layers: 1,
        };
        let textura = self.dispositivo.create_texture(&wgpu::TextureDescriptor {
            label: Some("textura-sprite"),
            size: tamano,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.cola.write_texture(
            wgpu::ImageCopyTexture {
                texture: &textura,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * ancho),
                rows_per_image: Some(alto),
            },
            tamano,
        );

        let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
        let muestreador = match filtro {
            TextureFilter::Nearest => &self.muestreador_nearest,
            TextureFilter::Linear => &self.muestreador_linear,
        };
        let bind_group = self.dispositivo.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grupo-textura"),
            layout: &self.layout_textura,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&vista),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(muestreador),
                },
            ],
        });

        let id = TextureId(self.texturas.len() as u32);
        self.texturas.push(TexturaGpu {
            bind_group,
            tamano: (ancho, alto),
        });
        id
    }

    /// Tamaño en píxeles de una textura ya creada.
    pub fn texture_size(&self, id: TextureId) -> Option<(u32, u32)> {
        self.texturas.get(id.0 as usize).map(|t| t.tamano)
    }

    /// Encola un sprite para este fotograma.
    pub fn draw_sprite(&mut self, transform: &Transform2D, sprite: &SpriteRenderer) {
        self.elementos.push(ElementoDibujo {
            z: sprite.z,
            textura: sprite.texture.0,
            instancia: InstanciaSprite {
                posicion: [transform.position.x, transform.position.y],
                tamano: [
                    sprite.size.x * transform.scale.x,
                    sprite.size.y * transform.scale.y,
                ],
                rot_z: [transform.rotation, sprite.z],
                uv_rect: sprite.uv_rect,
                color: sprite.color.to_array(),
            },
        });
    }

    /// Encola todas las entidades del mundo que tengan `Transform2D` y `SpriteRenderer`.
    pub fn submit_world(&mut self, mundo: &World) {
        mundo.each2::<Transform2D, SpriteRenderer>(|entidad, transform, sprite| {
            // Los sprites de entidades desactivadas (`Active(false)`) no se dibujan.
            if mundo.get_copy::<Active>(entidad).map_or(true, |a| a.0) {
                self.draw_sprite(transform, sprite);
            }
        });
    }

    /// Ordena, sube las instancias y dibuja el fotograma. Vacía la cola de sprites.
    pub fn render(&mut self, camara: &Camera2D) -> Result<(), RenderError> {
        self.preparar_instancias();

        let viewport = Vec2::new(self.config.width as f32, self.config.height as f32);
        let uniforme = UniformeCamara {
            view_proj: camara.view_proj(viewport).to_cols_array_2d(),
        };
        self.cola
            .write_buffer(&self.buffer_camara, 0, bytemuck::bytes_of(&uniforme));

        let fotograma = match self.superficie.get_current_texture() {
            Ok(f) => f,
            // Superficie obsoleta (p. ej. al redimensionar): reconfiguramos y saltamos el fotograma.
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.superficie.configure(&self.dispositivo, &self.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::OutOfMemory) => return Err(RenderError::SinMemoria),
            // Timeout u otros errores transitorios: simplemente saltamos este fotograma.
            Err(_) => return Ok(()),
        };
        let vista = fotograma
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut codificador =
            self.dispositivo
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("codificador-sprites"),
                });
        {
            let mut pase = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pase-sprites"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color_a_wgpu(self.clear_color)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            pase.set_pipeline(&self.pipeline);
            pase.set_bind_group(0, &self.grupo_camara, &[]);
            pase.set_vertex_buffer(0, self.vertices_quad.slice(..));
            pase.set_vertex_buffer(1, self.buffer_instancias.slice(..));
            pase.set_index_buffer(self.indices_quad.slice(..), wgpu::IndexFormat::Uint16);

            for tanda in &self.tandas {
                pase.set_bind_group(1, &self.texturas[tanda.textura as usize].bind_group, &[]);
                pase.draw_indexed(0..INDICES_QUAD.len() as u32, 0, tanda.inicio..tanda.fin);
            }
        }

        self.cola.submit(std::iter::once(codificador.finish()));
        fotograma.present();
        Ok(())
    }

    /// Dibuja un fotograma completo: primero la escena 3D y encima los sprites 2D.
    ///
    /// - 3D: se dibuja si en el mundo hay una entidad con `Transform` + `Camera`
    ///   (si hay varias, se usa la primera). Se dibujan todas las entidades con
    ///   `Transform` + `MeshRenderer`, y se usan las luces (`Light`): la primera
    ///   direccional (hacia donde mira su `Transform`) y las 8 primeras puntuales.
    /// - 2D: se dibujan los sprites del mundo solo si pasas `camara_2d`; van encima del 3D.
    ///
    /// Puede haber solo 2D, solo 3D o ambos. Para solo 2D sin esta función sigue existiendo `render`.
    pub fn render_frame(
        &mut self,
        mundo: &World,
        camara_2d: Option<&Camera2D>,
    ) -> Result<(), RenderError> {
        // --- Preparar los sprites 2D (usan su propio uniform de cámara) ---
        if let Some(camara) = camara_2d {
            self.submit_world(mundo);
            self.preparar_instancias();
            let viewport = Vec2::new(self.config.width as f32, self.config.height as f32);
            let uniforme = UniformeCamara {
                view_proj: camara.view_proj(viewport).to_cols_array_2d(),
            };
            self.cola
                .write_buffer(&self.buffer_camara, 0, bytemuck::bytes_of(&uniforme));
        } else {
            // Sin cámara 2D no se dibujan sprites: descartamos lo que hubiera en cola.
            self.elementos.clear();
            self.tandas.clear();
        }

        // --- Preparar los objetos 3D (su propio uniform de escena) ---
        let hay_3d = self.preparar_3d(mundo);

        let fotograma = match self.superficie.get_current_texture() {
            Ok(f) => f,
            // Superficie obsoleta (p. ej. al redimensionar): reconfiguramos y saltamos el fotograma.
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.superficie.configure(&self.dispositivo, &self.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::OutOfMemory) => return Err(RenderError::SinMemoria),
            // Timeout u otros errores transitorios: simplemente saltamos este fotograma.
            Err(_) => return Ok(()),
        };
        let vista = fotograma
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut codificador =
            self.dispositivo
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("codificador-fotograma"),
                });

        // El primer pase que se ejecute limpia la pantalla; los siguientes cargan lo ya dibujado.
        let mut limpiar = true;

        // --- Pase 3D (con profundidad) ---
        if hay_3d {
            {
                let mut pase = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pase-3d"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &vista,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(color_a_wgpu(self.clear_color)),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.profundidad.vista,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            // La profundidad no se necesita después del pase: se descarta.
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });

                pase.set_pipeline(&self.pipeline3d.pipeline);
                pase.set_bind_group(0, &self.pipeline3d.grupo_escena, &[]);
                pase.set_vertex_buffer(1, self.buffer_instancias_malla.slice(..));

                // Solo se cambia de malla o de material cuando hace falta.
                let mut malla_actual = u32::MAX;
                let mut material_actual = u32::MAX;
                for tanda in &self.tandas_malla {
                    let malla = &self.mallas[tanda.malla as usize];
                    if tanda.malla != malla_actual {
                        pase.set_vertex_buffer(0, malla.vertices.slice(..));
                        pase.set_index_buffer(malla.indices.slice(..), wgpu::IndexFormat::Uint32);
                        malla_actual = tanda.malla;
                    }
                    if tanda.material != material_actual {
                        let material = &self.materiales[tanda.material as usize];
                        let grupo_textura = match material.textura {
                            Some(id) => &self.texturas[id.0 as usize].bind_group,
                            None => &self.textura_blanca.bind_group,
                        };
                        pase.set_bind_group(1, &material.bind_group, &[]);
                        pase.set_bind_group(2, grupo_textura, &[]);
                        material_actual = tanda.material;
                    }
                    pase.draw_indexed(0..malla.num_indices, 0, tanda.inicio..tanda.fin);
                }
            }
            limpiar = false;
        }

        // --- Pase 2D (sin profundidad, encima de lo anterior) ---
        if camara_2d.is_some() && (limpiar || !self.tandas.is_empty()) {
            {
                let mut pase = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pase-sprites"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &vista,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if limpiar {
                                wgpu::LoadOp::Clear(color_a_wgpu(self.clear_color))
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });

                pase.set_pipeline(&self.pipeline);
                pase.set_bind_group(0, &self.grupo_camara, &[]);
                pase.set_vertex_buffer(0, self.vertices_quad.slice(..));
                pase.set_vertex_buffer(1, self.buffer_instancias.slice(..));
                pase.set_index_buffer(self.indices_quad.slice(..), wgpu::IndexFormat::Uint16);

                for tanda in &self.tandas {
                    pase.set_bind_group(1, &self.texturas[tanda.textura as usize].bind_group, &[]);
                    pase.draw_indexed(0..INDICES_QUAD.len() as u32, 0, tanda.inicio..tanda.fin);
                }
            }
            limpiar = false;
        }

        // Ni 3D ni 2D: dejamos la pantalla limpia con el color de fondo.
        if limpiar {
            let _pase = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pase-limpiar"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color_a_wgpu(self.clear_color)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }

        self.cola.submit(std::iter::once(codificador.finish()));
        fotograma.present();
        Ok(())
    }

    /// Recoge del mundo la cámara 3D, las luces y los objetos con malla; los ordena por
    /// (malla, material), calcula sus matrices en la CPU y sube todo a la GPU.
    /// Devuelve `false` si no hay cámara 3D (entonces no se dibuja nada en 3D).
    fn preparar_3d(&mut self, mundo: &World) -> bool {
        self.elementos_malla.clear();
        self.instancias_malla.clear();
        self.tandas_malla.clear();

        // Primera cámara 3D que encontremos.
        let mut camara: Option<(Transform, Camera)> = None;
        mundo.each2::<Transform, Camera>(|entidad, transform, cam| {
            if camara.is_none() && entidad_activa(mundo, entidad) {
                // Si la entidad está en una jerarquía, usamos su transformación en el mundo.
                let efectivo = match mundo.get_copy::<GlobalTransform>(entidad) {
                    Some(global) => global.to_transform(),
                    None => *transform,
                };
                camara = Some((efectivo, *cam));
            }
        });
        let Some((transform_cam, cam)) = camara else {
            return false;
        };

        // Uniform de la escena: cámara, ambiente y luces.
        let aspecto = self.config.width as f32 / (self.config.height.max(1)) as f32;
        let ambiente = Vec3::new(self.ambient_light.r, self.ambient_light.g, self.ambient_light.b);
        let mut escena = UniformeEscena::new(
            cam.projection(aspecto) * Camera::view_matrix(&transform_cam),
            transform_cam.position,
            ambiente,
        );

        let mut hay_direccional = false;
        mundo.each2::<Transform, Light>(|entidad, transform, luz| {
            if !entidad_activa(mundo, entidad) {
                return;
            }
            // Si la entidad está en una jerarquía, usamos su transformación en el mundo.
            let efectiva = match mundo.get_copy::<GlobalTransform>(entidad) {
                Some(global) => global.to_transform(),
                None => *transform,
            };
            match luz.kind {
                LightKind::Directional => {
                    // Solo cuenta la primera luz direccional; ilumina hacia donde mira el objeto.
                    if !hay_direccional {
                        escena.set_direccional(efectiva.forward(), luz.color, luz.intensity);
                        hay_direccional = true;
                    }
                }
                LightKind::Point => {
                    // Las luces puntuales que pasen de 8 se ignoran (`anadir_puntual` devuelve false).
                    escena.anadir_puntual(efectiva.position, luz.color, luz.intensity, luz.range);
                }
            }
        });
        self.cola.write_buffer(
            &self.pipeline3d.buffer_escena,
            0,
            bytemuck::bytes_of(&escena),
        );

        // Objetos: matriz de modelo y de normales calculadas en la CPU.
        let num_mallas = self.mallas.len() as u32;
        let num_materiales = self.materiales.len() as u32;
        let elementos = &mut self.elementos_malla;
        mundo.each2::<Transform, MeshRenderer>(|entidad, transform, objeto| {
            // Se ignoran ids que no pertenezcan a este renderer (evita un pánico al dibujar).
            if objeto.mesh.0 < num_mallas
                && objeto.material.0 < num_materiales
                && entidad_activa(mundo, entidad)
            {
                // Con jerarquía se usa la matriz global ya calculada; si no, la local.
                let instancia = match mundo.get_copy::<GlobalTransform>(entidad) {
                    Some(global) => InstanciaMalla::new(global.model, global.normal),
                    None => InstanciaMalla::new(transform.model_matrix(), transform.normal_matrix()),
                };
                elementos.push(ElementoMalla {
                    malla: objeto.mesh.0,
                    material: objeto.material.0,
                    instancia,
                });
            }
        });

        // sort_unstable no reserva memoria auxiliar.
        self.elementos_malla
            .sort_unstable_by_key(|e| (e.malla, e.material));

        for elemento in &self.elementos_malla {
            let indice = self.instancias_malla.len() as u32;
            match self.tandas_malla.last_mut() {
                Some(t) if t.malla == elemento.malla && t.material == elemento.material => {
                    t.fin = indice + 1
                }
                _ => self.tandas_malla.push(TandaMalla {
                    malla: elemento.malla,
                    material: elemento.material,
                    inicio: indice,
                    fin: indice + 1,
                }),
            }
            self.instancias_malla.push(elemento.instancia);
        }

        // El buffer solo se reasigna si hay que crecer.
        if self.instancias_malla.len() > self.capacidad_instancias_malla {
            self.capacidad_instancias_malla = self.instancias_malla.len().next_power_of_two();
            self.buffer_instancias_malla =
                crear_buffer_instancias_malla(&self.dispositivo, self.capacidad_instancias_malla);
        }
        if !self.instancias_malla.is_empty() {
            self.cola.write_buffer(
                &self.buffer_instancias_malla,
                0,
                bytemuck::cast_slice(&self.instancias_malla),
            );
        }
        true
    }

    /// Ordena los sprites por (z, textura), los agrupa en tandas y los sube a la GPU.
    fn preparar_instancias(&mut self) {
        // sort_unstable no reserva memoria auxiliar.
        self.elementos.sort_unstable_by(|a, b| {
            a.z.total_cmp(&b.z).then(a.textura.cmp(&b.textura))
        });

        self.instancias.clear();
        self.tandas.clear();
        for elemento in &self.elementos {
            let indice = self.instancias.len() as u32;
            match self.tandas.last_mut() {
                Some(t) if t.textura == elemento.textura => t.fin = indice + 1,
                _ => self.tandas.push(Tanda {
                    textura: elemento.textura,
                    inicio: indice,
                    fin: indice + 1,
                }),
            }
            self.instancias.push(elemento.instancia);
        }
        self.elementos.clear();

        if self.instancias.len() > self.capacidad_instancias {
            self.capacidad_instancias = self.instancias.len().next_power_of_two();
            self.buffer_instancias =
                crear_buffer_instancias(&self.dispositivo, self.capacidad_instancias);
        }
        if !self.instancias.is_empty() {
            self.cola.write_buffer(
                &self.buffer_instancias,
                0,
                bytemuck::cast_slice(&self.instancias),
            );
        }
    }
}

/// Crea una textura de 1x1 píxel blanca (para materiales sin textura).
fn crear_textura_blanca(
    dispositivo: &wgpu::Device,
    cola: &wgpu::Queue,
    layout_textura: &wgpu::BindGroupLayout,
    muestreador: &wgpu::Sampler,
) -> TexturaGpu {
    let tamano = wgpu::Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: 1,
    };
    let textura = dispositivo.create_texture(&wgpu::TextureDescriptor {
        label: Some("textura-blanca"),
        size: tamano,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    cola.write_texture(
        wgpu::ImageCopyTexture {
            texture: &textura,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255, 255, 255, 255],
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        tamano,
    );
    let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = dispositivo.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("grupo-textura-blanca"),
        layout: layout_textura,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&vista),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(muestreador),
            },
        ],
    });
    TexturaGpu {
        bind_group,
        tamano: (1, 1),
    }
}

/// ¿Está activa la entidad? Con jerarquía usa el estado ya calculado (que incluye a sus padres);
/// sin ella, mira solo su componente `Active`.
fn entidad_activa(mundo: &World, entidad: Entity) -> bool {
    match mundo.get_copy::<GlobalTransform>(entidad) {
        Some(global) => global.active,
        None => mundo.get_copy::<Active>(entidad).map_or(true, |a| a.0),
    }
}

fn crear_buffer_instancias_malla(dispositivo: &wgpu::Device, capacidad: usize) -> wgpu::Buffer {
    dispositivo.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instancias-mallas"),
        size: (capacidad * size_of::<InstanciaMalla>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn crear_buffer_instancias(dispositivo: &wgpu::Device, capacidad: usize) -> wgpu::Buffer {
    dispositivo.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instancias-sprites"),
        size: (capacidad * size_of::<InstanciaSprite>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn color_a_wgpu(c: Color) -> wgpu::Color {
    wgpu::Color {
        r: c.r as f64,
        g: c.g as f64,
        b: c.b as f64,
        a: c.a as f64,
    }
}
