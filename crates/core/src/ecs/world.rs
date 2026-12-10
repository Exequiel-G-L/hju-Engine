//! El mundo del ECS: entidades, componentes (un sparse set por tipo) y recursos.
//!
//! Las consultas son closures (`each`, `each2`, ...). Los almacenes usan `RefCell`, así que
//! las consultas toman `&self`. Regla: dentro de una consulta no pidas el MISMO componente
//! otra vez (por ejemplo `each2_mut::<A, A>` entra en pánico a propósito, con mensaje claro).

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use super::entity::{Entity, EntityAllocator};
use super::sparse_set::SparseSet;

/// `TypeId` ya es un hash, así que usamos un hasher trivial en lugar de SipHash (más lento).
#[derive(Default)]
struct HasherTypeId(u64);

impl Hasher for HasherTypeId {
    fn finish(&self) -> u64 {
        self.0
    }

    // Camino genérico (FNV-1a) por si alguna versión de Rust escribe bytes sueltos.
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type Mapa<V> = HashMap<TypeId, V, BuildHasherDefault<HasherTypeId>>;

/// Interfaz para tratar todos los almacenes de forma uniforme (borrado de entidades).
trait AlmacenDinamico {
    fn como_any(&self) -> &dyn Any;
    fn como_any_mut(&mut self) -> &mut dyn Any;
    fn quitar_entidad(&mut self, entidad: Entity);
}

impl<T: 'static> AlmacenDinamico for RefCell<SparseSet<T>> {
    fn como_any(&self) -> &dyn Any {
        self
    }

    fn como_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn quitar_entidad(&mut self, entidad: Entity) {
        self.get_mut().remove(entidad);
    }
}

#[derive(Default)]
pub struct World {
    entidades: EntityAllocator,
    almacenes: Mapa<Box<dyn AlmacenDinamico>>,
    recursos: Mapa<Box<dyn Any>>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    // ---------------------------------------------------------------- Entidades

    pub fn spawn(&mut self) -> Entity {
        self.entidades.allocate()
    }

    /// Destruye la entidad y todos sus componentes. Devuelve `false` si ya estaba muerta.
    pub fn despawn(&mut self, entidad: Entity) -> bool {
        if !self.entidades.free(entidad) {
            return false;
        }
        for almacen in self.almacenes.values_mut() {
            almacen.quitar_entidad(entidad);
        }
        true
    }

    pub fn is_alive(&self, entidad: Entity) -> bool {
        self.entidades.is_alive(entidad)
    }

    pub fn entity_count(&self) -> usize {
        self.entidades.alive_count()
    }

    /// Todas las entidades vivas, en orden de índice (reserva memoria: no la uses en el bucle caliente).
    pub fn entities(&self) -> Vec<Entity> {
        let mut vivas = Vec::with_capacity(self.entidades.alive_count());
        self.entidades.collect_alive(&mut vivas);
        vivas
    }

    // -------------------------------------------------------------- Componentes

