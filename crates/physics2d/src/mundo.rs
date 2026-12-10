//! `Physics2D`: el mundo físico (rapier2d), su sincronización con el ECS y los eventos de colisión.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};

use hju_core::prelude::*;
use rapier2d::prelude::{
    ActiveEvents, ChannelEventCollector, ColliderBuilder, ColliderHandle, CollisionEvent,
    PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, Vector,
};

use crate::componentes::{BodyType2D, BoxCollider2D, CircleCollider2D, Rigidbody2D};

/// Algo que pasó entre dos entidades durante el último paso de la simulación
/// (los equivalentes de `OnCollisionEnter2D`, `OnCollisionExit2D`, `OnTriggerEnter2D` y
/// `OnTriggerExit2D`). `a` y `b` son las dos entidades implicadas; el orden no significa nada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicsEvent2D {
    /// Dos colliders sólidos empezaron a tocarse.
    CollisionEnter { a: Entity, b: Entity },
    /// Dos colliders sólidos dejaron de tocarse.
    CollisionExit { a: Entity, b: Entity },
    /// Algo entró en un trigger.
    TriggerEnter { a: Entity, b: Entity },
    /// Algo salió de un trigger.
    TriggerExit { a: Entity, b: Entity },
}

impl PhysicsEvent2D {
    /// Las dos entidades del evento.
    pub fn entities(self) -> (Entity, Entity) {
        match self {
            PhysicsEvent2D::CollisionEnter { a, b }
            | PhysicsEvent2D::CollisionExit { a, b }
            | PhysicsEvent2D::TriggerEnter { a, b }
            | PhysicsEvent2D::TriggerExit { a, b } => (a, b),
        }
    }

    /// ¿Interviene esta entidad?
    pub fn involves(self, entidad: Entity) -> bool {
        let (a, b) = self.entities();
        a == entidad || b == entidad
    }

    /// ¿Es un evento de trigger (y no de choque)?
    pub fn is_trigger(self) -> bool {
        matches!(
            self,
            PhysicsEvent2D::TriggerEnter { .. } | PhysicsEvent2D::TriggerExit { .. }
        )
    }

    /// ¿Es una entrada (y no una salida)?
    pub fn is_enter(self) -> bool {
        matches!(
            self,
            PhysicsEvent2D::CollisionEnter { .. } | PhysicsEvent2D::TriggerEnter { .. }
        )
    }
}

/// Componente interno: enlaza una entidad con su cuerpo y sus colliders dentro de rapier.
/// Lo añade `Physics2D::step` la primera vez que ve la entidad.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CuerpoFisico2D {
    pub(crate) cuerpo: RigidBodyHandle,
    /// Como máximo un `BoxCollider2D` y un `CircleCollider2D` por entidad.
    pub(crate) colliders: [Option<ColliderHandle>; 2],
}

/// Mundo de física 2D. Créalo una vez y llama a `step` en cada paso fijo.
pub struct Physics2D {
    mundo: PhysicsWorld,
    recolector: ChannelEventCollector,
    colisiones: Receiver<CollisionEvent>,
    /// Los otros dos canales de rapier (fuerzas de contacto y desgarros) no se usan,
    /// pero sus receptores deben seguir vivos.
    _otros: Box<dyn std::any::Any>,
    /// Qué entidad es dueña de cada collider (para traducir los eventos).
    entidad_de: HashMap<ColliderHandle, Entity>,
    eventos: Vec<PhysicsEvent2D>,
    /// Lista de trabajo reutilizada entre pasos (evita reservar memoria cada vez).
    pendientes: Vec<Entity>,
}

impl Physics2D {
    /// Mundo nuevo con gravedad (0, -9.81).
    pub fn new() -> Self {
        let (envio_colisiones, colisiones) = channel();
        let (envio_fuerzas, recibo_fuerzas) = channel();
        let (envio_desgarros, recibo_desgarros) = channel();
        Self {
            mundo: PhysicsWorld::default(),
            recolector: ChannelEventCollector::new(envio_colisiones, envio_fuerzas, envio_desgarros),
            colisiones,
            _otros: Box::new((recibo_fuerzas, recibo_desgarros)),
            entidad_de: HashMap::new(),
            eventos: Vec::with_capacity(64),
            pendientes: Vec::with_capacity(64),
        }
    }

    /// Cambia la gravedad (en unidades por segundo al cuadrado).
    pub fn set_gravity(&mut self, gravedad: Vec2) {
        self.mundo.gravity = Vector::new(gravedad.x, gravedad.y);
    }

