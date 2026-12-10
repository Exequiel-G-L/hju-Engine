//! Registro de componentes: le enseña al motor a guardar y cargar cada tipo de componente por nombre.
//!
//! Rust no puede "preguntar" a una entidad qué componentes tiene, así que cada tipo que quieras
//! guardar en una escena (o mostrar en el Inspector del editor) se registra una vez con su nombre:
//!
//! ```
//! use hju_core::prelude::*;
//! let mut registro = ComponentRegistry::with_core_components();
//! // registro.register::<MiComponente>("MiComponente");  // requiere Serialize + Deserialize
//! ```
//!
//! El formato intermedio es JSON (`serde_json::Value`): sirve para guardar a archivo, para
//! los prefabs y para el Inspector. Esto solo se usa al guardar, cargar o editar: nunca en el
//! bucle del juego, así que no cuesta rendimiento.

use std::any::Any;
use std::collections::{BTreeMap, HashMap};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::components::{
    Active, Camera, Light, Name, Tag, Transform, Transform2D,
};
use crate::ecs::{Entity, World};

/// Cómo se guarda, se lee y se inserta un tipo de componente concreto.
struct Entrada {
    nombre: String,
    /// Lee el componente de una entidad y lo convierte a JSON (`None` si no lo tiene).
    serializar: fn(&World, Entity) -> Option<Value>,
    /// Convierte JSON a componente sin tocar el mundo (sirve para validar antes de cargar).
    parsear: fn(&Value) -> Result<Box<dyn Any>, String>,
    /// Inserta un componente ya parseado en una entidad.
    insertar: fn(&mut World, Entity, Box<dyn Any>),
}

/// Registro de los tipos de componente que se pueden guardar y cargar por nombre.
#[derive(Default)]
pub struct ComponentRegistry {
    entradas: Vec<Entrada>,
    por_nombre: HashMap<String, usize>,
}

impl ComponentRegistry {
    /// Registro vacío.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registro con los componentes del núcleo: `Transform2D`, `Transform`, `Camera`,
    /// `Light`, `Name`, `Tag` y `Active`. Los demás crates añaden los suyos
    /// (por ejemplo `hju_physics::register_components`).
    pub fn with_core_components() -> Self {
        let mut registro = Self::new();
        registro.register::<Transform2D>("Transform2D");
        registro.register::<Transform>("Transform");
        registro.register::<Camera>("Camera");
        registro.register::<Light>("Light");
        registro.register::<Name>("Name");
        registro.register::<Tag>("Tag");
        registro.register::<Active>("Active");
        registro
    }

    /// Registra un tipo de componente con un nombre único. Si el nombre ya existía,
    /// se reemplaza su entrada.
    ///
    /// Los componentes con referencias a recursos de GPU (como `MeshRenderer`) no se pueden
    /// registrar tal cual: guardan identificadores que solo valen durante esa ejecución.
    pub fn register<T>(&mut self, nombre: &str)
    where
        T: Serialize + DeserializeOwned + 'static,
    {
        let entrada = Entrada {
            nombre: nombre.to_string(),
            serializar: serializar_generico::<T>,
            parsear: parsear_generico::<T>,
            insertar: insertar_generico::<T>,
        };
        match self.por_nombre.get(nombre) {
            Some(&indice) => self.entradas[indice] = entrada,
            None => {
                self.por_nombre.insert(nombre.to_string(), self.entradas.len());
                self.entradas.push(entrada);
            }
        }
    }

    /// ¿Hay un componente registrado con ese nombre?
    pub fn is_registered(&self, nombre: &str) -> bool {
        self.por_nombre.contains_key(nombre)
    }

    /// Nombres de todos los componentes registrados, en orden de registro.
    pub fn names(&self) -> Vec<&str> {
        self.entradas.iter().map(|e| e.nombre.as_str()).collect()
    }

    /// El componente `nombre` de una entidad como JSON (para el Inspector o para guardar).
    /// `None` si el nombre no está registrado o la entidad no lo tiene.
    pub fn serialize_component(&self, mundo: &World, entidad: Entity, nombre: &str) -> Option<Value> {
        let &indice = self.por_nombre.get(nombre)?;
        (self.entradas[indice].serializar)(mundo, entidad)
    }

    /// Guarda en `salida` todos los componentes registrados que tenga la entidad.
    pub(crate) fn serialize_all(
        &self,
        mundo: &World,
        entidad: Entity,
        salida: &mut BTreeMap<String, Value>,
    ) {
        for entrada in &self.entradas {
            if let Some(valor) = (entrada.serializar)(mundo, entidad) {
                salida.insert(entrada.nombre.clone(), valor);
            }
        }
    }

    pub(crate) fn index_of(&self, nombre: &str) -> Option<usize> {
        self.por_nombre.get(nombre).copied()
    }

    pub(crate) fn parse(&self, indice: usize, valor: &Value) -> Result<Box<dyn Any>, String> {
        (self.entradas[indice].parsear)(valor)
    }

    pub(crate) fn insert_boxed(
        &self,
        indice: usize,
        mundo: &mut World,
        entidad: Entity,
        componente: Box<dyn Any>,
    ) {
        (self.entradas[indice].insertar)(mundo, entidad, componente);
    }
}

