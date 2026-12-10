//! Escenas y prefabs de H J U Engine.
//!
//! Piezas:
//! - `MeshRendererAsset` / `SpriteAsset` (en `refs`): componentes guardables que describen
//!   mallas, materiales y sprites con datos (forma, color, ruta de archivo).
//! - `register_components`: los registra en el `ComponentRegistry` para poder guardarlos y cargarlos.
//! - `AssetResolver`: crea los recursos de GPU y añade `MeshRenderer` / `SpriteRenderer` a las entidades.
//! - `read_scene` / `write_scene`: archivos JSON de escena o de prefab.
//!
//! Flujo típico para cargar una escena:
//! ```text
//! let datos = read_scene("escena.json")?;
//! let informe = datos.instantiate(&mut mundo, &registro)?;   // crea las entidades
//! resolvedor.resolve(&mut mundo, &mut renderer, carpeta);    // crea mallas, materiales y texturas
//! ```
//! Un prefab es exactamente lo mismo: `SceneData::capture_tree` guarda una entidad con sus hijos,
//! y se instancia cuantas veces quieras con `instantiate`.

mod io;
mod refs;
mod resolver;

use hju_core::registry::ComponentRegistry;

pub use io::{read_scene, write_scene, SceneFileError};
pub use refs::{MaterialRef, MeshRef, MeshRendererAsset, SpriteAsset};
pub use resolver::{AssetResolver, ResolveError, ResolveReport};