    /// Cantidad de cuerpos que existen ahora mismo en la simulación.
    pub fn body_count(&self) -> usize {
        self.mundo.bodies.len()
    }

    /// Los eventos de colisión y de trigger del ÚLTIMO paso. Se vacían al empezar el siguiente
    /// `step`, así que léelos justo después de llamarlo.
    pub fn events(&self) -> &[PhysicsEvent2D] {
        &self.eventos
    }

    /// Avanza la simulación `dt` segundos (usa el paso fijo: `tiempo.fixed_delta_time`).
    ///
    /// 1. Crea en rapier los cuerpos y colliders de las entidades nuevas.
    /// 2. Mueve los cuerpos cinemáticos hasta donde pusiste su `Transform2D`.
    /// 3. Simula.
    /// 4. Copia posición y rotación de los cuerpos dinámicos al `Transform2D`
    ///    (la escala no se toca).
    /// 5. Recoge los eventos de colisión (`events`).
    pub fn step(&mut self, mundo: &mut World, dt: f32) {
        if !(dt > 0.0) {
            return; // también descarta NaN
        }
        self.eventos.clear();
        self.registrar_nuevos(mundo);
        self.mover_cinematicos(mundo);

        self.mundo.integration_parameters.dt = dt;
        self.mundo.step_with_events(&(), &self.recolector);

        let fisica = &self.mundo;
        mundo.each2_mut::<Transform2D, CuerpoFisico2D>(|_, transform, cuerpo| {
            if let Some(c) = fisica.bodies.get(cuerpo.cuerpo) {
                if c.is_dynamic() {
                    let p = c.translation();
                    transform.position = Vec2::new(p.x, p.y);
                    transform.rotation = c.rotation().angle();
                }
            }
        });

        self.recoger_eventos();
    }

    /// Quita de la simulación el cuerpo y los colliders de una entidad.
    /// Llámalo cuando destruyas una entidad con física.
    pub fn remove(&mut self, mundo: &mut World, entidad: Entity) {
        if let Some(c) = mundo.remove::<CuerpoFisico2D>(entidad) {
            for handle in c.colliders.into_iter().flatten() {
                self.entidad_de.remove(&handle);
            }
            let _ = self.mundo.remove_body(c.cuerpo);
        }
    }