fn serializar_generico<T: Serialize + 'static>(mundo: &World, entidad: Entity) -> Option<Value> {
    mundo
        .with::<T, _>(entidad, |c| serde_json::to_value(c).ok())
        .flatten()
        .map(|mut valor| {
            compactar_numeros(&mut valor);
            valor
        })
}

fn parsear_generico<T: DeserializeOwned + 'static>(valor: &Value) -> Result<Box<dyn Any>, String> {
    serde_json::from_value::<T>(valor.clone())
        .map(|c| Box::new(c) as Box<dyn Any>)
        .map_err(|e| e.to_string())
}

fn insertar_generico<T: 'static>(mundo: &mut World, entidad: Entity, componente: Box<dyn Any>) {
    if let Ok(c) = componente.downcast::<T>() {
        mundo.insert(entidad, *c);
    }
}

/// Los `f32` se guardan en JSON como `f64`, y 0.1 saldría como 0.10000000149011612.
/// Aquí se vuelve a escribir cada número que en realidad sea un `f32` con su forma corta ("0.1").
/// Los números que no caben exactamente en un `f32` no se tocan.
fn compactar_numeros(valor: &mut Value) {
    match valor {
        Value::Number(n) => {
            if !n.is_f64() {
                return;
            }
            let Some(f) = n.as_f64() else { return };
            let como_f32 = f as f32;
            if !como_f32.is_finite() || f64::from(como_f32) != f {
                return;
            }
            if let Ok(corto) = como_f32.to_string().parse::<f64>() {
                if let Some(nuevo) = serde_json::Number::from_f64(corto) {
                    *n = nuevo;
                }
            }
        }
        Value::Array(lista) => lista.iter_mut().for_each(compactar_numeros),
        Value::Object(mapa) => mapa.values_mut().for_each(compactar_numeros),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glam::Vec3;

    #[test]
    fn el_registro_basico_tiene_los_componentes_del_nucleo() {
        let registro = ComponentRegistry::with_core_components();
        for nombre in [
            "Transform2D",
            "Transform",
            "Camera",
            "Light",
            "Name",
        ] {
            assert!(registro.is_registered(nombre), "falta {nombre}");
        }
        assert!(!registro.is_registered("Inventado"));
    }

    #[test]
    fn un_componente_se_convierte_a_json_con_numeros_cortos() {
        let registro = ComponentRegistry::with_core_components();
        let mut mundo = World::new();
        let e = mundo.spawn();
        mundo.insert(e, Transform::from_xyz(0.1, 2.5, -3.0));
        let valor = registro.serialize_component(&mundo, e, "Transform").unwrap();
        let texto = serde_json::to_string(&valor).unwrap();
        assert!(texto.contains("0.1"), "{texto}");
        assert!(!texto.contains("0.10000"), "{texto}");
    }

    #[test]
    fn una_entidad_sin_el_componente_devuelve_none() {
        let registro = ComponentRegistry::with_core_components();
        let mut mundo = World::new();
        let e = mundo.spawn();
        assert!(registro.serialize_component(&mundo, e, "Transform").is_none());
        assert!(registro.serialize_component(&mundo, e, "NoExiste").is_none());
    }

    #[test]
    fn ida_y_vuelta_de_un_componente_conserva_sus_valores() {
        let registro = ComponentRegistry::with_core_components();
        let mut mundo = World::new();
        let origen = mundo.spawn();
        let original = Transform::from_xyz(1.5, -2.25, 0.1).with_scale(Vec3::new(2.0, 1.0, 0.5));
        mundo.insert(origen, original);

        let valor = registro.serialize_component(&mundo, origen, "Transform").unwrap();
        let indice = registro.index_of("Transform").unwrap();
        let caja = registro.parse(indice, &valor).unwrap();
        let destino = mundo.spawn();
        registro.insert_boxed(indice, &mut mundo, destino, caja);

        assert_eq!(mundo.get_copy::<Transform>(destino), Some(original));
    }

    #[test]
    fn un_valor_invalido_da_un_error_en_vez_de_un_panico() {
        let registro = ComponentRegistry::with_core_components();
        let indice = registro.index_of("Transform").unwrap();
        let malo = serde_json::json!({ "position": "no es un vector" });
        assert!(registro.parse(indice, &malo).is_err());
    }

    #[test]
    fn registrar_dos_veces_el_mismo_nombre_reemplaza_sin_duplicar() {
        let mut registro = ComponentRegistry::new();
        registro.register::<Name>("Nombre");
        registro.register::<Name>("Nombre");
        assert_eq!(registro.names(), vec!["Nombre"]);
    }

    #[test]
    fn los_numeros_que_no_son_f32_no_se_alteran() {
        let mut valor = serde_json::json!({ "a": 0.1, "b": 2.5, "c": 7 });
        compactar_numeros(&mut valor);
        // 0.1 como f64 no cabe exactamente en un f32: se conserva tal cual.
        assert_eq!(valor["a"].as_f64(), Some(0.1));
        assert_eq!(valor["b"].as_f64(), Some(2.5));
        assert_eq!(valor["c"].as_i64(), Some(7));
    }
}
