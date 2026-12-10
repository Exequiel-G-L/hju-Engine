//! Escenas como datos: capturar el mundo (o parte de él) y volver a crearlo.
//!
//! - `SceneData::capture_world` guarda TODAS las entidades vivas.
//! - `SceneData::capture_tree` guarda una entidad y sus descendientes (un "prefab").
//! - `SceneData::instantiate` crea las entidades en un mundo. Se puede llamar muchas veces
//!   con los mismos datos: cada llamada crea entidades nuevas e independientes
//!   (así funcionan los prefabs: "instanciar" = cargar de nuevo).
//! - `to_json` / `from_json` convierten a texto. La lectura y escritura de archivos la hace el
//!   código que usa esto.
//!
//! Qué se guarda: los componentes registrados en el `ComponentRegistry`, el nombre y la jerarquía.
//! Qué NO: componentes sin registrar (por ejemplo, referencias a recursos de GPU).

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ecs::{Entity, World};
use crate::hierarchy::HierarchyError;
use crate::registry::ComponentRegistry;

/// Versión del formato de escena que entiende este motor.
pub const SCENE_VERSION: u32 = 1;

fn version_actual() -> u32 {
    SCENE_VERSION
}

/// Una escena: la lista de entidades con sus componentes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneData {
    #[serde(default = "version_actual")]
    pub version: u32,
    #[serde(default)]
    pub entities: Vec<EntityData>,
}

/// Una entidad guardada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityData {
    /// Identificador DENTRO del archivo (sirve para que `parent` apunte a otra entidad).
    pub id: u32,
    /// Identificador de la entidad padre, si tiene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// Componentes por nombre, en JSON.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub components: BTreeMap<String, Value>,
}

/// Qué pasó al crear una escena en un mundo.
#[derive(Debug, Default)]
pub struct LoadReport {
    /// Las entidades creadas, en el mismo orden que `SceneData::entities`.
    pub entities: Vec<Entity>,
    /// Nombres de componentes del archivo que este motor no conoce (se ignoraron).
    pub unknown_components: Vec<String>,
}

/// Por qué falló leer o crear una escena.
#[derive(Debug)]
pub enum SceneError {
    /// El texto JSON está mal escrito.
    Json(String),
    /// La escena se guardó con una versión más nueva del motor.
    NewerVersion { found: u32, supported: u32 },
    /// Dos entidades usan el mismo `id`.
    DuplicateId(u32),
    /// Una entidad dice ser hija de sí misma.
    SelfParent(u32),
    /// Una entidad apunta a un padre que no está en el archivo.
    UnknownParent { entity: u32, parent: u32 },
    /// La jerarquía forma un ciclo.
    Cycle(u32),
    /// Un componente no tiene el formato esperado.
    InvalidComponent {
        entity: u32,
        component: String,
        reason: String,
    },
    /// Falló al enlazar la jerarquía.
    Hierarchy(HierarchyError),
    /// El prefab no tiene ninguna entidad raíz (sin padre).
    EmptyPrefab,
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneError::Json(motivo) => write!(f, "escena mal escrita: {motivo}"),
            SceneError::NewerVersion { found, supported } => write!(
                f,
                "la escena es de la versión {found} y este motor solo entiende hasta la {supported}"
            ),
            SceneError::DuplicateId(id) => write!(f, "hay dos entidades con el id {id}"),
            SceneError::SelfParent(id) => write!(f, "la entidad {id} es hija de sí misma"),
            SceneError::UnknownParent { entity, parent } => {
                write!(f, "la entidad {entity} tiene como padre a la {parent}, que no existe")
            }
            SceneError::Cycle(id) => write!(f, "la jerarquía de la entidad {id} forma un ciclo"),
            SceneError::InvalidComponent {
                entity,
                component,
                reason,
            } => write!(
                f,
                "el componente '{component}' de la entidad {entity} no es válido: {reason}"
            ),
            SceneError::Hierarchy(e) => write!(f, "no se pudo enlazar la jerarquía: {e}"),
            SceneError::EmptyPrefab => write!(f, "el prefab no tiene ninguna entidad raíz"),
        }
    }
}

impl std::error::Error for SceneError {}

impl SceneData {
    /// Guarda todas las entidades vivas del mundo.
    pub fn capture_world(mundo: &World, registro: &ComponentRegistry) -> Self {
        Self::capture_entities(mundo, registro, &mundo.entities())
    }

