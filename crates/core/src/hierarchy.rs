//! Jerarquía de entidades (padre / hijo), como en Unity.
//!
//! - `Parent` e `Children` son componentes que enlazan las entidades. No los modifiques a mano:
//!   usa `World::set_parent`, `World::remove_parent` y `World::despawn_recursive`, que mantienen
//!   las dos direcciones del enlace coherentes y evitan ciclos.
//! - El `Transform` de una entidad con padre es LOCAL: se mide respecto al padre.
//! - `GlobalTransform` guarda la transformación en el mundo ya calculada. La calcula
//!   `TransformPropagator::update`, que debes llamar una vez por fotograma después de mover cosas
//!   y antes de dibujar. El renderer usa `GlobalTransform` si la entidad lo tiene; si no, usa
//!   su `Transform` tal cual (por eso los juegos sin jerarquía siguen funcionando sin cambios).

use std::fmt;

use glam::{Mat3, Mat4, Vec3};

use crate::components::{Active, Transform};
use crate::ecs::{Entity, World};

/// El padre de una entidad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parent(pub Entity);

/// Los hijos de una entidad, en el orden en que se enlazaron.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Children(pub Vec<Entity>);

/// Por qué no se pudo cambiar un padre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HierarchyError {
    /// Una de las dos entidades no existe (ya fue destruida).
    EntityDead,
    /// Una entidad no puede ser su propio padre.
    SelfParent,
    /// El nuevo padre es descendiente de la entidad: se formaría un ciclo.
    Cycle,
}

impl fmt::Display for HierarchyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HierarchyError::EntityDead => write!(f, "una de las entidades ya no existe"),
            HierarchyError::SelfParent => write!(f, "una entidad no puede ser su propio padre"),
            HierarchyError::Cycle => {
                write!(f, "el nuevo padre es descendiente de la entidad (formaría un ciclo)")
            }
        }
    }
}

impl std::error::Error for HierarchyError {}

impl World {
    /// Hace que `parent` sea el padre de `child`. Si `child` ya tenía otro padre, lo cambia.
    /// El `Transform` de `child` pasa a interpretarse como local (respecto al nuevo padre).
    pub fn set_parent(&mut self, child: Entity, parent: Entity) -> Result<(), HierarchyError> {
        if !self.is_alive(child) || !self.is_alive(parent) {
            return Err(HierarchyError::EntityDead);
        }
        if child == parent {
            return Err(HierarchyError::SelfParent);
        }
        // Si subiendo desde el nuevo padre llegamos al hijo, se formaría un ciclo.
        let mut actual = parent;
        while let Some(superior) = self.parent_of(actual) {
            if superior == child {
                return Err(HierarchyError::Cycle);
            }
            actual = superior;
        }

        self.remove_parent(child);
        self.insert(child, Parent(parent));
        let ya_tiene_lista = self
            .with_mut::<Children, _>(parent, |hijos| hijos.0.push(child))
            .is_some();
        if !ya_tiene_lista {
            self.insert(parent, Children(vec![child]));
        }
        Ok(())
    }

    /// Separa a `child` de su padre (queda como entidad raíz). Si no tenía padre, no hace nada.
    pub fn remove_parent(&mut self, child: Entity) {
        let Some(Parent(padre)) = self.remove::<Parent>(child) else {
            return;
        };
        let queda_vacia = self
            .with_mut::<Children, _>(padre, |hijos| {
                hijos.0.retain(|&h| h != child);
                hijos.0.is_empty()
            })
            .unwrap_or(false);
        if queda_vacia {
            self.remove::<Children>(padre);
        }
    }

    /// El padre de una entidad, si tiene y sigue vivo.
    pub fn parent_of(&self, entity: Entity) -> Option<Entity> {
        self.get_copy::<Parent>(entity)
            .map(|p| p.0)
            .filter(|&p| self.is_alive(p))
    }

    /// Los hijos directos de una entidad (copia la lista; no la uses en el bucle caliente).
    pub fn children_of(&self, entity: Entity) -> Vec<Entity> {
        self.with::<Children, _>(entity, |c| c.0.clone())
            .unwrap_or_default()
    }

    /// Destruye la entidad y todos sus descendientes (hijos, nietos...).
    pub fn despawn_recursive(&mut self, entity: Entity) {
        if !self.is_alive(entity) {
            return;
        }
        // Primero se desenlaza de su padre para dejar limpia su lista de hijos.
        self.remove_parent(entity);

        let mut pendientes = vec![entity];
        let mut a_destruir = Vec::new();
        while let Some(actual) = pendientes.pop() {
            a_destruir.push(actual);
            pendientes.extend(self.children_of(actual));
        }
        for e in a_destruir {
            self.despawn(e);
        }
    }
}

