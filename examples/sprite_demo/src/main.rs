//! Demo de la Fase 1.
//!  - Flechas: mueven la bola azul (sistema con delta time variable).
//!  - Clic izquierdo: mueve el cuadrado rojo a la posición del mouse (cámara + mouse).
//!  - La bola naranja gira en un sistema de paso fijo.
//!  - Escape: salir.

use hju_core::prelude::*;
use hju_render::{Camera2D, Color, Renderer, SpriteRenderer, TextureFilter, TextureId};
use hju_window::{run, App, Context, KeyCode, MouseButton, WindowConfig};

const VELOCIDAD_JUGADOR: f32 = 320.0; // píxeles por segundo

// ---- Componentes (cualquier tipo 'static puede ser componente) ----

/// Marca a la entidad controlada por el teclado.
struct Jugador;

/// Marca al cuadrado que sigue los clics del mouse.
struct Marcador;

/// Velocidad de giro en radianes por segundo.
struct Giro {
    velocidad: f32,
}

// ---- Recursos ----

/// Dirección pedida por el teclado este fotograma (la rellena `update`, la lee un sistema).
#[derive(Clone, Copy)]
struct Entrada {
    dir: Vec2,
}

struct Demo {
    mundo: World,
    sistemas_fijos: Schedule,
    sistemas_frame: Schedule,
    renderer: Option<Renderer>,
    camara: Camera2D,
    fps_tiempo: f32,
    fps_cuadros: u32,
}

impl Demo {
    fn new() -> Self {
        let mut mundo = World::new();
        mundo.insert_resource(Entrada { dir: Vec2::ZERO });

        // Sistema por fotograma: mover al jugador según la entrada.
        let mut sistemas_frame = Schedule::new();
        sistemas_frame.add_system("movimiento_jugador", |mundo, tiempo| {
            let dir = mundo
                .resource::<Entrada>()
                .map(|e| e.dir)
                .unwrap_or(Vec2::ZERO);
            if dir == Vec2::ZERO {
                return;
            }
            mundo.each2_mut::<Transform2D, Jugador>(|_, transform, _| {
                transform.position += dir * VELOCIDAD_JUGADOR * tiempo.delta_time;
            });
        });

        // Sistema de paso fijo: girar las entidades con `Giro`.
        let mut sistemas_fijos = Schedule::new();
        sistemas_fijos.add_system("girar", |mundo, tiempo| {
            mundo.each2_mut::<Transform2D, Giro>(|_, transform, giro| {
                transform.rotation += giro.velocidad * tiempo.fixed_delta_time;
            });
        });

        Self {
            mundo,
            sistemas_fijos,
            sistemas_frame,
            renderer: None,
            camara: Camera2D::new(),
            fps_tiempo: 0.0,
            fps_cuadros: 0,
        }
    }
}

impl App for Demo {
    fn init(&mut self, ctx: &mut Context) {
        let (ancho, alto) = ctx.size();
        let mut renderer = pollster::block_on(Renderer::new(ctx.window.clone(), ancho, alto, true))
            .expect("no se pudo iniciar el renderer");

        crear_escena(&mut self.mundo, &mut renderer);
        self.renderer = Some(renderer);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        self.sistemas_fijos.run(&mut self.mundo, &ctx.time);
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.request_exit();
        }

        // Teclado -> dirección.
        let mut dir = Vec2::ZERO;
        if ctx.input.key_down(KeyCode::ArrowLeft) {
            dir.x -= 1.0;
        }
        if ctx.input.key_down(KeyCode::ArrowRight) {
            dir.x += 1.0;
        }
        if ctx.input.key_down(KeyCode::ArrowDown) {
            dir.y -= 1.0;
        }
        if ctx.input.key_down(KeyCode::ArrowUp) {
            dir.y += 1.0;
        }
        if dir != Vec2::ZERO {
            dir = dir.normalize();
        }
        // Modificamos el recurso existente (insertar uno nuevo cada fotograma asignaría memoria).
        if let Some(entrada) = self.mundo.resource_mut::<Entrada>() {
            entrada.dir = dir;
        }

        // Mouse -> mover el marcador a la posición del clic, en coordenadas de mundo.
        if ctx.input.mouse_pressed(MouseButton::Left) {
            let (ancho, alto) = ctx.size();
            let destino = self.camara.screen_to_world(
                ctx.input.mouse_position(),
                Vec2::new(ancho as f32, alto as f32),
            );
            self.mundo
                .each2_mut::<Transform2D, Marcador>(|_, transform, _| {
                    transform.position = destino;
                });
        }