    /// Guarda una entidad y todos sus descendientes. La entidad raíz queda sin padre en los datos.
    pub fn capture_tree(mundo: &World, registro: &ComponentRegistry, raiz: Entity) -> Self {
        let mut entidades = Vec::new();
        let mut pendientes = vec![raiz];
        while let Some(actual) = pendientes.pop() {
            if !mundo.is_alive(actual) {
                continue;
            }
            entidades.push(actual);
            pendientes.extend(mundo.children_of(actual));
        }
        Self::capture_entities(mundo, registro, &entidades)
    }

    /// Guarda las entidades indicadas (las muertas y las repetidas se ignoran).
    /// Si el padre de una entidad no está en la lista, esa entidad queda sin padre.
    pub fn capture_entities(mundo: &World, registro: &ComponentRegistry, entidades: &[Entity]) -> Self {
        let mut vistas = HashSet::new();
        let vivas: Vec<Entity> = entidades
            .iter()
            .copied()
            .filter(|&e| mundo.is_alive(e) && vistas.insert(e))
            .collect();
        let id_de: HashMap<Entity, u32> = vivas
            .iter()
            .enumerate()
            .map(|(i, &e)| (e, i as u32))
            .collect();

        let mut guardadas = Vec::with_capacity(vivas.len());
        for (i, &entidad) in vivas.iter().enumerate() {
            let mut componentes = BTreeMap::new();
            registro.serialize_all(mundo, entidad, &mut componentes);
            let parent = mundo
                .parent_of(entidad)
                .and_then(|padre| id_de.get(&padre).copied());
            guardadas.push(EntityData {
                id: i as u32,
                parent,
                components: componentes,
            });
        }
        Self {
            version: SCENE_VERSION,
            entities: guardadas,
        }
    }

    /// Crea en `mundo` las entidades de la escena (siempre entidades nuevas).
    ///
    /// Es "todo o nada": antes de crear nada se comprueban la versión, los ids, la jerarquía y
    /// que cada componente sea válido. Si algo falla, el mundo queda tal como estaba.
    /// Los componentes desconocidos no son un error: se ignoran y se listan en el informe.
    pub fn instantiate(
        &self,
        mundo: &mut World,
        registro: &ComponentRegistry,
    ) -> Result<LoadReport, SceneError> {
        if self.version > SCENE_VERSION {
            return Err(SceneError::NewerVersion {
                found: self.version,
                supported: SCENE_VERSION,
            });
        }

        // --- Validación: ids únicos ---
        let mut posicion_de: HashMap<u32, usize> = HashMap::with_capacity(self.entities.len());
        for (i, e) in self.entities.iter().enumerate() {
            if posicion_de.insert(e.id, i).is_some() {
                return Err(SceneError::DuplicateId(e.id));
            }
        }
        // --- Validación: padres existentes y sin ciclos ---
        for e in &self.entities {
            if let Some(padre) = e.parent {
                if padre == e.id {
                    return Err(SceneError::SelfParent(e.id));
                }
                if !posicion_de.contains_key(&padre) {
                    return Err(SceneError::UnknownParent {
                        entity: e.id,
                        parent: padre,
                    });
                }
            }
        }
        for e in &self.entities {
            let mut actual = e;
            let mut pasos = 0;
            while let Some(padre) = actual.parent {
                pasos += 1;
                if pasos > self.entities.len() {
                    return Err(SceneError::Cycle(e.id));
                }
                actual = &self.entities[posicion_de[&padre]];
            }
        }

        // --- Validación: convertir todos los componentes sin tocar el mundo ---
        let mut desconocidos = BTreeSet::new();
        let mut preparados: Vec<Vec<(usize, Box<dyn Any>)>> = Vec::with_capacity(self.entities.len());
        for e in &self.entities {
            let mut lista = Vec::new();
            for (nombre, valor) in &e.components {
                match registro.index_of(nombre) {
                    None => {
                        desconocidos.insert(nombre.clone());
                    }
                    Some(indice) => match registro.parse(indice, valor) {
                        Ok(componente) => lista.push((indice, componente)),
                        Err(motivo) => {
                            return Err(SceneError::InvalidComponent {
                                entity: e.id,
                                component: nombre.clone(),
                                reason: motivo,
                            })
                        }
                    },
                }
            }
            preparados.push(lista);
        }

        // --- Todo es válido: ahora sí se crea ---
        let mut creadas = Vec::with_capacity(self.entities.len());
        for lista in preparados {
            let entidad = mundo.spawn();
            for (indice, componente) in lista {
                registro.insert_boxed(indice, mundo, entidad, componente);
            }
            creadas.push(entidad);
        }
        for (i, e) in self.entities.iter().enumerate() {
            if let Some(padre) = e.parent {
                let padre = creadas[posicion_de[&padre]];
                mundo
                    .set_parent(creadas[i], padre)
                    .map_err(SceneError::Hierarchy)?;
            }
        }

        Ok(LoadReport {
            entities: creadas,
            unknown_components: desconocidos.into_iter().collect(),
        })
    }