/// Transformación de una entidad en el mundo (ya combinada con la de sus padres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalTransform {
    /// Matriz de modelo en el mundo.
    pub model: Mat4,
    /// Matriz de normales en el mundo (para la iluminación).
    pub normal: Mat3,
    /// ¿Está activa la entidad Y todos sus padres? (Se calcula junto con la transformación.)
    pub active: bool,
}

impl GlobalTransform {
    pub const IDENTITY: Self = Self {
        model: Mat4::IDENTITY,
        normal: Mat3::IDENTITY,
        active: true,
    };

    /// Para una entidad sin padre: su transformación local ya es la del mundo.
    pub fn from_local(local: &Transform) -> Self {
        Self {
            model: local.model_matrix(),
            normal: local.normal_matrix(),
            active: true,
        }
    }

    /// Para una entidad con padre: combina la transformación global del padre con la local propia.
    pub fn compose(parent: &GlobalTransform, local: &Transform) -> Self {
        let model = parent.model * local.model_matrix();
        let matriz = Mat3::from_mat4(model);
        // Matriz de normales = inversa transpuesta; si no se puede invertir, no gira nada.
        let normal = if matriz.determinant().abs() < 1e-12 {
            Mat3::IDENTITY
        } else {
            matriz.inverse().transpose()
        };
        Self {
            model,
            normal,
            active: parent.active,
        }
    }

    /// Posición en el mundo.
    pub fn position(&self) -> Vec3 {
        self.model.w_axis.truncate()
    }

    /// Descompone la matriz en posición, rotación y escala del mundo.
    pub fn to_transform(&self) -> Transform {
        let (scale, rotation, position) = self.model.to_scale_rotation_translation();
        Transform {
            position,
            rotation,
            scale,
        }
    }
}

/// Calcula el `GlobalTransform` de todas las entidades que tienen `Transform`.
///
/// Guarda sus listas de trabajo para no reservar memoria en cada fotograma.
/// Una entidad es "raíz" si no tiene padre o si su padre ya fue destruido.
#[derive(Default)]
pub struct TransformPropagator {
    raices: Vec<Entity>,
    pila: Vec<(Entity, GlobalTransform)>,
}

impl TransformPropagator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Recalcula todas las transformaciones globales. Llámalo una vez por fotograma,
    /// después de actualizar los `Transform` y antes de dibujar.
    pub fn update(&mut self, mundo: &mut World) {
        // 1) Buscar las entidades raíz.
        self.raices.clear();
        {
            let raices = &mut self.raices;
            let lectura: &World = mundo;
            lectura.each::<Transform>(|entidad, _| {
                if lectura.parent_of(entidad).is_none() {
                    raices.push(entidad);
                }
            });
        }

        // 2) Recorrer cada árbol de arriba hacia abajo acumulando la transformación del padre.
        for i in 0..self.raices.len() {
            let raiz = self.raices[i];
            let Some(local) = mundo.get_copy::<Transform>(raiz) else {
                continue;
            };
            let mut global = GlobalTransform::from_local(&local);
            global.active = propio_activo(mundo, raiz);
            guardar(mundo, raiz, global);
            apilar_hijos(mundo, raiz, global, &mut self.pila);

            while let Some((entidad, padre)) = self.pila.pop() {
                if !mundo.is_alive(entidad) {
                    continue;
                }
                // Un hijo sin Transform cuenta como transformación neutra.
                let local = mundo.get_copy::<Transform>(entidad).unwrap_or_default();
                let mut global = GlobalTransform::compose(&padre, &local);
                global.active = padre.active && propio_activo(mundo, entidad);
                guardar(mundo, entidad, global);
                apilar_hijos(mundo, entidad, global, &mut self.pila);
            }
        }
    }
}

/// El estado `Active` propio de la entidad (sin componente: activa).
fn propio_activo(mundo: &World, entidad: Entity) -> bool {
    mundo.get_copy::<Active>(entidad).map_or(true, |a| a.0)
}

/// Guarda el `GlobalTransform` de una entidad (lo crea la primera vez).
fn guardar(mundo: &mut World, entidad: Entity, global: GlobalTransform) {
    let existia = mundo
        .with_mut::<GlobalTransform, _>(entidad, |actual| *actual = global)
        .is_some();
    if !existia {
        mundo.insert(entidad, global);
    }
}

