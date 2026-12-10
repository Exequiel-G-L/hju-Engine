//! Buffer de profundidad (Depth32Float) para el pase 3D.
//!
//! Hay que recrearlo cada vez que cambia el tamaño de la ventana; si no, wgpu
//! da error porque el color y la profundidad deben medir lo mismo.

/// Formato de profundidad usado por el motor.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Textura de profundidad con su vista.
// Se usa desde el pase 3D (Paso 4).
#[allow(dead_code)]
pub(crate) struct Profundidad {
    /// Se guarda para que la textura viva mientras exista la vista.
    _textura: wgpu::Texture,
    pub vista: wgpu::TextureView,
}

impl Profundidad {
    /// Crea la textura de profundidad con el tamaño de la ventana (en píxeles físicos).
    pub fn new(dispositivo: &wgpu::Device, ancho: u32, alto: u32) -> Self {
        let textura = dispositivo.create_texture(&wgpu::TextureDescriptor {
            label: Some("profundidad"),
            size: wgpu::Extent3d {
                width: ancho.max(1),
                height: alto.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            _textura: textura,
            vista,
        }
    }
}