    fn almacen<T: 'static>(&self) -> Option<&RefCell<SparseSet<T>>> {
        self.almacenes
            .get(&TypeId::of::<T>())?
            .como_any()
            .downcast_ref::<RefCell<SparseSet<T>>>()
    }

    fn almacen_mut<T: 'static>(&mut self) -> Option<&mut RefCell<SparseSet<T>>> {
        self.almacenes
            .get_mut(&TypeId::of::<T>())?
            .como_any_mut()
            .downcast_mut::<RefCell<SparseSet<T>>>()
    }

    fn almacen_o_crear<T: 'static>(&mut self) -> &mut RefCell<SparseSet<T>> {
        self.almacenes
            .entry(TypeId::of::<T>())
            .or_insert_with(|| {
                Box::new(RefCell::new(SparseSet::<T>::new())) as Box<dyn AlmacenDinamico>
            })
            .como_any_mut()
            .downcast_mut::<RefCell<SparseSet<T>>>()
            .expect("el almacén no coincide con su TypeId (bug interno del ECS)")
    }

    /// Añade (o reemplaza) un componente. Devuelve `false` si la entidad está muerta.
    pub fn insert<T: 'static>(&mut self, entidad: Entity, componente: T) -> bool {
        if !self.entidades.is_alive(entidad) {
            return false;
        }
        self.almacen_o_crear::<T>()
            .get_mut()
            .insert(entidad, componente);
        true
    }

    pub fn remove<T: 'static>(&mut self, entidad: Entity) -> Option<T> {
        self.almacen_mut::<T>()?.get_mut().remove(entidad)
    }

    pub fn has<T: 'static>(&self, entidad: Entity) -> bool {
        self.almacen::<T>()
            .map_or(false, |a| a.borrow().contains(entidad))
    }

    /// Copia del componente (solo para tipos `Copy`).
    pub fn get_copy<T: Copy + 'static>(&self, entidad: Entity) -> Option<T> {
        let almacen = self.almacen::<T>()?.borrow();
        almacen.get(entidad).copied()
    }

    /// Lee un componente mediante un closure.
    pub fn with<T: 'static, R>(&self, entidad: Entity, f: impl FnOnce(&T) -> R) -> Option<R> {
        let almacen = self.almacen::<T>()?.borrow();
        almacen.get(entidad).map(f)
    }

    /// Modifica un componente mediante un closure.
    pub fn with_mut<T: 'static, R>(
        &self,
        entidad: Entity,
        f: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        let mut almacen = self.almacen::<T>()?.borrow_mut();
        almacen.get_mut(entidad).map(f)
    }

    // ----------------------------------------------------------------- Consultas

    /// Recorre todas las entidades con el componente `T` (lectura).
    pub fn each<T: 'static>(&self, mut f: impl FnMut(Entity, &T)) {
        if let Some(almacen) = self.almacen::<T>() {
            for (e, c) in almacen.borrow().iter() {
                f(e, c);
            }
        }
    }

    /// Recorre todas las entidades con el componente `T` (escritura).
    pub fn each_mut<T: 'static>(&self, mut f: impl FnMut(Entity, &mut T)) {
        if let Some(almacen) = self.almacen::<T>() {
            for (e, c) in almacen.borrow_mut().iter_mut() {
                f(e, c);
            }
        }
    }

    /// Entidades que tienen `A` y `B` (ambos en lectura). Itera el almacén más pequeño.
    pub fn each2<A: 'static, B: 'static>(&self, mut f: impl FnMut(Entity, &A, &B)) {
        let (Some(sa), Some(sb)) = (self.almacen::<A>(), self.almacen::<B>()) else {
            return;
        };
        let a = sa.borrow();
        let b = sb.borrow();
        if a.len() <= b.len() {
            for (e, ca) in a.iter() {
                if let Some(cb) = b.get(e) {
                    f(e, ca, cb);
                }
            }
        } else {
            for (e, cb) in b.iter() {
                if let Some(ca) = a.get(e) {
                    f(e, ca, cb);
                }
            }
        }
    }

    /// Entidades que tienen `A` y `B`: `A` en escritura y `B` en lectura. `A` y `B` deben ser distintos.
    pub fn each2_mut<A: 'static, B: 'static>(&self, mut f: impl FnMut(Entity, &mut A, &B)) {
        assert_ne!(
            TypeId::of::<A>(),
            TypeId::of::<B>(),
            "each2_mut necesita dos tipos de componente distintos"
        );
        let (Some(sa), Some(sb)) = (self.almacen::<A>(), self.almacen::<B>()) else {
            return;
        };
        let mut a = sa.borrow_mut();
        let b = sb.borrow();
        for (e, ca) in a.iter_mut() {
            if let Some(cb) = b.get(e) {
                f(e, ca, cb);
            }
        }
    }

    // ------------------------------------------------------------------ Recursos

    /// Inserta un recurso global (uno por tipo). Reemplaza el anterior si existía.
    pub fn insert_resource<R: 'static>(&mut self, recurso: R) {
        self.recursos.insert(TypeId::of::<R>(), Box::new(recurso));
    }

    pub fn resource<R: 'static>(&self) -> Option<&R> {
        self.recursos
            .get(&TypeId::of::<R>())
            .and_then(|b| b.as_ref().downcast_ref::<R>())
    }

    pub fn resource_mut<R: 'static>(&mut self) -> Option<&mut R> {
        self.recursos
            .get_mut(&TypeId::of::<R>())
            .and_then(|b| b.as_mut().downcast_mut::<R>())
    }

    pub fn remove_resource<R: 'static>(&mut self) -> Option<R> {
        self.recursos
            .remove(&TypeId::of::<R>())
            .and_then(|b| b.downcast::<R>().ok())
            .map(|b| *b)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Pos(i32);

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Vel(i32);

    #[test]
    fn insertar_y_leer() {
        let mut w = World::new();
        let e = w.spawn();
        assert!(w.insert(e, Pos(1)));
        assert_eq!(w.get_copy::<Pos>(e), Some(Pos(1)));
        assert!(!w.has::<Vel>(e));
    }

    #[test]
    fn despawn_limpia_y_recicla_con_otra_generacion() {
        let mut w = World::new();
        let e = w.spawn();
        w.insert(e, Pos(1));
        assert!(w.despawn(e));
        assert!(!w.is_alive(e));
        assert!(!w.has::<Pos>(e));

        let e2 = w.spawn();
        assert_eq!(e2.index(), e.index());
        assert_ne!(e2.generation(), e.generation());
        // El identificador viejo ya no puede tocar al nuevo.
        assert!(!w.insert(e, Pos(9)));
    }

    #[test]
    fn each2_mut_solo_toca_quien_tiene_ambos() {
        let mut w = World::new();
        let a = w.spawn();
        w.insert(a, Pos(0));
        w.insert(a, Vel(2));
        let b = w.spawn();
        w.insert(b, Pos(10));

        w.each2_mut::<Pos, Vel>(|_, p, v| p.0 += v.0);

        assert_eq!(w.get_copy::<Pos>(a), Some(Pos(2)));
        assert_eq!(w.get_copy::<Pos>(b), Some(Pos(10)));
    }

    #[test]
    fn recursos() {
        let mut w = World::new();
        w.insert_resource(5u32);
        *w.resource_mut::<u32>().unwrap() += 1;
        assert_eq!(w.resource::<u32>(), Some(&6));
    }
}
