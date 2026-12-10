//! Demo de la Fase 3: escena 3D con luces, cámara libre y física.
//!  - Una pirámide de cajas y varias pelotas que botan sobre el suelo.
//!  - Una zona verde en el suelo es un TRIGGER: no bloquea, pero cuenta lo que hay dentro
//!    (mira el título de la ventana).
//!  - Una luz direccional suave y una luz puntual (la bolita clara) que orbita la escena.
//!  - WASD: moverse. Espacio / Shift izquierdo: subir / bajar. Mouse: mirar.
//!  - F: lanza una caja delante de la cámara. Clic izquierdo: vuelve a capturar el cursor.
//!  - Esc: libera el cursor y sale.

use hju_core::prelude::*;
use hju_physics::{BoxCollider, Physics, Rigidbody, SphereCollider};
use hju_render::{
    Color, Material, MaterialId, MeshData, MeshId, MeshRenderer, Renderer, TextureFilter,
    TextureId,
};
use hju_window::{run, App, Context, KeyCode, MouseButton, WindowConfig};

// ---- Constantes ----

/// Sensibilidad del mouse (radianes por píxel) y velocidad de la cámara (unidades por segundo).
const SENSIBILIDAD: f32 = 0.0025;
const VELOCIDAD_CAMARA: f32 = 6.0;
/// Límite de mirada arriba/abajo (un poco menos de 90 grados para no dar la vuelta).
const LIMITE_PITCH: f32 = 1.54;
/// Para no saturar la simulación al lanzar muchas cajas.
const MAX_CUERPOS: usize = 400;

// ---- Componentes de la demo ----

/// Mueve la entidad en círculo alrededor del centro de la escena.
struct Orbita {
    radio: f32,
    altura: f32,
    velocidad: f32,
}

/// Mallas y materiales que usan las cajas y las pelotas (se crean una vez).
#[derive(Clone, Copy)]
struct Recursos {
    malla_cubo: MeshId,
    malla_esfera: MeshId,
    mat_cajas: [MaterialId; 3],
    mat_pelotas: [MaterialId; 2],
}

/// Orientación de la cámara: primero gira a izquierda/derecha (yaw) y luego arriba/abajo (pitch).
fn rotacion_camara(yaw: f32, pitch: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch)
}

struct Demo {
    mundo: World,
    fisica: Physics,
    camara: Option<Entity>,
    recursos: Option<Recursos>,
    yaw: f32,
    pitch: f32,
    primera_vez: bool,
    lanzadas: usize,
    zona: Option<Entity>,
    en_zona: i32,
    sistemas_frame: Schedule,
    renderer: Option<Renderer>,
    fps_tiempo: f32,
    fps_cuadros: u32,
}

impl Demo {
    fn new() -> Self {
        // Sistema por fotograma: la luz recorre un círculo.
        let mut sistemas_frame = Schedule::new();
        sistemas_frame.add_system("orbitar", |mundo, tiempo| {
            let t = tiempo.time as f32;
            mundo.each2_mut::<Transform, Orbita>(|_, transform, orbita| {
                let angulo = t * orbita.velocidad;
                transform.position = Vec3::new(
                    angulo.cos() * orbita.radio,
                    orbita.altura,
                    angulo.sin() * orbita.radio,
                );
            });
        });

        Self {
            mundo: World::new(),
            fisica: Physics::new(),
            camara: None,
            recursos: None,
            yaw: 0.0,
            pitch: -0.32,
            primera_vez: true,
            lanzadas: 0,
            zona: None,
            en_zona: 0,
            sistemas_frame,
            renderer: None,
            fps_tiempo: 0.0,
            fps_cuadros: 0,
        }
    }

