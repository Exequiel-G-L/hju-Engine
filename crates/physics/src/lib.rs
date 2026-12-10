//! Física 3D de H J U Engine: envoltorio sobre rapier3d integrado con el ECS, con la forma de Unity.
//!
//! Uso básico:
//! 1. Dale a una entidad un `Transform` y un `BoxCollider` o `SphereCollider`.
//!    - Sin `Rigidbody`: es un obstáculo fijo (suelo, paredes).
//!    - Con `Rigidbody`: se mueve por la física.
//!    - Con `is_trigger = true`: no bloquea; solo avisa de lo que entra y sale.
//! 2. Crea un `Physics` una sola vez.
//! 3. En el paso fijo, llama a `fisica.step(&mut mundo, dt)`: crea los cuerpos nuevos, simula,
//!    copia las posiciones al `Transform` y deja los eventos en `fisica.events()`.

mod componentes;
mod mundo;

pub use componentes::{BoxCollider, Rigidbody, SphereCollider};
pub use mundo::{Physics, PhysicsEvent};

/// Registra los componentes de física 3D para poder guardarlos y cargarlos en escenas.
/// Llámalo una vez al crear el `ComponentRegistry`.
pub fn register_components(registro: &mut hju_core::registry::ComponentRegistry) {
    registro.register::<Rigidbody>("Rigidbody");
    registro.register::<BoxCollider>("BoxCollider");
    registro.register::<SphereCollider>("SphereCollider");
}

#[cfg(test)]
mod tests {
    use super::*;
    use hju_core::prelude::*;

    #[test]
    fn la_fisica_3d_se_guarda_y_se_carga_en_una_escena() {
        let mut registro = ComponentRegistry::with_core_components();
        register_components(&mut registro);

        let mut mundo = World::new();
        // Un suelo fijo (solo collider) y una caja con física.
        let suelo = mundo.spawn();
        mundo.insert(suelo, Transform::from_xyz(0.0, -0.5, 0.0));
        mundo.insert(suelo, BoxCollider::new(Vec3::new(20.0, 1.0, 20.0)));
        let caja = mundo.spawn();
        mundo.insert(caja, Transform::from_xyz(0.0, 5.0, 0.0));
        mundo.insert(caja, Rigidbody::default().with_mass(2.0));
        mundo.insert(caja, BoxCollider::new(Vec3::ONE).with_bounciness(0.8));
        mundo.insert(caja, SphereCollider::new(0.75).with_is_trigger(true));

        let texto = SceneData::capture_world(&mundo, &registro).to_json().unwrap();
        let datos = SceneData::from_json(&texto).unwrap();
        let mut destino = World::new();
        let informe = datos.instantiate(&mut destino, &registro).unwrap();

        let (suelo_cargado, caja_cargada) = (informe.entities[0], informe.entities[1]);
        assert!(!destino.has::<Rigidbody>(suelo_cargado));
        assert_eq!(
            destino.get_copy::<Rigidbody>(caja_cargada),
            Some(Rigidbody::default().with_mass(2.0))
        );
        assert_eq!(
            destino.get_copy::<BoxCollider>(caja_cargada),
            Some(BoxCollider::new(Vec3::ONE).with_bounciness(0.8))
        );
        assert_eq!(
            destino.get_copy::<SphereCollider>(caja_cargada),
            Some(SphereCollider::new(0.75).with_is_trigger(true))
        );

        // Y la caja cargada cae por la gravedad al simular, igual que una creada a mano.
        let mut fisica = Physics::new();
        for _ in 0..30 {
            fisica.step(&mut destino, 1.0 / 60.0);
        }
        let y = destino.get_copy::<Transform>(caja_cargada).unwrap().position.y;
        assert!(y < 5.0, "la entidad cargada no cayó: {y}");
    }

    #[test]
    fn los_campos_omitidos_en_un_archivo_toman_valores_de_unity() {
        let mut registro = ComponentRegistry::with_core_components();
        register_components(&mut registro);
        let texto = r#"{"entities":[{"id":0,"components":{"Rigidbody":{},"BoxCollider":{"size":[2,2,2]}}}]}"#;
        let mut mundo = World::new();
        let informe = SceneData::from_json(texto)
            .unwrap()
            .instantiate(&mut mundo, &registro)
            .unwrap();
        let e = informe.entities[0];
        assert_eq!(mundo.get_copy::<Rigidbody>(e), Some(Rigidbody::default()));
        let caja = mundo.get_copy::<BoxCollider>(e).unwrap();
        assert_eq!(caja.size, Vec3::splat(2.0));
        assert!(!caja.is_trigger);
        assert_eq!(caja.friction, 0.6);
    }
}
