//! Errores del renderer.

use std::fmt;

#[derive(Debug)]
pub enum RenderError {
    /// No se pudo crear la superficie de dibujo sobre la ventana.
    Superficie(wgpu::CreateSurfaceError),
    /// No hay ninguna GPU compatible (revisa los drivers).
    SinAdaptador,
    /// La GPU no pudo crear el dispositivo lógico.
    Dispositivo(wgpu::RequestDeviceError),
    /// La GPU se quedó sin memoria.
    SinMemoria,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Superficie(e) => write!(f, "no se pudo crear la superficie: {e}"),
            Self::SinAdaptador => write!(f, "no se encontró una GPU compatible (¿drivers Vulkan/DX12/Metal?)"),
            Self::Dispositivo(e) => write!(f, "no se pudo crear el dispositivo de GPU: {e}"),
            Self::SinMemoria => write!(f, "la GPU se quedó sin memoria"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<wgpu::CreateSurfaceError> for RenderError {
    fn from(e: wgpu::CreateSurfaceError) -> Self {
        Self::Superficie(e)
    }
}

impl From<wgpu::RequestDeviceError> for RenderError {
    fn from(e: wgpu::RequestDeviceError) -> Self {
        Self::Dispositivo(e)
    }
}