    /// Cámara libre: el mouse gira la vista y WASD / Espacio / Shift la mueven.
    fn mover_camara(&mut self, ctx: &Context) {
        let Some(camara) = self.camara else { return };

        // Mirar con el mouse. Mouse a la derecha = girar a la derecha; mouse arriba = mirar arriba.
        let delta = ctx.input.mouse_delta();
        self.yaw -= delta.x * SENSIBILIDAD;
        self.pitch = (self.pitch - delta.y * SENSIBILIDAD).clamp(-LIMITE_PITCH, LIMITE_PITCH);
        let rotacion = rotacion_camara(self.yaw, self.pitch);

        // Dirección de movimiento según lo que se pulsa (adelante y derecha siguen la mirada).
        let eje = |mas: KeyCode, menos: KeyCode| -> f32 {
            (ctx.input.key_down(mas) as i32 - ctx.input.key_down(menos) as i32) as f32
        };
        let adelante = rotacion * Vec3::NEG_Z;
        let derecha = rotacion * Vec3::X;
        let direccion = adelante * eje(KeyCode::KeyW, KeyCode::KeyS)
            + derecha * eje(KeyCode::KeyD, KeyCode::KeyA)
            + Vec3::Y * eje(KeyCode::Space, KeyCode::ShiftLeft);
        let paso = direccion.normalize_or_zero() * VELOCIDAD_CAMARA * ctx.time.delta_time;

        self.mundo.with_mut::<Transform, _>(camara, |transform| {
            transform.rotation = rotacion;
            transform.position += paso;
        });
    }

    /// Lanza una caja justo delante de la cámara.
    fn lanzar_caja(&mut self) {
        let (Some(camara), Some(recursos)) = (self.camara, self.recursos) else {
            return;
        };
        if self.fisica.body_count() >= MAX_CUERPOS {
            return;
        }
        let Some(transform) = self.mundo.get_copy::<Transform>(camara) else {
            return;
        };
        let posicion = transform.position + transform.forward() * 2.5;
        let material = recursos.mat_cajas[self.lanzadas % recursos.mat_cajas.len()];
        self.lanzadas += 1;
        anadir_caja(&mut self.mundo, &recursos, material, posicion, 1.0);
    }
}

impl App for Demo {
    fn init(&mut self, ctx: &mut Context) {
        let (ancho, alto) = ctx.size();
        let mut renderer = pollster::block_on(Renderer::new(ctx.window.clone(), ancho, alto, true))
            .expect("no se pudo iniciar el renderer");
        renderer.clear_color = Color::rgb(0.08, 0.10, 0.14);

        let (camara, recursos) =
            crear_escena(&mut self.mundo, &mut renderer, self.yaw, self.pitch);
        self.camara = Some(camara);
        self.zona = self.mundo.find("Zona").map(|go| go.entity());
        self.recursos = Some(recursos);
        self.renderer = Some(renderer);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        // La física avanza a paso fijo, igual que el resto de la simulación.
        self.fisica.step(&mut self.mundo, ctx.time.fixed_delta_time);

        // Eventos de física: contamos lo que entra y sale de la zona trigger.
        if let Some(zona) = self.zona {
            for evento in self.fisica.events() {
                if evento.is_trigger() && evento.involves(zona) {
                    self.en_zona += if evento.is_enter() { 1 } else { -1 };
                }
            }
        }
    }

    fn update(&mut self, ctx: &mut Context) {
        // Esc: liberamos el cursor y salimos.
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.set_cursor_captured(false);
            ctx.request_exit();
        }

        // Capturamos el cursor al empezar y cada vez que se hace clic (por si se perdió el foco).
        if self.primera_vez || ctx.input.mouse_pressed(MouseButton::Left) {
            ctx.set_cursor_captured(true);
            self.primera_vez = false;
        }

        self.mover_camara(ctx);

        if ctx.input.key_pressed(KeyCode::KeyF) {
            self.lanzar_caja();
        }

        self.sistemas_frame.run(&mut self.mundo, &ctx.time);

        // FPS en el título (se reasigna un String una vez por segundo, no por fotograma).
        self.fps_tiempo += ctx.time.delta_time;
        self.fps_cuadros += 1;
        if self.fps_tiempo >= 1.0 {
            ctx.window.set_title(&format!(
                "H J U Engine - scene3d_demo | {} FPS | {} cuerpos | {} en la zona verde",
                self.fps_cuadros,
                self.fisica.body_count(),
                self.en_zona
            ));
            self.fps_tiempo = 0.0;
            self.fps_cuadros = 0;
        }
    }

    fn render(&mut self, ctx: &mut Context) {
        if let Some(renderer) = self.renderer.as_mut() {
            // Solo 3D: sin cámara 2D no se dibujan sprites.
            if let Err(e) = renderer.render_frame(&self.mundo, None) {
                eprintln!("Error de render: {e}");
                ctx.request_exit();
            }
        }
    }

    fn resized(&mut self, _ctx: &mut Context, ancho: u32, alto: u32) {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.resize(ancho, alto);
        }
    }
}

