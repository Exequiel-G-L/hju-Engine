//! Capa `GameObject`: el vocabulario de Unity sobre el ECS.
//!
//! Por dentro, un `GameObject` es una entidad del ECS (los datos siguen contiguos en memoria y
//! las consultas siguen siendo rápidas). Por fuera, tiene el vocabulario que conoce quien viene de
//! Unity: nombre, etiqueta (tag), activo/inactivo, hijos, buscar, instanciar y destruir.
//!
//! ```
//! use hju_core::prelude::*;
//! let mut mundo = World::new();
//! let jugador = mundo.create_game_object("Jugador");
//! jugador.set_tag(&mut mundo, "Player");
//! let casco = mundo.create_game_object("Casco");
//! casco.set_parent(&mut mundo, Some(jugador)).unwrap();
//!
//! assert_eq!(mundo.find("Casco"), Some(casco));
//! assert_eq!(mundo.find_with_tag("Player"), Some(jugador));
//! jugador.set_active(&mut mundo, false);
//! assert!(!casco.active_in_hierarchy(&mundo)); // los hijos se desactivan con el padre
//! mundo.destroy(jugador);                      // destruye también al casco
//! assert_eq!(mundo.find("Casco"), None);
//! ```
//!
//! Como en Rust no se puede guardar una referencia al mundo dentro del objeto, los métodos reciben
//! el `World` como primer argumento.

use glam::Vec3;

use crate::components::{Active, Name, Tag, Transform};
use crate::ecs::{Entity, World};
use crate::hierarchy::HierarchyError;
use crate::registry::ComponentRegistry;
use crate::scene::{SceneData, SceneError};

/// Un objeto del juego: una entidad con vocabulario de Unity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GameObject(Entity);

impl GameObject {
    /// La entidad que hay detrás (para usar la API del ECS directamente).
    pub fn entity(self) -> Entity {
        self.0
    }

    /// ¿Sigue existiendo (no fue destruido)?
    pub fn is_alive(self, mundo: &World) -> bool {
        mundo.is_alive(self.0)
    }

    // ---- Identidad ----

    /// Su nombre (cadena vacía si no tiene).
    pub fn name(self, mundo: &World) -> String {
        mundo
            .with::<Name, _>(self.0, |n| n.0.clone())
            .unwrap_or_default()
    }

    pub fn set_name(self, mundo: &mut World, nombre: &str) {
        mundo.insert(self.0, Name::new(nombre));
    }

    /// Su etiqueta. Como en Unity, si no tiene ninguna es `"Untagged"`.
    pub fn tag(self, mundo: &World) -> String {
        mundo
            .with::<Tag, _>(self.0, |t| t.0.clone())
            .unwrap_or_else(|| "Untagged".to_string())
    }

    pub fn set_tag(self, mundo: &mut World, etiqueta: &str) {
        mundo.insert(self.0, Tag::new(etiqueta));
    }

    /// ¿Tiene esta etiqueta?
    pub fn compare_tag(self, mundo: &World, etiqueta: &str) -> bool {
        self.tag(mundo) == etiqueta
    }

    // ---- Activo / inactivo ----

    /// Activa o desactiva el objeto. Un objeto inactivo no se dibuja, y sus hijos tampoco.
    /// (La física lo sigue simulando todavía.)
    pub fn set_active(self, mundo: &mut World, activo: bool) {
        mundo.insert(self.0, Active(activo));
    }

    /// Su propio estado (sin mirar a los padres).
    pub fn active_self(self, mundo: &World) -> bool {
        mundo.get_copy::<Active>(self.0).map_or(true, |a| a.0)
    }

    /// Activo él Y todos sus padres.
    pub fn active_in_hierarchy(self, mundo: &World) -> bool {
        let mut actual = self.0;
        loop {
            if !mundo.get_copy::<Active>(actual).map_or(true, |a| a.0) {
                return false;
            }
            match mundo.parent_of(actual) {
                Some(padre) => actual = padre,
                None => return true,
            }
        }
    }

    // ---- Componentes ----