    /// Crea el cuerpo y los colliders de las entidades que tienen `Transform2D` y al menos un
    /// `Rigidbody2D`, `BoxCollider2D` o `CircleCollider2D`, y todavía no están en la simulación.
    ///
    /// - Con `Rigidbody2D`: según su `body_type` (dinámico, cinemático o estático).
    /// - Sin `Rigidbody2D`: obstáculo fijo.
    fn registrar_nuevos(&mut self, mundo: &mut World) {
        self.pendientes.clear();
        let pendientes = &mut self.pendientes;
        mundo.each::<BoxCollider2D>(|entidad, _| pendientes.push(entidad));
        mundo.each::<CircleCollider2D>(|entidad, _| pendientes.push(entidad));
        mundo.each::<Rigidbody2D>(|entidad, _| pendientes.push(entidad));

        for i in 0..self.pendientes.len() {
            let entidad = self.pendientes[i];
            if mundo.has::<CuerpoFisico2D>(entidad) {
                continue; // ya registrada (una entidad puede salir en varias listas)
            }
            let Some(transform) = mundo.get_copy::<Transform2D>(entidad) else {
                continue; // sin Transform2D no sabemos dónde ponerla
            };
            let rigidbody = mundo.get_copy::<Rigidbody2D>(entidad);
            let caja = mundo.get_copy::<BoxCollider2D>(entidad);
            let circulo = mundo.get_copy::<CircleCollider2D>(entidad);

            // --- Cuerpo ---
            let base = match rigidbody.map(|rb| rb.body_type) {
                Some(BodyType2D::Dynamic) => RigidBodyBuilder::dynamic(),
                Some(BodyType2D::Kinematic) => RigidBodyBuilder::kinematic_position_based(),
                Some(BodyType2D::Static) | None => RigidBodyBuilder::fixed(),
            };
            let mut constructor_cuerpo = base
                .translation(Vector::new(transform.position.x, transform.position.y))
                .rotation(transform.rotation);
            if let Some(rb) = rigidbody {
                constructor_cuerpo = constructor_cuerpo.gravity_scale(rb.gravity_scale);
            }

            // --- Colliders (las medidas se multiplican por la escala, como en Unity) ---
            let escala = transform.scale.abs();
            let es_dinamico = rigidbody.map_or(false, |rb| rb.body_type == BodyType2D::Dynamic);
            // La masa se reparte entre los colliders sólidos (los triggers no pesan).
            let solidos = [
                caja.filter(|c| !c.is_trigger).is_some(),
                circulo.filter(|c| !c.is_trigger).is_some(),
            ]
            .iter()
            .filter(|&&s| s)
            .count();
            let masa_por_collider = match rigidbody {
                Some(rb) if es_dinamico && rb.mass > 0.0 && solidos > 0 => {
                    Some(rb.mass / solidos as f32)
                }
                _ => None,
            };
            let propiedades = |constructor: ColliderBuilder,
                               desplazamiento: Vec2,
                               trigger: bool,
                               rebote: f32,
                               friccion: f32| {
                let mut c = constructor
                    .translation(Vector::new(
                        desplazamiento.x * escala.x,
                        desplazamiento.y * escala.y,
                    ))
                    .sensor(trigger)
                    .restitution(rebote)
                    .friction(friccion)
                    .active_events(ActiveEvents::COLLISION_EVENTS);
                if let (false, Some(masa)) = (trigger, masa_por_collider) {
                    c = c.mass(masa);
                }
                c
            };
            let mut constructores: Vec<ColliderBuilder> = Vec::with_capacity(2);
            if let Some(c) = caja {
                let mitad = c.size * 0.5 * escala;
                constructores.push(propiedades(
                    ColliderBuilder::cuboid(mitad.x, mitad.y),
                    c.offset,
                    c.is_trigger,
                    c.bounciness,
                    c.friction,
                ));
            }
            if let Some(c) = circulo {
                let radio = c.radius * escala.max_element();
                constructores.push(propiedades(
                    ColliderBuilder::ball(radio),
                    c.offset,
                    c.is_trigger,
                    c.bounciness,
                    c.friction,
                ));
            }

            // --- Insertar en rapier ---
            let cuerpo;
            let mut colliders = [None; 2];
            let mut lista = constructores.into_iter();
            match lista.next() {
                None => {
                    // Un Rigidbody2D sin collider: cae, pero no choca con nada.
                    cuerpo = self.mundo.insert_body(constructor_cuerpo);
                }
                Some(primero) => {
                    let (handle_cuerpo, handle_collider) = self.mundo.insert(constructor_cuerpo, primero);
                    cuerpo = handle_cuerpo;
                    colliders[0] = Some(handle_collider);
                    if let Some(segundo) = lista.next() {
                        colliders[1] = Some(self.mundo.insert_collider(segundo, Some(cuerpo)));
                    }
                }
            }
            for handle in colliders.into_iter().flatten() {
                self.entidad_de.insert(handle, entidad);
            }
            mundo.insert(entidad, CuerpoFisico2D { cuerpo, colliders });
        }
    }

    /// Lleva los cuerpos cinemáticos hasta la posición de su `Transform2D` (solo posición).
    fn mover_cinematicos(&mut self, mundo: &mut World) {
        let fisica = &mut self.mundo;
        let lectura: &World = mundo;
        lectura.each2::<Transform2D, CuerpoFisico2D>(|entidad, transform, cuerpo| {
            let es_cinematico = lectura
                .get_copy::<Rigidbody2D>(entidad)
                .map_or(false, |rb| rb.body_type == BodyType2D::Kinematic);
            if es_cinematico {
                if let Some(c) = fisica.bodies.get_mut(cuerpo.cuerpo) {
                    c.set_next_kinematic_translation(Vector::new(
                        transform.position.x,
                        transform.position.y,
                    ));
                }
            }
        });
    }

    /// Traduce los eventos de rapier (por collider) a eventos por entidad.
    fn recoger_eventos(&mut self) {
        while let Ok(evento) = self.colisiones.try_recv() {
            // Si un collider ya se quitó de la simulación, su evento se ignora.
            let (Some(&a), Some(&b)) = (
                self.entidad_de.get(&evento.collider1()),
                self.entidad_de.get(&evento.collider2()),
            ) else {
                continue;
            };
            let nuevo = match (evento.started(), evento.sensor()) {
                (true, false) => PhysicsEvent2D::CollisionEnter { a, b },
                (false, false) => PhysicsEvent2D::CollisionExit { a, b },
                (true, true) => PhysicsEvent2D::TriggerEnter { a, b },
                (false, true) => PhysicsEvent2D::TriggerExit { a, b },
            };
            self.eventos.push(nuevo);
        }
    }
}