    /// Convierte la escena a texto JSON legible.
    pub fn to_json(&self) -> Result<String, SceneError> {
        serde_json::to_string_pretty(self).map_err(|e| SceneError::Json(e.to_string()))
    }

    /// Lee una escena desde texto JSON.
    pub fn from_json(texto: &str) -> Result<Self, SceneError> {
        serde_json::from_str(texto).map_err(|e| SceneError::Json(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Light, Name, Transform};
    use crate::glam::Vec3;

    fn registro() -> ComponentRegistry {
        ComponentRegistry::with_core_components()
    }

    /// Un jugador con un casco hijo (con luz).
    fn mundo_de_prueba() -> (World, Entity, Entity) {
        let mut mundo = World::new();
        let jugador = mundo.spawn();
        mundo.insert(jugador, Name::new("Jugador"));
        mundo.insert(jugador, Transform::from_xyz(1.0, 2.0, 3.0));
        let casco = mundo.spawn();
        mundo.insert(casco, Name::new("Casco"));
        mundo.insert(casco, Transform::from_xyz(0.0, 0.6, 0.0));
        mundo.insert(casco, Light::point(Vec3::new(1.0, 0.5, 0.25), 2.0, 8.0));
        mundo.set_parent(casco, jugador).unwrap();
        (mundo, jugador, casco)
    }

    fn nombre(mundo: &World, e: Entity) -> String {
        mundo.with::<Name, _>(e, |n| n.0.clone()).unwrap()
    }

    #[test]
    fn guardar_y_cargar_conserva_componentes_y_jerarquia() {
        let (mundo, _, _) = mundo_de_prueba();
        let datos = SceneData::capture_world(&mundo, &registro());

        let mut destino = World::new();
        let informe = datos.instantiate(&mut destino, &registro()).unwrap();
        assert_eq!(informe.entities.len(), 2);
        assert!(informe.unknown_components.is_empty());

        let jugador = informe.entities[0];
        let casco = informe.entities[1];
        assert_eq!(nombre(&destino, jugador), "Jugador");
        assert_eq!(nombre(&destino, casco), "Casco");
        assert_eq!(destino.parent_of(casco), Some(jugador));
        assert_eq!(destino.children_of(jugador), vec![casco]);
        assert_eq!(
            destino.get_copy::<Transform>(jugador),
            Some(Transform::from_xyz(1.0, 2.0, 3.0))
        );
        assert_eq!(
            destino.get_copy::<Light>(casco),
            Some(Light::point(Vec3::new(1.0, 0.5, 0.25), 2.0, 8.0))
        );
    }

    #[test]
    fn ida_y_vuelta_por_texto_json_da_los_mismos_datos() {
        let (mundo, _, _) = mundo_de_prueba();
        let datos = SceneData::capture_world(&mundo, &registro());
        let texto = datos.to_json().unwrap();
        assert_eq!(SceneData::from_json(&texto).unwrap(), datos);
    }

    #[test]
    fn el_texto_json_usa_numeros_cortos() {
        let (mundo, _, _) = mundo_de_prueba();
        let texto = SceneData::capture_world(&mundo, &registro()).to_json().unwrap();
        assert!(texto.contains("0.6"), "{texto}");
        assert!(!texto.contains("0.60000"), "{texto}");
    }

    #[test]
    fn capture_tree_guarda_solo_el_subarbol() {
        let (mut mundo, jugador, casco) = mundo_de_prueba();
        let ajeno = mundo.spawn();
        mundo.insert(ajeno, Name::new("Ajeno"));

        // Guardar solo el casco: su padre queda fuera, así que no tendrá padre en los datos.
        let datos = SceneData::capture_tree(&mundo, &registro(), casco);
        assert_eq!(datos.entities.len(), 1);
        assert_eq!(datos.entities[0].parent, None);

        // Guardar el jugador incluye al casco pero no al ajeno.
        let datos = SceneData::capture_tree(&mundo, &registro(), jugador);
        assert_eq!(datos.entities.len(), 2);
    }

    #[test]
    fn instanciar_dos_veces_crea_entidades_independientes() {
        let (mundo, jugador, _) = mundo_de_prueba();
        let prefab = SceneData::capture_tree(&mundo, &registro(), jugador);

        let mut destino = World::new();
        let a = prefab.instantiate(&mut destino, &registro()).unwrap();
        let b = prefab.instantiate(&mut destino, &registro()).unwrap();
        assert_eq!(destino.entity_count(), 4);
        assert_ne!(a.entities[0], b.entities[0]);
        // Cada casco es hijo de SU jugador.
        assert_eq!(destino.parent_of(a.entities[1]), Some(a.entities[0]));
        assert_eq!(destino.parent_of(b.entities[1]), Some(b.entities[0]));
    }

    #[test]
    fn las_entidades_muertas_no_se_guardan() {
        let (mut mundo, _, casco) = mundo_de_prueba();
        mundo.despawn(casco);
        let datos = SceneData::capture_world(&mundo, &registro());
        assert_eq!(datos.entities.len(), 1);
    }

    #[test]
    fn un_componente_desconocido_se_ignora_y_se_informa() {
        let texto = r#"{"entities":[{"id":0,"components":{"Name":"Algo","Volador":{"alas":2}}}]}"#;
        let datos = SceneData::from_json(texto).unwrap();
        let mut mundo = World::new();
        let informe = datos.instantiate(&mut mundo, &registro()).unwrap();
        assert_eq!(informe.unknown_components, vec!["Volador".to_string()]);
        assert_eq!(nombre(&mundo, informe.entities[0]), "Algo");
    }

    #[test]
    fn un_componente_invalido_no_deja_nada_a_medias() {
        let texto = r#"{"entities":[
            {"id":0,"components":{"Name":"Bueno"}},
            {"id":1,"components":{"Transform":{"position":"roto"}}}
        ]}"#;
        let datos = SceneData::from_json(texto).unwrap();
        let mut mundo = World::new();
        let error = datos.instantiate(&mut mundo, &registro()).unwrap_err();
        assert!(matches!(error, SceneError::InvalidComponent { entity: 1, .. }));
        assert_eq!(mundo.entity_count(), 0);
    }