        self.sistemas_frame.run(&mut self.mundo, &ctx.time);

        // FPS en el título (se reasigna un String una vez por segundo, no por fotograma).
        self.fps_tiempo += ctx.time.delta_time;
        self.fps_cuadros += 1;
        if self.fps_tiempo >= 1.0 {
            ctx.window
                .set_title(&format!("H J U Engine - sprite_demo | {} FPS", self.fps_cuadros));
            self.fps_tiempo = 0.0;
            self.fps_cuadros = 0;
        }
    }

    fn render(&mut self, ctx: &mut Context) {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.submit_world(&self.mundo);
            if let Err(e) = renderer.render(&self.camara) {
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

/// Crea las texturas y las entidades de la demo.
fn crear_escena(mundo: &mut World, renderer: &mut Renderer) {
    let bola = crear_textura_bola(renderer);
    let blanco = renderer.create_texture_rgba(1, 1, &[255, 255, 255, 255], TextureFilter::Nearest);

    // Tablero de fondo: una sola textura + tinte, así que se dibuja en una sola llamada.
    for fila in -4_i32..=4 {
        for col in -6_i32..=6 {
            let gris = if (fila + col).rem_euclid(2) == 0 { 0.10 } else { 0.14 };
            let e = mundo.spawn();
            mundo.insert(e, Transform2D::from_xy(col as f32 * 100.0, fila as f32 * 100.0));
            mundo.insert(
                e,
                SpriteRenderer::new(blanco, Vec2::splat(98.0))
                    .with_color(Color::rgb(gris, gris, gris + 0.04))
                    .with_z(-10.0),
            );
        }
    }

    // Jugador (se mueve con las flechas).
    let jugador = mundo.spawn();
    mundo.insert(jugador, Transform2D::default());
    mundo.insert(jugador, SpriteRenderer::new(bola, Vec2::splat(96.0)));
    mundo.insert(jugador, Jugador);

    // Bola naranja que gira en el sistema de paso fijo.
    let giratoria = mundo.spawn();
    mundo.insert(giratoria, Transform2D::from_xy(250.0, 150.0));
    mundo.insert(
        giratoria,
        SpriteRenderer::new(bola, Vec2::splat(80.0)).with_color(Color::rgb(1.0, 0.55, 0.2)),
    );
    mundo.insert(giratoria, Giro { velocidad: 2.0 });

    // Marcador rojo para los clics del mouse.
    let marcador = mundo.spawn();
    mundo.insert(marcador, Transform2D::from_xy(-250.0, -150.0));
    mundo.insert(
        marcador,
        SpriteRenderer::new(blanco, Vec2::splat(24.0))
            .with_color(Color::rgb(1.0, 0.15, 0.15))
            .with_z(1.0),
    );
    mundo.insert(marcador, Marcador);
}

/// Genera una textura 64x64 procedural: círculo con degradado y una marca blanca arriba
/// (la marca permite ver la rotación). Así la demo no necesita archivos de imagen.
fn crear_textura_bola(renderer: &mut Renderer) -> TextureId {
    const N: u32 = 64;
    let mut pixeles = vec![0u8; (N * N * 4) as usize];
    let centro = (N as f32 - 1.0) / 2.0;

    for y in 0..N {
        for x in 0..N {
            let dx = x as f32 - centro;
            let dy = y as f32 - centro;
            let distancia = (dx * dx + dy * dy).sqrt();
            let i = ((y * N + x) * 4) as usize;

            // Borde suavizado del círculo (radio ~31 px).
            let alfa = ((31.0 - distancia).clamp(0.0, 1.0) * 255.0) as u8;
            if alfa == 0 {
                continue;
            }

            let t = y as f32 / N as f32;
            let (mut r, mut g, mut b) = (80.0 + 120.0 * t, 140.0 + 80.0 * (1.0 - t), 255.0);

            // Marca blanca cerca del borde superior.
            let mx = x as f32 - centro;
            let my = y as f32 - 12.0;
            if (mx * mx + my * my).sqrt() < 6.0 {
                r = 255.0;
                g = 255.0;
                b = 255.0;
            }

            pixeles[i] = r as u8;
            pixeles[i + 1] = g as u8;
            pixeles[i + 2] = b as u8;
            pixeles[i + 3] = alfa;
        }
    }

    renderer.create_texture_rgba(N, N, &pixeles, TextureFilter::Linear)
}

fn main() {
    let config = WindowConfig {
        title: "H J U Engine - sprite_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new()) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