impl Default for Physics2D {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// Un suelo SIN Rigidbody2D (obstáculo fijo) de 20 x 1 cuya cara de arriba queda en y = 0.
    fn crear_suelo(mundo: &mut World) -> Entity {
        let suelo = mundo.spawn();
        mundo.insert(suelo, Transform2D::from_xy(0.0, -0.5));
        mundo.insert(suelo, BoxCollider2D::new(Vec2::new(20.0, 1.0)));
        suelo
    }

    fn crear_bola(mundo: &mut World, altura: f32) -> Entity {
        let bola = mundo.spawn();
        mundo.insert(bola, Transform2D::from_xy(0.0, altura));
        mundo.insert(bola, Rigidbody2D::default());
        mundo.insert(bola, CircleCollider2D::new(0.5));
        bola
    }

    fn transform(mundo: &World, e: Entity) -> Transform2D {
        mundo.get_copy::<Transform2D>(e).unwrap()
    }

    #[test]
    fn los_cuerpos_nuevos_se_registran_una_sola_vez() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        crear_suelo(&mut mundo);
        crear_bola(&mut mundo, 5.0);
        fisica.step(&mut mundo, DT);
        assert_eq!(fisica.body_count(), 2);
        fisica.step(&mut mundo, DT);
        assert_eq!(fisica.body_count(), 2);
    }

    #[test]
    fn caida_libre_sigue_la_gravedad() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let bola = crear_bola(&mut mundo, 5.0);
        // Medio segundo: la altura teórica es 5 - 0,5 * 9,81 * 0,25 = 3,77.
        for _ in 0..30 {
            fisica.step(&mut mundo, DT);
        }
        let y = transform(&mundo, bola).position.y;
        assert!(y > 3.6 && y < 3.9, "altura inesperada: {y}");
    }

    #[test]
    fn la_bola_se_apoya_sobre_un_suelo_sin_rigidbody() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let suelo = crear_suelo(&mut mundo);
        let bola = crear_bola(&mut mundo, 3.0);
        for _ in 0..300 {
            fisica.step(&mut mundo, DT);
        }
        let y = transform(&mundo, bola).position.y;
        assert!(y > 0.4 && y < 0.65, "la bola no quedó sobre el suelo: {y}");
        assert_eq!(transform(&mundo, suelo).position, Vec2::new(0.0, -0.5));
    }

    #[test]
    fn gravity_scale_cero_no_cae() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let bola = crear_bola(&mut mundo, 5.0);
        mundo.insert(bola, Rigidbody2D::default().with_gravity_scale(0.0));
        for _ in 0..60 {
            fisica.step(&mut mundo, DT);
        }
        assert!((transform(&mundo, bola).position.y - 5.0).abs() < 1e-4);
    }

    #[test]
    fn un_cuerpo_cinematico_no_cae_y_sostiene_a_otros() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let plataforma = mundo.spawn();
        mundo.insert(plataforma, Transform2D::from_xy(0.0, 0.0));
        mundo.insert(
            plataforma,
            Rigidbody2D::default().with_body_type(BodyType2D::Kinematic),
        );
        mundo.insert(plataforma, BoxCollider2D::new(Vec2::new(10.0, 1.0)));
        let bola = crear_bola(&mut mundo, 3.0);
        for _ in 0..300 {
            fisica.step(&mut mundo, DT);
        }
        assert_eq!(transform(&mundo, plataforma).position, Vec2::ZERO);
        let y = transform(&mundo, bola).position.y;
        assert!(y > 0.9 && y < 1.15, "la bola no quedó sobre la plataforma: {y}");
    }

    #[test]
    fn un_cuerpo_estatico_con_rigidbody2d_no_se_mueve() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let roca = mundo.spawn();
        mundo.insert(roca, Transform2D::from_xy(0.0, 5.0));
        mundo.insert(
            roca,
            Rigidbody2D::default().with_body_type(BodyType2D::Static),
        );
        mundo.insert(roca, BoxCollider2D::default());
        for _ in 0..60 {
            fisica.step(&mut mundo, DT);
        }
        assert_eq!(transform(&mundo, roca).position, Vec2::new(0.0, 5.0));
    }

    #[test]
    fn la_escala_del_transform_agranda_el_collider() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        // Una caja de 1 x 1 con escala 2 mide 2 x 2: centrada en y = 1, su cara de arriba está en y = 2.
        let caja = mundo.spawn();
        let mut t = Transform2D::from_xy(0.0, 1.0);
        t.scale = Vec2::splat(2.0);
        mundo.insert(caja, t);
        mundo.insert(caja, BoxCollider2D::new(Vec2::ONE));
        let bola = crear_bola(&mut mundo, 5.0);
        for _ in 0..300 {
            fisica.step(&mut mundo, DT);
        }
        let y = transform(&mundo, bola).position.y;
        assert!(y > 2.4 && y < 2.65, "la bola no quedó sobre la caja escalada: {y}");
    }

    #[test]
    fn la_rotacion_inicial_se_respeta_y_la_escala_no_se_modifica() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        fisica.set_gravity(Vec2::ZERO);
        let caja = mundo.spawn();
        let mut t = Transform2D::from_xy(0.0, 2.0);
        t.rotation = 0.7;
        t.scale = Vec2::new(2.0, 3.0);
        mundo.insert(caja, t);
        mundo.insert(caja, Rigidbody2D::default());
        mundo.insert(caja, BoxCollider2D::default());
        fisica.step(&mut mundo, DT);
        let leido = transform(&mundo, caja);
        assert!((leido.rotation - 0.7).abs() < 1e-3);
        assert_eq!(leido.scale, Vec2::new(2.0, 3.0));
    }

    /// Un trigger (sin Rigidbody2D) en y = 2, y una bola que cae atravesándolo.
    fn trigger_y_bola(mundo: &mut World) -> (Entity, Entity) {
        let zona = mundo.spawn();
        mundo.insert(zona, Transform2D::from_xy(0.0, 2.0));
        mundo.insert(
            zona,
            BoxCollider2D::new(Vec2::new(4.0, 1.0)).with_is_trigger(true),
        );
        let bola = crear_bola(mundo, 5.0);
        (zona, bola)
    }

    #[test]
    fn un_trigger_avisa_al_entrar_y_al_salir_pero_no_bloquea() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let (zona, bola) = trigger_y_bola(&mut mundo);

        let mut eventos = Vec::new();
        for _ in 0..150 {
            fisica.step(&mut mundo, DT);
            eventos.extend_from_slice(fisica.events());
        }

        let entrada = eventos
            .iter()
            .position(|e| matches!(e, PhysicsEvent2D::TriggerEnter { .. }))
            .expect("sin entrada");
        let salida = eventos
            .iter()
            .position(|e| matches!(e, PhysicsEvent2D::TriggerExit { .. }))
            .expect("sin salida");
        assert!(entrada < salida);
        assert!(eventos[entrada].involves(zona) && eventos[entrada].involves(bola));
        assert!(eventos[entrada].is_trigger() && eventos[entrada].is_enter());
        assert!(transform(&mundo, bola).position.y < 0.0);
        assert!(eventos.iter().all(|e| e.is_trigger()));
    }

    #[test]
    fn un_choque_genera_un_evento_de_collision_enter() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let suelo = crear_suelo(&mut mundo);
        let bola = crear_bola(&mut mundo, 2.0);

        let mut eventos = Vec::new();
        for _ in 0..120 {
            fisica.step(&mut mundo, DT);
            eventos.extend_from_slice(fisica.events());
        }
        let choque = eventos
            .iter()
            .find(|e| matches!(e, PhysicsEvent2D::CollisionEnter { .. }))
            .expect("no hubo CollisionEnter");
        assert!(choque.involves(suelo) && choque.involves(bola));
        assert!(eventos.iter().all(|e| !e.is_trigger()));
    }

    #[test]
    fn quitar_una_entidad_elimina_su_cuerpo() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let bola = crear_bola(&mut mundo, 5.0);
        fisica.step(&mut mundo, DT);
        assert_eq!(fisica.body_count(), 1);
        fisica.remove(&mut mundo, bola);
        assert_eq!(fisica.body_count(), 0);
        fisica.step(&mut mundo, DT);
        assert!(fisica.events().is_empty());
    }

    #[test]
    fn un_paso_con_tiempo_invalido_no_hace_nada() {
        let mut mundo = World::new();
        let mut fisica = Physics2D::new();
        let bola = crear_bola(&mut mundo, 5.0);
        fisica.step(&mut mundo, 0.0);
        fisica.step(&mut mundo, f32::NAN);
        assert_eq!(fisica.body_count(), 0);
        assert_eq!(transform(&mundo, bola).position.y, 5.0);
    }
}