    /// Añade un componente (si ya tenía uno del mismo tipo, lo reemplaza).
    pub fn add_component<T: 'static>(self, mundo: &mut World, componente: T) {
        mundo.insert(self.0, componente);
    }

    pub fn has_component<T: 'static>(self, mundo: &World) -> bool {
        mundo.has::<T>(self.0)
    }

    /// Una copia del componente (solo para tipos pequeños `Copy`, como `Transform`).
    pub fn get_component<T: 'static + Copy>(self, mundo: &World) -> Option<T> {
        mundo.get_copy::<T>(self.0)
    }

    /// Lee un componente sin copiarlo.
    pub fn with_component<T: 'static, R>(
        self,
        mundo: &World,
        f: impl FnOnce(&T) -> R,
    ) -> Option<R> {
        mundo.with::<T, _>(self.0, f)
    }

    /// Modifica un componente.
    pub fn with_component_mut<T: 'static, R>(
        self,
        mundo: &World,
        f: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        mundo.with_mut::<T, _>(self.0, f)
    }

    pub fn remove_component<T: 'static>(self, mundo: &mut World) {
        mundo.remove::<T>(self.0);
    }

    /// Atajo: su `Transform` (posición, rotación y escala locales).
    pub fn transform(self, mundo: &World) -> Option<Transform> {
        mundo.get_copy::<Transform>(self.0)
    }

    // ---- Jerarquía ----

    /// Cambia su padre (`None` lo deja como objeto raíz).
    pub fn set_parent(
        self,
        mundo: &mut World,
        padre: Option<GameObject>,
    ) -> Result<(), HierarchyError> {
        match padre {
            Some(padre) => mundo.set_parent(self.0, padre.0),
            None => {
                mundo.remove_parent(self.0);
                Ok(())
            }
        }
    }

    pub fn parent(self, mundo: &World) -> Option<GameObject> {
        mundo.parent_of(self.0).map(GameObject)
    }

    /// Sus hijos directos.
    pub fn children(self, mundo: &World) -> Vec<GameObject> {
        mundo
            .children_of(self.0)
            .into_iter()
            .map(GameObject)
            .collect()
    }
}

impl World {
    /// Crea un objeto con nombre y un `Transform` en el origen (como `new GameObject("Nombre")`).
    pub fn create_game_object(&mut self, nombre: &str) -> GameObject {
        let entidad = self.spawn();
        self.insert(entidad, Name::new(nombre));
        self.insert(entidad, Transform::default());
        GameObject(entidad)
    }

    /// Envuelve una entidad existente (`None` si ya no existe).
    pub fn game_object(&self, entidad: Entity) -> Option<GameObject> {
        self.is_alive(entidad).then_some(GameObject(entidad))
    }

    /// Busca un objeto por su nombre (`GameObject.Find`). Si hay varios con el mismo nombre,
    /// devuelve uno de ellos. Recorre todos los nombres: no lo uses en cada fotograma;
    /// búscalo una vez y guarda el resultado.
    pub fn find(&self, nombre: &str) -> Option<GameObject> {
        let mut encontrado = None;
        self.each::<Name>(|entidad, n| {
            if encontrado.is_none() && n.0 == nombre {
                encontrado = Some(GameObject(entidad));
            }
        });
        encontrado
    }

    /// Busca un objeto con esta etiqueta (`GameObject.FindWithTag`).
    pub fn find_with_tag(&self, etiqueta: &str) -> Option<GameObject> {
        let mut encontrado = None;
        self.each::<Tag>(|entidad, t| {
            if encontrado.is_none() && t.0 == etiqueta {
                encontrado = Some(GameObject(entidad));
            }
        });
        encontrado
    }

    /// Todos los objetos con esta etiqueta (`GameObject.FindGameObjectsWithTag`).
    pub fn find_all_with_tag(&self, etiqueta: &str) -> Vec<GameObject> {
        let mut todos = Vec::new();
        self.each::<Tag>(|entidad, t| {
            if t.0 == etiqueta {
                todos.push(GameObject(entidad));
            }
        });
        todos
    }

    /// Destruye el objeto y todos sus hijos (`Destroy`).
    pub fn destroy(&mut self, objeto: GameObject) {
        self.despawn_recursive(objeto.0);
    }

