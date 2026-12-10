//! Almacén de componentes de un solo tipo: datos densos y contiguos en memoria
//! (iteración muy rápida) con un vector disperso para buscar por entidad en O(1).

use super::entity::Entity;

const VACIO: u32 = u32::MAX;

pub struct SparseSet<T> {
    /// índice de entidad -> posición en los vectores densos (o VACIO).
    disperso: Vec<u32>,
    entidades: Vec<Entity>,
    datos: Vec<T>,
}

impl<T> SparseSet<T> {
    pub fn new() -> Self {
        Self {
            disperso: Vec::new(),
            entidades: Vec::new(),
            datos: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.datos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.datos.is_empty()
    }

    fn indice_denso(&self, entidad: Entity) -> Option<usize> {
        let d = *self.disperso.get(entidad.index() as usize)?;
        if d == VACIO {
            return None;
        }
        let d = d as usize;
        // Comparamos la entidad completa (índice + generación).
        if self.entidades[d] == entidad {
            Some(d)
        } else {
            None
        }
    }

    /// Inserta o reemplaza el componente. Devuelve el valor anterior si existía.
    pub fn insert(&mut self, entidad: Entity, valor: T) -> Option<T> {
        if let Some(d) = self.indice_denso(entidad) {
            return Some(std::mem::replace(&mut self.datos[d], valor));
        }
        let i = entidad.index() as usize;
        if i >= self.disperso.len() {
            self.disperso.resize(i + 1, VACIO);
        }
        self.disperso[i] = self.datos.len() as u32;
        self.entidades.push(entidad);
        self.datos.push(valor);
        None
    }

    /// Quita el componente moviendo el último elemento al hueco (swap_remove).
    pub fn remove(&mut self, entidad: Entity) -> Option<T> {
        let d = self.indice_denso(entidad)?;
        self.disperso[entidad.index() as usize] = VACIO;
        let ultimo = self.datos.len() - 1;
        self.entidades.swap_remove(d);
        let valor = self.datos.swap_remove(d);
        if d != ultimo {
            let movida = self.entidades[d];
            self.disperso[movida.index() as usize] = d as u32;
        }
        Some(valor)
    }

    pub fn contains(&self, entidad: Entity) -> bool {
        self.indice_denso(entidad).is_some()
    }

    pub fn get(&self, entidad: Entity) -> Option<&T> {
        let d = self.indice_denso(entidad)?;
        Some(&self.datos[d])
    }

    pub fn get_mut(&mut self, entidad: Entity) -> Option<&mut T> {
        let d = self.indice_denso(entidad)?;
        Some(&mut self.datos[d])
    }

    pub fn iter(&self) -> impl Iterator<Item = (Entity, &T)> + '_ {
        self.entidades.iter().copied().zip(self.datos.iter())
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Entity, &mut T)> + '_ {
        self.entidades.iter().copied().zip(self.datos.iter_mut())
    }
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self::new()
    }
}