/// Añade una caja dinámica de arista `lado`. La malla del cubo mide 2, así que la escala es `lado / 2`,
/// y el collider usa las medias longitudes (`lado / 2`).
fn anadir_caja(
    mundo: &mut World,
    recursos: &Recursos,
    material: MaterialId,
    posicion: Vec3,
    lado: f32,
) {
    let mitad = lado * 0.5;
    let e = mundo.spawn();
    mundo.insert(
        e,
        Transform::from_position(posicion).with_scale(Vec3::splat(mitad)),
    );
    mundo.insert(e, MeshRenderer::new(recursos.malla_cubo, material));
    // La malla del cubo mide 2: el collider describe la forma SIN escalar y la escala del Transform la ajusta.
    mundo.insert(e, Rigidbody::default());
    mundo.insert(e, BoxCollider::new(Vec3::splat(2.0)));
}

/// Añade una pelota dinámica que rebota. La malla de la esfera tiene radio 1, así que la escala es el radio.
fn anadir_pelota(
    mundo: &mut World,
    recursos: &Recursos,
    material: MaterialId,
    posicion: Vec3,
    radio: f32,
) {
    let e = mundo.spawn();
    mundo.insert(
        e,
        Transform::from_position(posicion).with_scale(Vec3::splat(radio)),
    );
    mundo.insert(e, MeshRenderer::new(recursos.malla_esfera, material));
    // La malla de la esfera tiene radio 1: la escala del Transform la lleva al radio pedido.
    mundo.insert(e, Rigidbody::default());
    mundo.insert(e, SphereCollider::new(1.0).with_bounciness(0.75));
}

