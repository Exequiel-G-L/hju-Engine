//! Física 2D de H J U Engine: envoltorio sobre rapier2d integrado con el ECS, con la forma de Unity.
//!
//! Uso básico:
//! 1. Dale a una entidad un `Transform2D` y un `BoxCollider2D` o `CircleCollider2D`.
//!    - Sin `Rigidbody2D`: es un obstáculo fijo (suelo, paredes, rampas).
//!    - Con `Rigidbody2D`: se mueve por la física (según su `body_type`).
//!    - Con `is_trigger = true`: no bloquea; solo avisa de lo que entra y sale.
//! 2. Crea un `Physics2D` una sola vez.
//! 3. En el paso fijo, llama a `fisica.step(&mut mundo, dt)`: crea los cuerpos nuevos, simula,
//!    copia posición y rotación al `Transform2D` y deja los eventos en `fisica.events()`.
//!
//! Unidades: la física funciona mejor con objetos de entre 0,1 y 10 unidades (piensa en metros).
//! Si dibujas en píxeles, usa el `zoom` de `Camera2D` para escalar (por ejemplo 40 píxeles por unidad)
//! en vez de poner tamaños de cientos de unidades.

mod componentes;
mod mundo;

pub use componentes::{BodyType2D, BoxCollider2D, CircleCollider2D, Rigidbody2D};
pub use mundo::{Physics2D, PhysicsEvent2D};

/// Registra los componentes de física 2D para poder guardarlos y cargarlos en escenas.
/// Llámalo una vez al crear el `ComponentRegistry`.
pub fn register_components(registro: &mut hju_core::registry::ComponentRegistry) {
    registro.register::<Rigidbody2D>("Rigidbody2D");
    registro.register::<BoxCollider2D>("BoxCollider2D");
    registro.register::<CircleCollider2D>("CircleCollider2D");
}

#[cfg(test)]
mod tests {
    use super::*;
    use hju_core::prelude::*;

    #[test]
    fn la_fisica_2d_se_guarda_y_se_carga_en_una_escena() {
        let mut registro = ComponentRegistry::with_core_components();
        register_components(&mut registro);

        let mut mundo = World::new();
        let suelo = mundo.spawn();
        mundo.insert(suelo, Transform2D::from_xy(0.0, -0.5));
        mundo.insert(suelo, BoxCollider2D::new(Vec2::new(20.0, 1.0)));
        let pelota = mundo.spawn();
        mundo.insert(pelota, Transform2D::from_xy(0.0, 5.0));
        mundo.insert(
            pelota,
            Rigidbody2D::default().with_body_type(BodyType2D::Dynamic).with_mass(2.0),
        );
        mundo.insert(pelota, CircleCollider2D::new(0.5).with_bounciness(0.7));

        let texto = SceneData::capture_world(&mundo, &registro).to_json().unwrap();
        let datos = SceneData::from_json(&texto).unwrap();
        let mut destino = World::new();
        let informe = datos.instantiate(&mut destino, &registro).unwrap();

        let (suelo_cargado, pelota_cargada) = (informe.entities[0], informe.entities[1]);
        assert!(!destino.has::<Rigidbody2D>(suelo_cargado));
        assert_eq!(
            destino.get_copy::<Rigidbody2D>(pelota_cargada),
            Some(Rigidbody2D::default().with_mass(2.0))
        );
        assert_eq!(
            destino.get_copy::<CircleCollider2D>(pelota_cargada),
            Some(CircleCollider2D::new(0.5).with_bounciness(0.7))
        );

        let mut fisica = Physics2D::new();
        for _ in 0..30 {
            fisica.step(&mut destino, 1.0 / 60.0);
        }
        let y = destino.get_copy::<Transform2D>(pelota_cargada).unwrap().position.y;
        assert!(y < 5.0, "la entidad cargada no cayó: {y}");
    }
}