    /// Crea una copia de un prefab (`Instantiate`) y devuelve su objeto raíz.
    ///
    /// - `posicion`: dónde colocar la raíz (`None` = la que trae el prefab).
    /// - `padre`: de quién colgarla (`None` = objeto raíz de la escena).
    ///
    /// Si algo falla, no se crea nada. Un prefab se obtiene con `SceneData::capture_tree`
    /// o leyendo un archivo de prefab.
    pub fn instantiate(
        &mut self,
        prefab: &SceneData,
        registro: &ComponentRegistry,
        posicion: Option<Vec3>,
        padre: Option<GameObject>,
    ) -> Result<GameObject, SceneError> {
        let Some(indice_raiz) = prefab.entities.iter().position(|e| e.parent.is_none()) else {
            return Err(SceneError::EmptyPrefab);
        };
        let informe = prefab.instantiate(self, registro)?;
        let raiz = informe.entities[indice_raiz];

        if let Some(posicion) = posicion {
            let ya_tenia = self
                .with_mut::<Transform, _>(raiz, |t| t.position = posicion)
                .is_some();
            if !ya_tenia {
                self.insert(raiz, Transform::from_position(posicion));
            }
        }
        if let Some(padre) = padre {
            if let Err(e) = self.set_parent(raiz, padre.0) {
                // Dejamos el mundo como estaba: se destruye lo que se acaba de crear.
                self.despawn_recursive(raiz);
                return Err(SceneError::Hierarchy(e));
            }
        }
        Ok(GameObject(raiz))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Light;
    use crate::hierarchy::{GlobalTransform, TransformPropagator};

    #[test]
    fn un_objeto_nuevo_tiene_nombre_y_transform() {
        let mut mundo = World::new();
        let go = mundo.create_game_object("Jugador");
        assert_eq!(go.name(&mundo), "Jugador");
        assert_eq!(go.transform(&mundo), Some(Transform::default()));
        assert!(go.is_alive(&mundo));
    }

    #[test]
    fn cambiar_el_nombre() {
        let mut mundo = World::new();
        let go = mundo.create_game_object("A");
        go.set_name(&mut mundo, "B");
        assert_eq!(go.name(&mundo), "B");
        assert_eq!(mundo.find("B"), Some(go));
        assert_eq!(mundo.find("A"), None);
    }

    #[test]
    fn la_etiqueta_por_defecto_es_untagged() {
        let mut mundo = World::new();
        let go = mundo.create_game_object("X");
        assert_eq!(go.tag(&mundo), "Untagged");
        assert!(go.compare_tag(&mundo, "Untagged"));
        go.set_tag(&mut mundo, "Enemy");
        assert!(go.compare_tag(&mundo, "Enemy"));
        assert!(!go.compare_tag(&mundo, "Player"));
    }

    #[test]
    fn buscar_por_nombre_y_por_etiqueta() {
        let mut mundo = World::new();
        let a = mundo.create_game_object("Orco1");
        let b = mundo.create_game_object("Orco2");
        let c = mundo.create_game_object("Heroe");
        a.set_tag(&mut mundo, "Enemy");
        b.set_tag(&mut mundo, "Enemy");
        c.set_tag(&mut mundo, "Player");

        assert_eq!(mundo.find("Heroe"), Some(c));
        assert_eq!(mundo.find("NoExiste"), None);
        assert_eq!(mundo.find_with_tag("Player"), Some(c));
        assert_eq!(mundo.find_with_tag("Nadie"), None);
        let enemigos = mundo.find_all_with_tag("Enemy");
        assert_eq!(enemigos.len(), 2);
        assert!(enemigos.contains(&a) && enemigos.contains(&b));
    }

    #[test]
    fn activo_propio_y_activo_en_la_jerarquia() {
        let mut mundo = World::new();
        let padre = mundo.create_game_object("Padre");
        let hijo = mundo.create_game_object("Hijo");
        hijo.set_parent(&mut mundo, Some(padre)).unwrap();

        assert!(hijo.active_in_hierarchy(&mundo));
        padre.set_active(&mut mundo, false);
        assert!(!padre.active_self(&mundo));
        // El hijo sigue "activo por sí mismo", pero no en la jerarquía.
        assert!(hijo.active_self(&mundo));
        assert!(!hijo.active_in_hierarchy(&mundo));
        padre.set_active(&mut mundo, true);
        assert!(hijo.active_in_hierarchy(&mundo));
    }

    #[test]
    fn desactivar_llega_a_la_transformacion_global() {
        let mut mundo = World::new();
        let padre = mundo.create_game_object("Padre");
        let hijo = mundo.create_game_object("Hijo");
        hijo.set_parent(&mut mundo, Some(padre)).unwrap();
        padre.set_active(&mut mundo, false);
        TransformPropagator::new().update(&mut mundo);
        let global = hijo.get_component::<GlobalTransform>(&mundo).unwrap();
        assert!(!global.active);
    }

    #[test]
    fn jerarquia_padre_e_hijos() {
        let mut mundo = World::new();
        let padre = mundo.create_game_object("Padre");
        let a = mundo.create_game_object("A");
        let b = mundo.create_game_object("B");
        a.set_parent(&mut mundo, Some(padre)).unwrap();
        b.set_parent(&mut mundo, Some(padre)).unwrap();
        assert_eq!(a.parent(&mundo), Some(padre));
        assert_eq!(padre.children(&mundo), vec![a, b]);
        a.set_parent(&mut mundo, None).unwrap();
        assert_eq!(a.parent(&mundo), None);
        assert_eq!(padre.children(&mundo), vec![b]);
        // No se pueden formar ciclos.
        assert_eq!(
            padre.set_parent(&mut mundo, Some(b)),
            Err(HierarchyError::Cycle)
        );
    }

    #[test]
    fn destruir_un_objeto_destruye_a_sus_hijos() {
        let mut mundo = World::new();
        let padre = mundo.create_game_object("Padre");
        let hijo = mundo.create_game_object("Hijo");
        let ajeno = mundo.create_game_object("Ajeno");
        hijo.set_parent(&mut mundo, Some(padre)).unwrap();
        mundo.destroy(padre);
        assert!(!padre.is_alive(&mundo));
        assert!(!hijo.is_alive(&mundo));
        assert!(ajeno.is_alive(&mundo));
        assert_eq!(mundo.find("Hijo"), None);
        assert_eq!(mundo.game_object(padre.entity()), None);
    }

    #[test]
    fn componentes_con_la_api_de_game_object() {
        let mut mundo = World::new();
        let go = mundo.create_game_object("Lampara");
        assert!(!go.has_component::<Light>(&mundo));
        go.add_component(&mut mundo, Light::default());
        assert!(go.has_component::<Light>(&mundo));
        go.with_component_mut::<Light, _>(&mundo, |l| l.intensity = 5.0);
        assert_eq!(go.get_component::<Light>(&mundo).unwrap().intensity, 5.0);
        let intensidad = go.with_component::<Light, _>(&mundo, |l| l.intensity);
        assert_eq!(intensidad, Some(5.0));
        go.remove_component::<Light>(&mut mundo);
        assert!(!go.has_component::<Light>(&mundo));
    }

    fn prefab_de_prueba(registro: &ComponentRegistry) -> SceneData {
        let mut mundo = World::new();
        let raiz = mundo.create_game_object("Caja");
        raiz.set_tag(&mut mundo, "Prop");
        raiz.add_component(&mut mundo, Transform::from_xyz(9.0, 9.0, 9.0));
        let hijo = mundo.create_game_object("Adorno");
        hijo.set_parent(&mut mundo, Some(raiz)).unwrap();
        SceneData::capture_tree(&mundo, registro, raiz.entity())
    }

    #[test]
    fn instanciar_un_prefab_en_una_posicion() {
        let registro = ComponentRegistry::with_core_components();
        let prefab = prefab_de_prueba(&registro);
        let mut mundo = World::new();

        let copia = mundo
            .instantiate(&prefab, &registro, Some(Vec3::new(1.0, 2.0, 3.0)), None)
            .unwrap();
        assert_eq!(copia.name(&mundo), "Caja");
        assert_eq!(copia.tag(&mundo), "Prop");
        assert_eq!(copia.transform(&mundo).unwrap().position, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(copia.children(&mundo).len(), 1);
        // Una segunda copia es independiente de la primera.
        let otra = mundo.instantiate(&prefab, &registro, None, None).unwrap();
        assert_ne!(copia, otra);
        assert_eq!(otra.transform(&mundo).unwrap().position, Vec3::new(9.0, 9.0, 9.0));
        assert_eq!(mundo.entity_count(), 4);
    }

    #[test]
    fn instanciar_un_prefab_como_hijo_de_otro_objeto() {
        let registro = ComponentRegistry::with_core_components();
        let prefab = prefab_de_prueba(&registro);
        let mut mundo = World::new();
        let suelo = mundo.create_game_object("Suelo");
        let copia = mundo
            .instantiate(&prefab, &registro, None, Some(suelo))
            .unwrap();
        assert_eq!(copia.parent(&mundo), Some(suelo));
    }

    #[test]
    fn un_prefab_vacio_da_error() {
        let registro = ComponentRegistry::with_core_components();
        let vacio = SceneData::from_json(r#"{"entities":[]}"#).unwrap();
        let mut mundo = World::new();
        assert!(matches!(
            mundo.instantiate(&vacio, &registro, None, None),
            Err(SceneError::EmptyPrefab)
        ));
    }

    #[test]
    fn el_nombre_la_etiqueta_y_el_estado_activo_se_guardan_en_la_escena() {
        let registro = ComponentRegistry::with_core_components();
        let mut mundo = World::new();
        let go = mundo.create_game_object("Enemigo");
        go.set_tag(&mut mundo, "Enemy");
        go.set_active(&mut mundo, false);

        let texto = SceneData::capture_world(&mundo, &registro).to_json().unwrap();
        let mut destino = World::new();
        SceneData::from_json(&texto)
            .unwrap()
            .instantiate(&mut destino, &registro)
            .unwrap();

        let cargado = destino.find("Enemigo").unwrap();
        assert_eq!(cargado.tag(&destino), "Enemy");
        assert!(!cargado.active_self(&destino));
    }
}
