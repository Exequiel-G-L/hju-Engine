//! Carga de modelos glTF 2.0 (`.gltf` y `.glb`).
//!
//! Qué se importa: las mallas de triángulos de la escena (posición, normal, uv e índices) y el
//! color base de su material. La transformación de cada nodo (mover, rotar, escalar) se "hornea"
//! en los vértices, así que el modelo queda listo para dibujar con un `Transform` neutro.
//!
//! Qué NO se importa todavía: texturas del material, animaciones, huesos ni cámaras/luces.
//! Convención: igual que el motor (Y arriba, mano derecha, triángulos antihorarios).

use std::path::Path;

use hju_core::glam::{Mat3, Mat4, Vec3};
use hju_render::{Color, Material, MaterialId, MeshData, MeshId, Renderer, Vertex3D};

use crate::error::AssetError;

/// Una malla importada: geometría y color base.
#[derive(Clone, Debug)]
pub struct GltfMesh {
    pub name: Option<String>,
    pub data: MeshData,
    /// Color base del material (RGBA lineal).
    pub base_color: [f32; 4],
}

/// Un modelo glTF: todas sus mallas, ya colocadas en el espacio del modelo.
#[derive(Clone, Debug, Default)]
pub struct GltfModel {
    pub meshes: Vec<GltfMesh>,
}

impl GltfModel {
    /// Esquinas mínima y máxima de la caja que contiene todo el modelo. `None` si no hay vértices.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut minimo = Vec3::splat(f32::INFINITY);
        let mut maximo = Vec3::splat(f32::NEG_INFINITY);
        let mut hay_vertices = false;
        for malla in &self.meshes {
            for v in &malla.data.vertices {
                let p = Vec3::from_array(v.posicion);
                minimo = minimo.min(p);
                maximo = maximo.max(p);
                hay_vertices = true;
            }
        }
        hay_vertices.then_some((minimo, maximo))
    }

    /// Sube todas las mallas a la GPU y crea un material por malla.
    /// Devuelve pares `(malla, material)` listos para usar en un `MeshRenderer`.
    pub fn upload(&self, renderer: &mut Renderer) -> Vec<(MeshId, MaterialId)> {
        self.meshes
            .iter()
            .map(|m| {
                let [r, g, b, a] = m.base_color;
                let malla = renderer.create_mesh(&m.data);
                let material = renderer
                    .create_material(&Material::new(Color::rgba(r, g, b, a)).with_specular(0.3, 32.0));
                (malla, material)
            })
            .collect()
    }
}

/// Lee un archivo `.gltf` o `.glb`.
pub fn load_gltf(ruta: impl AsRef<Path>) -> Result<GltfModel, AssetError> {
    let ruta = ruta.as_ref();
    let nombre = ruta.display().to_string();
    if !ruta.exists() {
        return Err(AssetError::File {
            path: nombre,
            reason: "el archivo no existe".to_string(),
        });
    }
    let (documento, buffers, _imagenes) = gltf::import(ruta).map_err(|e| AssetError::Gltf {
        path: nombre.clone(),
        reason: e.to_string(),
    })?;
    convertir(&documento, &buffers, &nombre)
}

/// Lee un modelo glTF que ya está en memoria (por ejemplo, incluido con `include_bytes!`).
/// Los datos deben estar dentro del propio archivo (formato `.glb` o `.gltf` con datos incrustados).
pub fn load_gltf_bytes(bytes: &[u8]) -> Result<GltfModel, AssetError> {
    let nombre = "<memoria>".to_string();
    let (documento, buffers, _imagenes) = gltf::import_slice(bytes).map_err(|e| AssetError::Gltf {
        path: nombre.clone(),
        reason: e.to_string(),
    })?;
    convertir(&documento, &buffers, &nombre)
}

fn convertir(
    documento: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    nombre: &str,
) -> Result<GltfModel, AssetError> {
    let mut mallas = Vec::new();

    let escena = documento
        .default_scene()
        .or_else(|| documento.scenes().next());
    match escena {
        Some(escena) => {
            for nodo in escena.nodes() {
                recorrer_nodo(&nodo, Mat4::IDENTITY, buffers, &mut mallas);
            }
        }
        // Sin escenas: tomamos todas las mallas tal cual, sin transformar.
        None => {
            for malla in documento.meshes() {
                anadir_malla(&malla, Mat4::IDENTITY, buffers, &mut mallas);
            }
        }
    }

    if mallas.is_empty() {
        return Err(AssetError::EmptyModel {
            path: nombre.to_string(),
        });
    }
    Ok(GltfModel { meshes: mallas })
}

