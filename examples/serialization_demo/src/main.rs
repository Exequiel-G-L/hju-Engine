//! Demo de la Fase 3.5: guardar el mundo como JSON y volver a cargarlo (no abre ventana).
//!
//! 1. Crea un "Jugador" con física y un "Casco" hijo suyo (con una luz).
//! 2. Guarda el mundo en `mundo_guardado.json` (ábrelo con el Bloc de notas).
//! 3. Lee el archivo y crea el mundo otra vez en un `World` nuevo.
//! 4. Instancia el jugador como "prefab" dos veces más, en otras posiciones.

use hju_core::prelude::*;
use hju_physics::{register_components, BoxCollider, Rigidbody};

fn nombre(mundo: &World, entidad: Entity) -> String {
    mundo
        .with::<Name, _>(entidad, |n| n.0.clone())
        .unwrap_or_else(|| "(sin nombre)".to_string())
}

fn main() {
    // Todo componente que se quiera guardar se registra una vez con su nombre.
    let mut registro = ComponentRegistry::with_core_components();
    register_components(&mut registro);
    println!("Componentes registrados: {:?}", registro.names());

    // --- 1) Crear un mundo ---
    let mut mundo = World::new();
    let jugador = mundo.spawn();
    mundo.insert(jugador, Name::new("Jugador"));
    mundo.insert(jugador, Transform::from_xyz(0.0, 3.0, 0.0));
    mundo.insert(jugador, Rigidbody::default());
    mundo.insert(jugador, BoxCollider::new(Vec3::new(0.8, 1.8, 0.8)));

    let casco = mundo.spawn();
    mundo.insert(casco, Name::new("Casco"));
    mundo.insert(casco, Transform::from_xyz(0.0, 1.0, 0.0));
    mundo.insert(casco, Light::point(Vec3::new(1.0, 0.8, 0.5), 2.0, 8.0));
    mundo.set_parent(casco, jugador).expect("jerarquía válida");

    // --- 2) Guardar ---
    let datos = SceneData::capture_world(&mundo, &registro);
    let texto = match datos.to_json() {
        Ok(texto) => texto,
        Err(e) => {
            eprintln!("Error al guardar: {e}");
            return;
        }
    };
    println!("\n--- mundo_guardado.json ---\n{texto}\n---------------------------");
    if let Err(e) = std::fs::write("mundo_guardado.json", &texto) {
        eprintln!("No se pudo escribir el archivo: {e}");
    }

    // --- 3) Leer y cargar en un mundo nuevo ---
    let leido = match std::fs::read_to_string("mundo_guardado.json")
        .map_err(|e| e.to_string())
        .and_then(|t| SceneData::from_json(&t).map_err(|e| e.to_string()))
    {
        Ok(datos) => datos,
        Err(e) => {
            eprintln!("Error al leer: {e}");
            return;
        }
    };
    let mut mundo_nuevo = World::new();
    match leido.instantiate(&mut mundo_nuevo, &registro) {
        Ok(informe) => {
            println!("Cargadas {} entidades.", informe.entities.len());
            for &entidad in &informe.entities {
                let padre = mundo_nuevo
                    .parent_of(entidad)
                    .map(|p| nombre(&mundo_nuevo, p))
                    .unwrap_or_else(|| "ninguno".to_string());
                println!("  - {} (padre: {})", nombre(&mundo_nuevo, entidad), padre);
            }
        }
        Err(e) => {
            eprintln!("Error al cargar: {e}");
            return;
        }
    }

    // --- 4) Prefab: guardar solo el jugador (con su casco) e instanciarlo varias veces ---
    let prefab = SceneData::capture_tree(&mundo, &registro, jugador);
    for x in [-5.0, 5.0] {
        match prefab.instantiate(&mut mundo_nuevo, &registro) {
            Ok(informe) => {
                // La primera entidad del prefab es la raíz (el jugador): la movemos a otro sitio.
                let raiz = informe.entities[0];
                mundo_nuevo.with_mut::<Transform, _>(raiz, |t| t.position.x = x);
                println!("Prefab instanciado en x = {x}.");
            }
            Err(e) => eprintln!("Error al instanciar el prefab: {e}"),
        }
    }
    println!("Entidades en el mundo nuevo: {}.", mundo_nuevo.entity_count());
}
