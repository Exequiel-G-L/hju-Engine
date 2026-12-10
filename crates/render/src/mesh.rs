//! Mallas 3D: vértices (posición, normal, uv), índices y primitivas procedurales.
//!
//! `MeshData` vive en la CPU (tú la creas o la generas); `Renderer::create_mesh`
//! la sube a la GPU y te devuelve un `MeshId`.
//!
//! Convención: los triángulos de cara frontal van en sentido antihorario (CCW)
//! visto desde fuera, y las normales apuntan hacia fuera.

use std::f32::consts::{PI, TAU};

use hju_core::glam::Vec3;

/// Un vértice de malla 3D (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex3D {
    pub posicion: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl Vertex3D {
    /// Atributos para el pipeline: ubicaciones 0 (posición), 1 (normal) y 2 (uv).
    pub const ATRIBUTOS: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];

    /// Descripción del buffer de vértices para el pipeline 3D.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3D>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATRIBUTOS,
        }
    }
}

/// Identificador de una malla subida con `Renderer::create_mesh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(pub(crate) u32);

/// Malla en la CPU: vértices e índices (u32, así sirve también para mallas grandes).
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Cubo centrado en el origen. `lado` es la longitud de cada arista.
    /// Tiene 24 vértices (4 por cara) para que cada cara tenga su propia normal.
    pub fn cube(lado: f32) -> Self {
        let h = lado * 0.5;
        // (normal, derecha, arriba) de cada cara; derecha x arriba = normal.
        let caras = [
            (Vec3::X, Vec3::NEG_Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::X, Vec3::NEG_Z),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        ];
        let mut datos = Self {
            vertices: Vec::with_capacity(24),
            indices: Vec::with_capacity(36),
        };
        for (normal, derecha, arriba) in caras {
            datos.anadir_cara(normal * h, derecha * h, arriba * h, normal);
        }
        datos
    }

    /// Plano horizontal (en XZ) centrado en el origen, con la normal hacia +Y.
    /// `ancho` va en X y `profundo` va en Z.
    pub fn plane(ancho: f32, profundo: f32) -> Self {
        let mut datos = Self {
            vertices: Vec::with_capacity(4),
            indices: Vec::with_capacity(6),
        };
        datos.anadir_cara(
            Vec3::ZERO,
            Vec3::X * (ancho * 0.5),
            Vec3::NEG_Z * (profundo * 0.5),
            Vec3::Y,
        );
        datos
    }

    /// Esfera centrada en el origen (tipo "UV sphere").
    /// `segmentos` = divisiones alrededor (mínimo 3), `anillos` = divisiones de polo a polo (mínimo 2).
    pub fn sphere(radio: f32, segmentos: u32, anillos: u32) -> Self {
        let segmentos = segmentos.max(3);
        let anillos = anillos.max(2);

        let mut vertices = Vec::with_capacity(((segmentos + 1) * (anillos + 1)) as usize);
        for i in 0..=anillos {
            let v = i as f32 / anillos as f32;
            let theta = v * PI; // 0 = polo norte, PI = polo sur
            let (sen_t, cos_t) = theta.sin_cos();
            for j in 0..=segmentos {
                let u = j as f32 / segmentos as f32;
                let phi = u * TAU;
                let (sen_p, cos_p) = phi.sin_cos();
                let normal = Vec3::new(sen_t * cos_p, cos_t, sen_t * sen_p);
                vertices.push(Vertex3D {
                    posicion: (normal * radio).to_array(),
                    normal: normal.to_array(),
                    uv: [u, v],
                });
            }
        }

        let mut indices = Vec::with_capacity((segmentos * anillos * 6) as usize);
        for i in 0..anillos {
            for j in 0..segmentos {
                let a = i * (segmentos + 1) + j;
                let b = a + segmentos + 1;
                // En los polos un triángulo de cada par quedaría vacío (área cero): se omite.
                if i != 0 {
                    indices.extend_from_slice(&[a, a + 1, b]);
                }
                if i != anillos - 1 {
                    indices.extend_from_slice(&[a + 1, b + 1, b]);
                }
            }
        }

        Self { vertices, indices }
    }

    /// Añade un cuadrilátero (2 triángulos). `derecha` y `arriba` son los
    /// semiejes (media longitud) desde el `centro`.
    fn anadir_cara(&mut self, centro: Vec3, derecha: Vec3, arriba: Vec3, normal: Vec3) {
        let base = self.vertices.len() as u32;
        // Esquinas en sentido antihorario: abajo-izq, abajo-der, arriba-der, arriba-izq.
        let esquinas = [
            (-1.0, -1.0, 0.0, 1.0),
            (1.0, -1.0, 1.0, 1.0),
            (1.0, 1.0, 1.0, 0.0),
            (-1.0, 1.0, 0.0, 0.0),
        ];
        for (sx, sy, u, v) in esquinas {
            self.vertices.push(Vertex3D {
                posicion: (centro + derecha * sx + arriba * sy).to_array(),
                normal: normal.to_array(),
                uv: [u, v],
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Comprueba que los índices son válidos, que hay triángulos completos y
    /// que cada triángulo mira hacia fuera (su normal geométrica coincide con la del vértice).
    fn validar(datos: &MeshData) {
        assert_eq!(datos.indices.len() % 3, 0);
        for &i in &datos.indices {
            assert!((i as usize) < datos.vertices.len(), "índice fuera de rango");
        }
        for v in &datos.vertices {
            let n = Vec3::from_array(v.normal);
            assert!((n.length() - 1.0).abs() < 1e-4, "normal no unitaria");
        }
        for tri in datos.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(datos.vertices[tri[0] as usize].posicion);
            let p1 = Vec3::from_array(datos.vertices[tri[1] as usize].posicion);
            let p2 = Vec3::from_array(datos.vertices[tri[2] as usize].posicion);
            let n0 = Vec3::from_array(datos.vertices[tri[0] as usize].normal);
            let geometrica = (p1 - p0).cross(p2 - p0);
            assert!(geometrica.length() > 1e-9, "triángulo sin área");
            assert!(geometrica.dot(n0) > 0.0, "triángulo con el giro al revés");
        }
    }

    #[test]
    fn cubo_tiene_24_vertices_y_36_indices() {
        let c = MeshData::cube(2.0);
        assert_eq!(c.vertices.len(), 24);
        assert_eq!(c.indices.len(), 36);
        validar(&c);
        // Con lado 2 todos los vértices están a distancia 1 del origen en cada eje.
        for v in &c.vertices {
            assert!(v.posicion.iter().all(|x| x.abs() <= 1.0 + 1e-5));
        }
    }

    #[test]
    fn plano_mira_hacia_arriba() {
        let p = MeshData::plane(10.0, 4.0);
        assert_eq!(p.vertices.len(), 4);
        assert_eq!(p.indices.len(), 6);
        validar(&p);
        for v in &p.vertices {
            assert_eq!(v.normal, [0.0, 1.0, 0.0]);
            assert_eq!(v.posicion[1], 0.0);
            assert!((v.posicion[0].abs() - 5.0).abs() < 1e-5);
            assert!((v.posicion[2].abs() - 2.0).abs() < 1e-5);
        }
    }

    #[test]
    fn esfera_es_valida_y_tiene_el_radio_pedido() {
        let e = MeshData::sphere(1.5, 16, 8);
        // (16 + 1) * (8 + 1) vértices; 16 * 8 * 6 índices menos 2 * 16 * 3 de los polos.
        assert_eq!(e.vertices.len(), 153);
        assert_eq!(e.indices.len(), 16 * 8 * 6 - 2 * 16 * 3);
        validar(&e);
        for v in &e.vertices {
            assert!((Vec3::from_array(v.posicion).length() - 1.5).abs() < 1e-4);
        }
    }

    #[test]
    fn esfera_con_parametros_minimos_no_falla() {
        let e = MeshData::sphere(1.0, 0, 0); // se corrige a 3 segmentos y 2 anillos
        validar(&e);
    }

    #[test]
    fn el_vertice_mide_32_bytes() {
        assert_eq!(std::mem::size_of::<Vertex3D>(), 32);
    }
}