/// Crea mallas, materiales y entidades de la demo. Devuelve la cámara y los recursos reutilizables.
fn crear_escena(
    mundo: &mut World,
    renderer: &mut Renderer,
    yaw: f32,
    pitch: f32,
) -> (Entity, Recursos) {
    // --- Mallas (se suben una sola vez) ---
    let malla_suelo = renderer.create_mesh(&MeshData::plane(24.0, 24.0));
    let malla_cubo = renderer.create_mesh(&MeshData::cube(2.0));
    let malla_esfera = renderer.create_mesh(&MeshData::sphere(1.0, 32, 16));

    // --- Materiales ---
    let tablero = crear_textura_tablero(renderer);
    let mat_suelo = renderer.create_material(
        &Material::new(Color::WHITE)
            .with_texture(tablero)
            .with_specular(0.05, 8.0),
    );
    let colores_cajas = [
        Color::rgb(0.9, 0.25, 0.2),
        Color::rgb(0.95, 0.7, 0.2),
        Color::rgb(0.3, 0.75, 0.4),
    ];
    let mat_cajas = colores_cajas
        .map(|c| renderer.create_material(&Material::new(c).with_specular(0.4, 32.0)));
    let colores_pelotas = [Color::rgb(0.2, 0.45, 0.95), Color::rgb(0.8, 0.3, 0.85)];
    let mat_pelotas = colores_pelotas
        .map(|c| renderer.create_material(&Material::new(c).with_specular(0.9, 96.0)));
    let mat_luz =
        renderer.create_material(&Material::new(Color::rgb(1.0, 0.95, 0.7)).with_specular(0.0, 1.0));

    let recursos = Recursos {
        malla_cubo,
        malla_esfera,
        mat_cajas,
        mat_pelotas,
    };

    // --- Suelo visible (solo dibujo) ---
    let suelo = mundo.spawn();
    mundo.insert(suelo, Transform::default());
    mundo.insert(suelo, MeshRenderer::new(malla_suelo, mat_suelo));

    // --- Suelo físico (invisible): una caja de 24 x 1 x 24 cuya cara superior queda en y = 0.
    //     Sin Rigidbody, es un obstáculo fijo. ---
    let suelo_fisico = mundo.spawn();
    mundo.insert(suelo_fisico, Transform::from_xyz(0.0, -0.5, 0.0));
    mundo.insert(suelo_fisico, BoxCollider::new(Vec3::new(24.0, 1.0, 24.0)));

    // --- Zona trigger: no bloquea, solo avisa de lo que entra y sale. Una placa verde la marca. ---
    let malla_zona = renderer.create_mesh(&MeshData::plane(3.0, 3.0));
    let mat_zona =
        renderer.create_material(&Material::new(Color::rgb(0.2, 0.8, 0.3)).with_specular(0.0, 1.0));
    let zona = mundo.create_game_object("Zona");
    zona.add_component(mundo, Transform::from_xyz(3.0, 1.0, 1.5));
    zona.add_component(
        mundo,
        BoxCollider::new(Vec3::new(3.0, 2.0, 3.0)).with_is_trigger(true),
    );
    let placa = mundo.spawn();
    mundo.insert(placa, Transform::from_xyz(3.0, 0.02, 1.5));
    mundo.insert(placa, MeshRenderer::new(malla_zona, mat_zona));

    // --- Pirámide de cajas de 1 x 1 x 1 (4 + 3 + 2 + 1), con un hueco mínimo para evitar vibraciones ---
    let paso = 1.05;
    for fila in 0..4 {
        let cantidad = 4 - fila;
        let inicio = -(cantidad as f32 - 1.0) * paso * 0.5;
        for i in 0..cantidad {
            let x = inicio + i as f32 * paso;
            let y = 0.5 + fila as f32 * 1.02;
            let material = mat_cajas[(fila + i) % mat_cajas.len()];
            anadir_caja(mundo, &recursos, material, Vec3::new(x, y, -2.0), 1.0);
        }
    }

    // --- Pelotas que caen y botan ---
    for i in 0..6 {
        let x = -4.5 + i as f32 * 1.8;
        let altura = 4.0 + (i % 3) as f32 * 1.5;
        let material = mat_pelotas[i % mat_pelotas.len()];
        anadir_pelota(mundo, &recursos, material, Vec3::new(x, altura, 1.5), 0.5);
    }

    // --- Luz direccional (el "sol", suave) ---
    let sol = mundo.spawn();
    mundo.insert(sol, Transform::default().looking_to(Vec3::new(-0.4, -1.0, -0.3)));
    mundo.insert(sol, Light::directional(Vec3::new(1.0, 0.97, 0.9), 0.6));

    // --- Luz puntual que orbita, con una bolita visible para ver dónde está ---
    let luz = mundo.spawn();
    mundo.insert(
        luz,
        Transform::from_xyz(4.0, 3.0, 0.0).with_scale(Vec3::splat(0.15)),
    );
    mundo.insert(luz, Light::point(Vec3::new(1.0, 0.85, 0.6), 1.6, 14.0));
    mundo.insert(luz, MeshRenderer::new(malla_esfera, mat_luz));
    mundo.insert(
        luz,
        Orbita {
            radio: 4.5,
            altura: 2.5,
            velocidad: 0.8,
        },
    );

    // --- Cámara ---
    let camara = mundo.spawn();
    mundo.insert(
        camara,
        Transform::from_xyz(0.0, 4.5, 11.0).with_rotation(rotacion_camara(yaw, pitch)),
    );
    mundo.insert(camara, Camera::default());

    (camara, recursos)
}

/// Textura procedural de tablero (64x64, celdas de 8 píxeles) para el suelo.
/// Así la demo no necesita archivos de imagen.
fn crear_textura_tablero(renderer: &mut Renderer) -> TextureId {
    const N: u32 = 64;
    let mut pixeles = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let claro = ((x / 8) + (y / 8)) % 2 == 0;
            let v: u8 = if claro { 225 } else { 110 };
            let i = ((y * N + x) * 4) as usize;
            pixeles[i] = v;
            pixeles[i + 1] = v;
            pixeles[i + 2] = v;
            pixeles[i + 3] = 255;
        }
    }
    renderer.create_texture_rgba(N, N, &pixeles, TextureFilter::Nearest)
}

fn main() {
    let config = WindowConfig {
        title: "H J U Engine - scene3d_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new()) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