    #[test]
    fn los_campos_omitidos_toman_su_valor_por_defecto() {
        let texto = r#"{"entities":[{"id":0,"components":{"Transform":{"position":[1,2,3]}}}]}"#;
        let datos = SceneData::from_json(texto).unwrap();
        let mut mundo = World::new();
        let informe = datos.instantiate(&mut mundo, &registro()).unwrap();
        let t = mundo.get_copy::<Transform>(informe.entities[0]).unwrap();
        assert_eq!(t.position, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(t.scale, Vec3::ONE);
    }

    #[test]
    fn ids_repetidos_padres_inexistentes_y_ciclos_se_rechazan() {
        let mut mundo = World::new();

        let repetidos = SceneData::from_json(r#"{"entities":[{"id":0},{"id":0}]}"#).unwrap();
        assert!(matches!(
            repetidos.instantiate(&mut mundo, &registro()),
            Err(SceneError::DuplicateId(0))
        ));

        let sin_padre = SceneData::from_json(r#"{"entities":[{"id":0,"parent":9}]}"#).unwrap();
        assert!(matches!(
            sin_padre.instantiate(&mut mundo, &registro()),
            Err(SceneError::UnknownParent { entity: 0, parent: 9 })
        ));

        let propio = SceneData::from_json(r#"{"entities":[{"id":0,"parent":0}]}"#).unwrap();
        assert!(matches!(
            propio.instantiate(&mut mundo, &registro()),
            Err(SceneError::SelfParent(0))
        ));

        let ciclo = SceneData::from_json(
            r#"{"entities":[{"id":0,"parent":1},{"id":1,"parent":0}]}"#,
        )
        .unwrap();
        assert!(matches!(
            ciclo.instantiate(&mut mundo, &registro()),
            Err(SceneError::Cycle(_))
        ));
        assert_eq!(mundo.entity_count(), 0);
    }

    #[test]
    fn una_version_mas_nueva_se_rechaza() {
        let datos = SceneData::from_json(r#"{"version":999,"entities":[]}"#).unwrap();
        let mut mundo = World::new();
        assert!(matches!(
            datos.instantiate(&mut mundo, &registro()),
            Err(SceneError::NewerVersion { found: 999, .. })
        ));
    }

    #[test]
    fn texto_que_no_es_json_da_error() {
        assert!(matches!(
            SceneData::from_json("esto no es una escena"),
            Err(SceneError::Json(_))
        ));
    }

    #[test]
    fn el_mundo_lista_solo_las_entidades_vivas() {
        let mut mundo = World::new();
        let a = mundo.spawn();
        let b = mundo.spawn();
        let c = mundo.spawn();
        mundo.despawn(b);
        assert_eq!(mundo.entities(), vec![a, c]);
    }
}