/// Añade los hijos de `entidad` a la pila, junto con la transformación de su padre.
fn apilar_hijos(
    mundo: &World,
    entidad: Entity,
    global: GlobalTransform,
    pila: &mut Vec<(Entity, GlobalTransform)>,
) {
    mundo.with::<Children, _>(entidad, |hijos| {
        for &hijo in &hijos.0 {
            pila.push((hijo, global));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    fn cerca(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    fn con_transform(mundo: &mut World, x: f32, y: f32, z: f32) -> Entity {
        let e = mundo.spawn();
        mundo.insert(e, Transform::from_xyz(x, y, z));
        e
    }

    fn global(mundo: &World, e: Entity) -> GlobalTransform {
        mundo.get_copy::<GlobalTransform>(e).unwrap()
    }

    #[test]
    fn set_parent_enlaza_las_dos_direcciones() {
        let mut mundo = World::new();
        let padre = mundo.spawn();
        let hijo = mundo.spawn();
        mundo.set_parent(hijo, padre).unwrap();
        assert_eq!(mundo.parent_of(hijo), Some(padre));
        assert_eq!(mundo.children_of(padre), vec![hijo]);
    }

    #[test]
    fn no_se_puede_ser_padre_de_si_mismo_ni_formar_ciclos() {
        let mut mundo = World::new();
        let a = mundo.spawn();
        let b = mundo.spawn();
        let c = mundo.spawn();
        assert_eq!(mundo.set_parent(a, a), Err(HierarchyError::SelfParent));
        mundo.set_parent(b, a).unwrap();
        mundo.set_parent(c, b).unwrap();
        // a -> b -> c: poner a como hijo de c cerraría el ciclo.
        assert_eq!(mundo.set_parent(a, c), Err(HierarchyError::Cycle));
        assert_eq!(mundo.parent_of(a), None);
    }

    #[test]
    fn una_entidad_muerta_no_se_puede_enlazar() {
        let mut mundo = World::new();
        let a = mundo.spawn();
        let b = mundo.spawn();
        mundo.despawn(b);
        assert_eq!(mundo.set_parent(a, b), Err(HierarchyError::EntityDead));
    }

    #[test]
    fn cambiar_de_padre_lo_quita_de_la_lista_del_anterior() {
        let mut mundo = World::new();
        let p1 = mundo.spawn();
        let p2 = mundo.spawn();
        let hijo = mundo.spawn();
        mundo.set_parent(hijo, p1).unwrap();
        mundo.set_parent(hijo, p2).unwrap();
        assert!(mundo.children_of(p1).is_empty());
        assert!(!mundo.has::<Children>(p1)); // la lista vacía se elimina
        assert_eq!(mundo.children_of(p2), vec![hijo]);
        assert_eq!(mundo.parent_of(hijo), Some(p2));
    }

    #[test]
    fn remove_parent_deja_la_entidad_como_raiz() {
        let mut mundo = World::new();
        let padre = mundo.spawn();
        let hijo = mundo.spawn();
        mundo.set_parent(hijo, padre).unwrap();
        mundo.remove_parent(hijo);
        assert_eq!(mundo.parent_of(hijo), None);
        assert!(mundo.children_of(padre).is_empty());
    }

    #[test]
    fn despawn_recursive_destruye_a_todos_los_descendientes() {
        let mut mundo = World::new();
        let abuelo = mundo.spawn();
        let padre = mundo.spawn();
        let hijo = mundo.spawn();
        let ajeno = mundo.spawn();
        mundo.set_parent(padre, abuelo).unwrap();
        mundo.set_parent(hijo, padre).unwrap();
        mundo.despawn_recursive(padre);
        assert!(!mundo.is_alive(padre));
        assert!(!mundo.is_alive(hijo));
        assert!(mundo.is_alive(abuelo));
        assert!(mundo.is_alive(ajeno));
        // El abuelo ya no tiene hijos.
        assert!(mundo.children_of(abuelo).is_empty());
    }

    #[test]
    fn el_hijo_hereda_la_posicion_del_padre() {
        let mut mundo = World::new();
        let padre = con_transform(&mut mundo, 10.0, 0.0, 0.0);
        let hijo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        mundo.set_parent(hijo, padre).unwrap();
        TransformPropagator::new().update(&mut mundo);
        assert!(cerca(global(&mundo, hijo).position(), Vec3::new(11.0, 0.0, 0.0)));
        assert!(cerca(global(&mundo, padre).position(), Vec3::new(10.0, 0.0, 0.0)));
    }

    #[test]
    fn el_hijo_gira_con_el_padre() {
        let mut mundo = World::new();
        let padre = mundo.spawn();
        mundo.insert(
            padre,
            Transform::from_xyz(10.0, 0.0, 0.0)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        );
        let hijo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        mundo.set_parent(hijo, padre).unwrap();
        TransformPropagator::new().update(&mut mundo);
        // Girar 90 grados en Y lleva el eje +X local hacia -Z.
        assert!(cerca(global(&mundo, hijo).position(), Vec3::new(10.0, 0.0, -1.0)));
    }

    #[test]
    fn la_escala_del_padre_afecta_al_hijo() {
        let mut mundo = World::new();
        let padre = mundo.spawn();
        mundo.insert(
            padre,
            Transform::from_xyz(10.0, 0.0, 0.0).with_scale(Vec3::splat(2.0)),
        );
        let hijo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        mundo.set_parent(hijo, padre).unwrap();
        TransformPropagator::new().update(&mut mundo);
        assert!(cerca(global(&mundo, hijo).position(), Vec3::new(12.0, 0.0, 0.0)));
    }

    #[test]
    fn funciona_con_tres_niveles() {
        let mut mundo = World::new();
        let abuelo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        let padre = con_transform(&mut mundo, 0.0, 2.0, 0.0);
        let nieto = con_transform(&mut mundo, 0.0, 0.0, 3.0);
        mundo.set_parent(padre, abuelo).unwrap();
        mundo.set_parent(nieto, padre).unwrap();
        TransformPropagator::new().update(&mut mundo);
        assert!(cerca(global(&mundo, nieto).position(), Vec3::new(1.0, 2.0, 3.0)));
    }

    #[test]
    fn mover_al_padre_mueve_al_hijo_en_la_siguiente_propagacion() {
        let mut mundo = World::new();
        let padre = con_transform(&mut mundo, 0.0, 0.0, 0.0);
        let hijo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        mundo.set_parent(hijo, padre).unwrap();
        let mut propagador = TransformPropagator::new();
        propagador.update(&mut mundo);
        mundo.with_mut::<Transform, _>(padre, |t| t.position = Vec3::new(5.0, 0.0, 0.0));
        propagador.update(&mut mundo);
        assert!(cerca(global(&mundo, hijo).position(), Vec3::new(6.0, 0.0, 0.0)));
    }

    #[test]
    fn una_entidad_sin_jerarquia_recibe_su_transformacion_global_igual_a_la_local() {
        let mut mundo = World::new();
        let e = con_transform(&mut mundo, 3.0, 4.0, 5.0);
        TransformPropagator::new().update(&mut mundo);
        let local = mundo.get_copy::<Transform>(e).unwrap();
        assert_eq!(global(&mundo, e).model, local.model_matrix());
    }

    #[test]
    fn un_huerfano_cuyo_padre_se_destruyo_pasa_a_ser_raiz() {
        let mut mundo = World::new();
        let padre = con_transform(&mut mundo, 10.0, 0.0, 0.0);
        let hijo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        mundo.set_parent(hijo, padre).unwrap();
        mundo.despawn(padre); // destrucción simple: el hijo queda huérfano
        TransformPropagator::new().update(&mut mundo);
        assert!(cerca(global(&mundo, hijo).position(), Vec3::new(1.0, 0.0, 0.0)));
    }

    #[test]
    fn desactivar_al_padre_desactiva_a_los_hijos_en_la_propagacion() {
        let mut mundo = World::new();
        let padre = con_transform(&mut mundo, 0.0, 0.0, 0.0);
        let hijo = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        let nieto = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        mundo.set_parent(hijo, padre).unwrap();
        mundo.set_parent(nieto, hijo).unwrap();
        let mut propagador = TransformPropagator::new();

        propagador.update(&mut mundo);
        assert!(global(&mundo, nieto).active);

        mundo.insert(padre, Active(false));
        propagador.update(&mut mundo);
        assert!(!global(&mundo, padre).active);
        assert!(!global(&mundo, hijo).active);
        assert!(!global(&mundo, nieto).active);

        mundo.insert(padre, Active(true));
        propagador.update(&mut mundo);
        assert!(global(&mundo, nieto).active);
    }

    #[test]
    fn un_hijo_inactivo_no_desactiva_al_padre_ni_a_sus_hermanos() {
        let mut mundo = World::new();
        let padre = con_transform(&mut mundo, 0.0, 0.0, 0.0);
        let a = con_transform(&mut mundo, 1.0, 0.0, 0.0);
        let b = con_transform(&mut mundo, 2.0, 0.0, 0.0);
        mundo.set_parent(a, padre).unwrap();
        mundo.set_parent(b, padre).unwrap();
        mundo.insert(a, Active(false));
        TransformPropagator::new().update(&mut mundo);
        assert!(global(&mundo, padre).active);
        assert!(!global(&mundo, a).active);
        assert!(global(&mundo, b).active);
    }

    #[test]
    fn la_descomposicion_recupera_posicion_rotacion_y_escala() {
        let original = Transform {
            position: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_rotation_y(0.6),
            scale: Vec3::new(2.0, 2.0, 2.0),
        };
        let recuperado = GlobalTransform::from_local(&original).to_transform();
        assert!(cerca(recuperado.position, original.position));
        assert!(cerca(recuperado.scale, original.scale));
        assert!(recuperado.rotation.angle_between(original.rotation) < 1e-3);
    }
}