/// Recorre el árbol de nodos acumulando la transformación de padres a hijos.
fn recorrer_nodo(
    nodo: &gltf::Node,
    matriz_padre: Mat4,
    buffers: &[gltf::buffer::Data],
    salida: &mut Vec<GltfMesh>,
) {
    let local = Mat4::from_cols_array_2d(&nodo.transform().matrix());
    let mundo = matriz_padre * local;
    if let Some(malla) = nodo.mesh() {
        anadir_malla(&malla, mundo, buffers, salida);
    }
    for hijo in nodo.children() {
        recorrer_nodo(&hijo, mundo, buffers, salida);
    }
}

/// Convierte cada primitiva de triángulos de una malla a `MeshData`, aplicando `matriz`.
fn anadir_malla(
    malla: &gltf::Mesh,
    matriz: Mat4,
    buffers: &[gltf::buffer::Data],
    salida: &mut Vec<GltfMesh>,
) {
    for primitiva in malla.primitives() {
        if primitiva.mode() != gltf::mesh::Mode::Triangles {
            continue; // puntos, líneas y tiras no se soportan todavía
        }
        let lector = primitiva.reader(|buffer| Some(&buffers[buffer.index()]));

        let Some(posiciones) = lector.read_positions() else {
            continue;
        };
        let posiciones: Vec<Vec3> = posiciones.map(Vec3::from_array).collect();

        let mut indices: Vec<u32> = match lector.read_indices() {
            Some(i) => i.into_u32().collect(),
            None => (0..posiciones.len() as u32).collect(),
        };
        // Primitivas rotas: sin triángulos o con índices fuera de rango.
        if indices.len() < 3 || indices.iter().any(|&i| i as usize >= posiciones.len()) {
            continue;
        }
        indices.truncate(indices.len() / 3 * 3);

        // Colocamos los vértices en el espacio del modelo.
        let posiciones: Vec<Vec3> = posiciones
            .iter()
            .map(|&p| matriz.transform_point3(p))
            .collect();

        // Si la transformación es un espejo, los triángulos quedarían al revés: los volteamos.
        if matriz.determinant() < 0.0 {
            for triangulo in indices.chunks_exact_mut(3) {
                triangulo.swap(1, 2);
            }
        }

        let normales: Vec<Vec3> = match lector.read_normals() {
            Some(n) => {
                let matriz_normales = matriz_de_normales(matriz);
                n.map(|n| (matriz_normales * Vec3::from_array(n)).normalize_or_zero())
                    .collect()
            }
            None => calcular_normales(&posiciones, &indices),
        };
        let uvs: Vec<[f32; 2]> = match lector.read_tex_coords(0) {
            Some(uv) => uv.into_f32().collect(),
            None => vec![[0.0, 0.0]; posiciones.len()],
        };
        // Los atributos deben tener un valor por vértice.
        if normales.len() != posiciones.len() || uvs.len() != posiciones.len() {
            continue;
        }

        let vertices = posiciones
            .iter()
            .zip(&normales)
            .zip(&uvs)
            .map(|((p, n), uv)| Vertex3D {
                posicion: p.to_array(),
                normal: n.to_array(),
                uv: *uv,
            })
            .collect();

        salida.push(GltfMesh {
            name: malla.name().map(str::to_owned),
            data: MeshData { vertices, indices },
            base_color: primitiva
                .material()
                .pbr_metallic_roughness()
                .base_color_factor(),
        });
    }
}

/// Matriz para transformar normales (inversa transpuesta). Si no se puede invertir, no gira nada.
fn matriz_de_normales(matriz: Mat4) -> Mat3 {
    let m = Mat3::from_mat4(matriz);
    if m.determinant().abs() < 1e-12 {
        Mat3::IDENTITY
    } else {
        m.inverse().transpose()
    }
}

/// Calcula normales suaves: cada vértice recibe el promedio (ponderado por área) de sus triángulos.
pub(crate) fn calcular_normales(posiciones: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normales = vec![Vec3::ZERO; posiciones.len()];
    for triangulo in indices.chunks_exact(3) {
        let (a, b, c) = (
            triangulo[0] as usize,
            triangulo[1] as usize,
            triangulo[2] as usize,
        );
        // El producto cruzado mide el doble del área, así que los triángulos grandes pesan más.
        let cruz = (posiciones[b] - posiciones[a]).cross(posiciones[c] - posiciones[a]);
        normales[a] += cruz;
        normales[b] += cruz;
        normales[c] += cruz;
    }
    for n in &mut normales {
        // Vértices sin triángulos o degenerados: normal hacia arriba por defecto.
        *n = n.try_normalize().unwrap_or(Vec3::Y);
    }
    normales
}

#[cfg(test)]
mod tests {
    use super::*;

