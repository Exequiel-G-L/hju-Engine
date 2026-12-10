//! Planificador de sistemas: una lista ordenada de closures que se ejecutan en orden.

use super::world::World;
use crate::time::Time;

type FnSistema = Box<dyn FnMut(&mut World, &Time)>;

struct Sistema {
    nombre: &'static str,
    ejecutar: FnSistema,
}

/// Conjunto ordenado de sistemas. Normalmente tendrás uno para la lógica fija
/// y otro para la lógica por fotograma.
#[derive(Default)]
pub struct Schedule {
    sistemas: Vec<Sistema>,
}

impl Schedule {
    pub fn new() -> Self {
        Self::default()
    }

    /// Añade un sistema al final. Se ejecutan en el orden en que se añaden.
    pub fn add_system(
        &mut self,
        nombre: &'static str,
        sistema: impl FnMut(&mut World, &Time) + 'static,
    ) -> &mut Self {
        self.sistemas.push(Sistema {
            nombre,
            ejecutar: Box::new(sistema),
        });
        self
    }

    pub fn run(&mut self, mundo: &mut World, tiempo: &Time) {
        for sistema in &mut self.sistemas {
            (sistema.ejecutar)(mundo, tiempo);
        }
    }

    /// Nombres de los sistemas registrados (útil para depurar y, más adelante, para el editor).
    pub fn nombres(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.sistemas.iter().map(|s| s.nombre)
    }
}
