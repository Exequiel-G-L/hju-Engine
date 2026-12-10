//! Datos de iluminación tal como viajan a la GPU (uniform de la escena).
//!
//! Contiene la matriz de la cámara, el color ambiente, una luz direccional y hasta
//! 8 luces puntuales. Todo son `vec4`/`mat4` de f32, así la disposición en memoria
//! coincide con las reglas de alineación (std140) de WGSL sin rellenos ocultos.

// Estas piezas las usa el pase 3D, que se conecta en el Paso 4.
#![allow(dead_code)]

use hju_core::glam::{Mat4, Vec3};

/// Máximo de luces puntuales por fotograma.
pub(crate) const MAX_LUCES_PUNTUALES: usize = 8;

/// Una luz puntual en la GPU (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LuzPuntualGpu {
    /// xyz = posición en el mundo, w = radio.
    pub pos_radio: [f32; 4],
    /// rgb = color * intensidad, w sin uso.
    pub color: [f32; 4],
}

/// Uniform completo de la escena 3D (400 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct UniformeEscena {
    pub view_proj: [[f32; 4]; 4],
    /// xyz = posición de la cámara.
    pub camara_pos: [f32; 4],
    /// rgb = luz ambiente.
    pub ambiente: [f32; 4],
    /// xyz = hacia dónde viaja la luz direccional (normalizada).
    pub dir_luz: [f32; 4],
    /// rgb = color * intensidad de la luz direccional.
    pub dir_color: [f32; 4],
    /// x = cantidad de luces puntuales activas.
    pub info: [f32; 4],
    pub puntuales: [LuzPuntualGpu; MAX_LUCES_PUNTUALES],
}

impl UniformeEscena {
    /// Escena vacía: sin luz direccional ni puntuales, solo ambiente.
    pub fn new(view_proj: Mat4, camara_pos: Vec3, ambiente: Vec3) -> Self {
        use bytemuck::Zeroable;
        let mut u = Self::zeroed();
        u.view_proj = view_proj.to_cols_array_2d();
        u.camara_pos = camara_pos.extend(1.0).to_array();
        u.ambiente = ambiente.extend(1.0).to_array();
        // Dirección válida aunque no haya luz (el color queda en 0, así no aporta nada).
        u.dir_luz = [0.0, -1.0, 0.0, 0.0];
        u
    }

    /// Configura la luz direccional. Si su dirección es cero, queda apagada.
    /// `direccion` es hacia donde viaja la luz (no hace falta que esté normalizada).
    pub fn set_direccional(&mut self, direccion: Vec3, color: Vec3, intensidad: f32) {
        let dir = direccion.normalize_or_zero();
        if dir == Vec3::ZERO {
            self.dir_luz = [0.0, -1.0, 0.0, 0.0];
            self.dir_color = [0.0; 4];
            return;
        }
        let color = color.max(Vec3::ZERO) * intensidad.max(0.0);
        self.dir_luz = dir.extend(0.0).to_array();
        self.dir_color = color.extend(0.0).to_array();
    }

    /// Añade una luz puntual. Devuelve `false` si ya hay 8 (la luz se ignora).
    pub fn anadir_puntual(&mut self, posicion: Vec3, color: Vec3, intensidad: f32, radio: f32) -> bool {
        let n = self.info[0] as usize;
        if n >= MAX_LUCES_PUNTUALES {
            return false;
        }
        let color = color.max(Vec3::ZERO) * intensidad.max(0.0);
        self.puntuales[n] = LuzPuntualGpu {
            pos_radio: posicion.extend(radio.max(0.0)).to_array(),
            color: color.extend(0.0).to_array(),
        };
        self.info[0] = (n + 1) as f32;
        true
    }

    /// Cuántas luces puntuales hay activas.
    pub fn num_puntuales(&self) -> usize {
        self.info[0] as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vacia() -> UniformeEscena {
        UniformeEscena::new(Mat4::IDENTITY, Vec3::ZERO, Vec3::splat(0.1))
    }

    #[test]
    fn el_uniforme_mide_400_bytes_y_es_multiplo_de_16() {
        assert_eq!(std::mem::size_of::<LuzPuntualGpu>(), 32);
        assert_eq!(std::mem::size_of::<UniformeEscena>(), 400);
        assert_eq!(std::mem::size_of::<UniformeEscena>() % 16, 0);
    }

    #[test]
    fn solo_caben_8_luces_puntuales() {
        let mut u = vacia();
        for i in 0..MAX_LUCES_PUNTUALES {
            assert!(u.anadir_puntual(Vec3::splat(i as f32), Vec3::ONE, 1.0, 10.0));
        }
        assert!(!u.anadir_puntual(Vec3::ZERO, Vec3::ONE, 1.0, 10.0));
        assert_eq!(u.num_puntuales(), 8);
    }

    #[test]
    fn la_puntual_guarda_posicion_radio_y_color_por_intensidad() {
        let mut u = vacia();
        u.anadir_puntual(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 0.5, 0.0), 2.0, 7.0);
        assert_eq!(u.puntuales[0].pos_radio, [1.0, 2.0, 3.0, 7.0]);
        assert_eq!(u.puntuales[0].color, [2.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn direccional_se_normaliza_y_aplica_intensidad() {
        let mut u = vacia();
        u.set_direccional(Vec3::new(0.0, -5.0, 0.0), Vec3::new(1.0, 1.0, 1.0), 0.5);
        assert_eq!(u.dir_luz, [0.0, -1.0, 0.0, 0.0]);
        assert_eq!(u.dir_color, [0.5, 0.5, 0.5, 0.0]);
    }

    #[test]
    fn direccional_con_direccion_cero_queda_apagada() {
        let mut u = vacia();
        u.set_direccional(Vec3::ZERO, Vec3::ONE, 3.0);
        assert_eq!(u.dir_color, [0.0; 4]);
        assert_eq!(u.dir_luz[1], -1.0); // dirección válida, sin NaN en el shader
    }
}