    /// glTF mínimo: un triángulo (0,0,0), (1,0,0), (0,1,0) con datos incrustados.
    /// `EXTRA_NODO` permite añadir transformaciones al nodo.
    const PLANTILLA: &str = r#"{"asset":{"version":"2.0"},
        "scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0 EXTRA_NODO}],
        "meshes":[{"name":"triangulo","primitives":[{"attributes":{"POSITION":0},"indices":1,"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.2,0.4,0.8,1.0]}}],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],
        "bufferViews":[
            {"buffer":0,"byteOffset":0,"byteLength":36},
            {"buffer":0,"byteOffset":36,"byteLength":6}],
        "buffers":[{"byteLength":42,"uri":"data:application/octet-stream;base64,DATOS_B64"}]}"#;

    const DATOS_B64: &str = "AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAABAAIA";

    fn gltf_triangulo(extra_nodo: &str) -> Vec<u8> {
        PLANTILLA
            .replace("EXTRA_NODO", extra_nodo)
            .replace("DATOS_B64", DATOS_B64)
            .into_bytes()
    }

    fn cerca(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn se_importa_un_triangulo_con_su_color() {
        let modelo = load_gltf_bytes(&gltf_triangulo("")).unwrap();
        assert_eq!(modelo.meshes.len(), 1);
        let malla = &modelo.meshes[0];
        assert_eq!(malla.name.as_deref(), Some("triangulo"));
        assert_eq!(malla.data.vertices.len(), 3);
        assert_eq!(malla.data.indices, vec![0, 1, 2]);
        assert_eq!(malla.base_color, [0.2, 0.4, 0.8, 1.0]);
    }

    #[test]
    fn sin_normales_se_calculan_mirando_hacia_fuera() {
        let modelo = load_gltf_bytes(&gltf_triangulo("")).unwrap();
        for v in &modelo.meshes[0].data.vertices {
            assert!(cerca(Vec3::from_array(v.normal), Vec3::Z));
        }
    }

    #[test]
    fn la_transformacion_del_nodo_se_hornea_en_los_vertices() {
        let modelo = load_gltf_bytes(&gltf_triangulo(r#","translation":[10,0,0]"#)).unwrap();
        let xs: Vec<f32> = modelo.meshes[0]
            .data
            .vertices
            .iter()
            .map(|v| v.posicion[0])
            .collect();
        assert_eq!(xs, vec![10.0, 11.0, 10.0]);
    }

    #[test]
    fn un_nodo_en_espejo_voltea_los_triangulos_y_la_normal_sigue_hacia_fuera() {
        let modelo = load_gltf_bytes(&gltf_triangulo(r#","scale":[-1,1,1]"#)).unwrap();
        let malla = &modelo.meshes[0];
        // Los índices se voltearon...
        assert_eq!(malla.data.indices, vec![0, 2, 1]);
        // ...y la normal calculada sigue mirando hacia +Z.
        for v in &malla.data.vertices {
            assert!(cerca(Vec3::from_array(v.normal), Vec3::Z));
        }
    }

    #[test]
    fn los_limites_abarcan_todo_el_modelo() {
        let modelo = load_gltf_bytes(&gltf_triangulo(r#","translation":[10,0,0]"#)).unwrap();
        let (minimo, maximo) = modelo.bounds().unwrap();
        assert!(cerca(minimo, Vec3::new(10.0, 0.0, 0.0)));
        assert!(cerca(maximo, Vec3::new(11.0, 1.0, 0.0)));
        assert!(GltfModel::default().bounds().is_none());
    }

    #[test]
    fn datos_que_no_son_gltf_dan_error_de_gltf() {
        let resultado = load_gltf_bytes(b"esto no es un modelo");
        assert!(matches!(resultado, Err(AssetError::Gltf { .. })));
    }

    #[test]
    fn un_archivo_inexistente_da_error_de_archivo() {
        let resultado = load_gltf("no_existe_este_modelo.glb");
        assert!(matches!(resultado, Err(AssetError::File { .. })));
    }

    #[test]
    fn las_normales_de_un_cuadrado_apuntan_hacia_arriba() {
        // Dos triángulos en el plano XZ, antihorarios vistos desde +Y.
        let posiciones = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
        ];
        let normales = calcular_normales(&posiciones, &[0, 1, 2, 0, 2, 3]);
        for n in normales {
            assert!(cerca(n, Vec3::Y));
        }
    }

    #[test]
    fn un_vertice_sin_triangulos_recibe_normal_por_defecto() {
        let normales = calcular_normales(&[Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ONE], &[0, 1, 2]);
        assert!(cerca(normales[3], Vec3::Y));
    }
}
