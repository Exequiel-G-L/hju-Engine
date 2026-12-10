//! Entidades: un índice + una generación para detectar identificadores obsoletos.

/// Identificador de entidad. Si se destruye y su índice se reutiliza,
/// la generación cambia y el identificador viejo deja de ser válido.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    pub(crate) fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    pub fn index(self) -> u32 {
        self.index
    }

    pub fn generation(self) -> u32 {
        self.generation
    }
}

/// Reparte y recicla entidades sin asignar memoria una vez calentados los vectores.
#[derive(Default)]
pub(crate) struct EntityAllocator {
    generaciones: Vec<u32>,
    vivas: Vec<bool>,
    libres: Vec<u32>,
    cantidad_viva: usize,
}

impl EntityAllocator {
    pub(crate) fn allocate(&mut self) -> Entity {
        self.cantidad_viva += 1;
        if let Some(indice) = self.libres.pop() {
            self.vivas[indice as usize] = true;
            Entity::new(indice, self.generaciones[indice as usize])
        } else {
            let indice = self.generaciones.len() as u32;
            self.generaciones.push(0);
            self.vivas.push(true);
            Entity::new(indice, 0)
        }
    }

    /// Libera la entidad. Devuelve `false` si ya no estaba viva.
    pub(crate) fn free(&mut self, entidad: Entity) -> bool {
        if !self.is_alive(entidad) {
            return false;
        }
        let i = entidad.index() as usize;
        self.vivas[i] = false;
        self.generaciones[i] = self.generaciones[i].wrapping_add(1);
        self.libres.push(entidad.index());
        self.cantidad_viva -= 1;
        true
    }

    pub(crate) fn is_alive(&self, entidad: Entity) -> bool {
        let i = entidad.index() as usize;
        self.vivas.get(i) == Some(&true) && self.generaciones[i] == entidad.generation()
    }

    pub(crate) fn alive_count(&self) -> usize {
        self.cantidad_viva
    }

    /// Añade a `salida` todas las entidades vivas, en orden de índice.
    pub(crate) fn collect_alive(&self, salida: &mut Vec<Entity>) {
        for (indice, &viva) in self.vivas.iter().enumerate() {
            if viva {
                salida.push(Entity::new(indice as u32, self.generaciones[indice]));
            }
        }
    }
}