/// Registra `MeshRendererAsset` y `SpriteAsset` para poder guardarlos y cargarlos en escenas.
pub fn register_components(registro: &mut ComponentRegistry) {
    registro.register::<MeshRendererAsset>("MeshRendererAsset");
    registro.register::<SpriteAsset>("SpriteAsset");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::{multiplicar_colores, primitiva};
    use hju_core::prelude::*;

    fn registro() -> ComponentRegistry {
        let mut registro = ComponentRegistry::with_core_components();
        register_components(&mut registro);
        registro
    }

    fn cargar_json(texto: &str) -> (World, Vec<Entity>) {
        let datos = SceneData::from_json(texto).unwrap();
        let mut mundo = World::new();
        let informe = datos.instantiate(&mut mundo, &registro()).unwrap();
        (mundo, informe.entities)
    }

    #[test]
    fn los_componentes_de_recursos_estan_registrados() {
        let registro = registro();
        assert!(registro.is_registered("MeshRendererAsset"));
        assert!(registro.is_registered("SpriteAsset"));
    }

    #[test]
    fn un_cubo_rojo_escrito_a_mano_se_carga_con_valores_por_defecto() {
        let (mundo, e) = cargar_json(
            r#"{"entities":[{"id":0,"components":{"MeshRendererAsset":
                {"mesh":{"Cube":{"side":2.0}},"material":{"color":[1,0,0,1]}}}}]}"#,
        );
        let datos = mundo.with::<MeshRendererAsset, _>(e[0], |d| d.clone()).unwrap();
        assert_eq!(datos.mesh, MeshRef::Cube { side: 2.0 });
        assert_eq!(datos.material.color, [1.0, 0.0, 0.0, 1.0]);
        // Lo omitido toma su valor por defecto.
        assert_eq!(datos.material.specular, 0.3);
        assert_eq!(datos.material.shininess, 32.0);
        assert!(datos.material.texture.is_none());
    }

    #[test]
    fn el_material_se_puede_omitir_por_completo() {
        let (mundo, e) = cargar_json(
            r#"{"entities":[{"id":0,"components":{"MeshRendererAsset":{"mesh":{"Plane":{"width":4,"depth":4}}}}}]}"#,
        );
        let datos = mundo.with::<MeshRendererAsset, _>(e[0], |d| d.clone()).unwrap();
        assert_eq!(datos.material, MaterialRef::default());
    }

    #[test]
    fn la_esfera_usa_resolucion_por_defecto_y_el_gltf_la_parte_cero() {
        let (mundo, e) = cargar_json(
            r#"{"entities":[
                {"id":0,"components":{"MeshRendererAsset":{"mesh":{"Sphere":{"radius":1.5}}}}},
                {"id":1,"components":{"MeshRendererAsset":{"mesh":{"Gltf":{"path":"modelos/arbol.glb"}}}}}
            ]}"#,
        );
        let esfera = mundo.with::<MeshRendererAsset, _>(e[0], |d| d.mesh.clone()).unwrap();
        assert_eq!(
            esfera,
            MeshRef::Sphere {
                radius: 1.5,
                segments: 32,
                rings: 16
            }
        );
        let modelo = mundo.with::<MeshRendererAsset, _>(e[1], |d| d.mesh.clone()).unwrap();
        assert_eq!(
            modelo,
            MeshRef::Gltf {
                path: "modelos/arbol.glb".to_string(),
                part: 0
            }
        );
    }

    #[test]
    fn un_sprite_hace_ida_y_vuelta_por_json() {
        let registro = registro();
        let mut mundo = World::new();
        let e = mundo.spawn();
        let original = SpriteAsset {
            texture: Some("imagenes/heroe.png".to_string()),
            size: [2.0, 3.0],
            color: [1.0, 0.5, 0.25, 1.0],
            z: 5.0,
        };
        mundo.insert(e, original.clone());

        let texto = SceneData::capture_world(&mundo, &registro).to_json().unwrap();
        let datos = SceneData::from_json(&texto).unwrap();
        let mut destino = World::new();
        let informe = datos.instantiate(&mut destino, &registro).unwrap();
        let cargado = destino.with::<SpriteAsset, _>(informe.entities[0], |d| d.clone());
        assert_eq!(cargado, Some(original));
    }

    #[test]
    fn un_material_con_textura_hace_ida_y_vuelta() {
        let registro = registro();
        let mut mundo = World::new();
        let e = mundo.spawn();
        let original = MeshRendererAsset::new(
            MeshRef::Plane {
                width: 10.0,
                depth: 10.0,
            },
            MaterialRef::color(0.8, 0.8, 0.8)
                .with_texture("texturas/suelo.png")
                .with_specular(0.1, 8.0),
        );
        mundo.insert(e, original.clone());

        let texto = SceneData::capture_world(&mundo, &registro).to_json().unwrap();
        let mut destino = World::new();
        let informe = SceneData::from_json(&texto)
            .unwrap()
            .instantiate(&mut destino, &registro)
            .unwrap();
        let cargado = destino.with::<MeshRendererAsset, _>(informe.entities[0], |d| d.clone());
        assert_eq!(cargado, Some(original));
    }

    #[test]
    fn el_componente_ya_resuelto_no_se_guarda() {
        // `MeshRenderer` (con ids de GPU) no está registrado: nunca debe llegar al archivo.
        let registro = registro();
        assert!(!registro.is_registered("MeshRenderer"));
        assert!(!registro.is_registered("SpriteRenderer"));
    }

    #[test]
    fn las_formas_basicas_generan_mallas_validas_y_el_gltf_no() {
        let cubo = primitiva(&MeshRef::Cube { side: 2.0 }).unwrap();
        assert_eq!(cubo.vertices.len(), 24);
        let plano = primitiva(&MeshRef::Plane {
            width: 1.0,
            depth: 1.0,
        })
        .unwrap();
        assert_eq!(plano.indices.len(), 6);
        assert!(primitiva(&MeshRef::Sphere {
            radius: 1.0,
            segments: 8,
            rings: 4
        })
        .is_some());
        assert!(primitiva(&MeshRef::Gltf {
            path: "a.glb".to_string(),
            part: 0
        })
        .is_none());
    }

    #[test]
    fn el_color_del_modelo_se_multiplica_por_el_del_material() {
        assert_eq!(
            multiplicar_colores([1.0, 0.5, 0.0, 1.0], [0.5, 0.5, 1.0, 1.0]),
            [0.5, 0.25, 0.0, 1.0]
        );
    }

    #[test]
    fn un_archivo_de_escena_se_guarda_y_se_lee() {
        let registro = registro();
        let mut mundo = World::new();
        let e = mundo.spawn();
        mundo.insert(e, Name::new("Suelo"));
        mundo.insert(e, Transform::from_xyz(1.0, 2.0, 3.0));
        mundo.insert(
            e,
            MeshRendererAsset::new(
                MeshRef::Cube { side: 1.0 },
                MaterialRef::color(0.2, 0.4, 0.6),
            ),
        );
        let datos = SceneData::capture_world(&mundo, &registro);

        let ruta = std::env::temp_dir().join(format!("hju-engine_escena_{}.json", std::process::id()));
        write_scene(&ruta, &datos).unwrap();
        let leida = read_scene(&ruta).unwrap();
        let _ = std::fs::remove_file(&ruta);
        assert_eq!(leida, datos);
    }

    #[test]
    fn un_archivo_inexistente_o_mal_escrito_da_error() {
        assert!(matches!(
            read_scene("no_existe_esta_escena.json"),
            Err(SceneFileError::Io { .. })
        ));

        let ruta = std::env::temp_dir().join(format!("hju-engine_rota_{}.json", std::process::id()));
        std::fs::write(&ruta, "esto no es json").unwrap();
        let resultado = read_scene(&ruta);
        let _ = std::fs::remove_file(&ruta);
        assert!(matches!(resultado, Err(SceneFileError::Scene { .. })));
    }
}
