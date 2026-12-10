//! Demo de la Fase 3: física 2D con sprites.
//!  - Clic izquierdo: crea una caja en la posición del mouse.
//!  - Clic derecho: crea una pelota en la posición del mouse.
//!  - Esc: salir.
//! La escena tiene suelo, paredes y rampas fijos, y varias cajas y pelotas que caen.
//! La zona verde de la izquierda es un TRIGGER: no bloquea, pero cuenta lo que hay dentro
//! (mira el título de la ventana).
//! Escala: 1 unidad de mundo = 1 metro = 40 píxeles (zoom de la cámara).

use hju_core::prelude::*;
use hju_physics2d::{BoxCollider2D, CircleCollider2D, Physics2D, Rigidbody2D};
use hju_render::{Camera2D, Color, Renderer, SpriteRenderer, TextureFilter, TextureId};
use hju_window::{run, App, Context, KeyCode, MouseButton, WindowConfig};

/// Píxeles por unidad de mundo.
const ZOOM: f32 = 40.0;
/// Para no saturar la simulación.
const MAX_CUERPOS: usize = 600;
const PALETA: [Color; 5] = [
    Color::rgb(0.95, 0.35, 0.30),
    Color::rgb(0.95, 0.75, 0.25),
    Color::rgb(0.35, 0.80, 0.45),
    Color::rgb(0.30, 0.60, 0.95),
    Color::rgb(0.75, 0.40, 0.90),
];

/// Texturas que usan los cuerpos (se crean una vez).
#[derive(Clone, Copy)]
struct Texturas {
    blanco: TextureId,
    circulo: TextureId,
}

struct Demo {
    mundo: World,
    fisica: Physics2D,
    camara: Camera2D,
    texturas: Option<Texturas>,
    creados: usize,
    zona: Option<Entity>,
    en_zona: i32,
    renderer: Option<Renderer>,
    fps_tiempo: f32,
    fps_cuadros: u32,
}

impl Demo {
    fn new() -> Self {
        let mut camara = Camera2D::new();
        camara.zoom = ZOOM;
        Self {
            mundo: World::new(),
            fisica: Physics2D::new(),
            camara,
            texturas: None,
            creados: 0,
            zona: None,
            en_zona: 0,
            renderer: None,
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
        self.texturas = Some(crear_escena(&mut self.mundo, &mut renderer));
        self.zona = self.mundo.find("Zona").map(|go| go.entity());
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
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.request_exit();
        }

        // Clic -> crear un cuerpo en la posición del mouse (en coordenadas de mundo).
        let caja = ctx.input.mouse_pressed(MouseButton::Left);
        let pelota = ctx.input.mouse_pressed(MouseButton::Right);
        if (caja || pelota) && self.fisica.body_count() < MAX_CUERPOS {
            if let Some(texturas) = self.texturas {
                let (ancho, alto) = ctx.size();
                let posicion = self.camara.screen_to_world(
                    ctx.input.mouse_position(),
                    Vec2::new(ancho as f32, alto as f32),
                );
                let color = PALETA[self.creados % PALETA.len()];
                let tamano = 0.4 + 0.15 * (self.creados % 3) as f32;
                self.creados += 1;
                if caja {
                    anadir_caja(&mut self.mundo, &texturas, color, posicion, Vec2::splat(tamano), 0.0);
                } else {
                    anadir_pelota(&mut self.mundo, &texturas, color, posicion, tamano);
                }
            }
        }

        // FPS en el título (se reasigna un String una vez por segundo, no por fotograma).
        self.fps_tiempo += ctx.time.delta_time;
        self.fps_cuadros += 1;
        if self.fps_tiempo >= 1.0 {
            ctx.window.set_title(&format!(
                "H J U Engine - physics2d_demo | {} FPS | {} cuerpos | {} en la zona verde",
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

/// Añade una caja dinámica. `mitad` son las medias longitudes; el sprite mide el doble.
fn anadir_caja(
    mundo: &mut World,
    texturas: &Texturas,
    color: Color,
    posicion: Vec2,
    mitad: Vec2,
    angulo: f32,
) {
    let e = mundo.spawn();
    let mut transform = Transform2D::from_position(posicion);
    transform.rotation = angulo;
    mundo.insert(e, transform);
    mundo.insert(e, SpriteRenderer::new(texturas.blanco, mitad * 2.0).with_color(color));
    // El sprite mide `mitad * 2` y la escala es 1: el collider mide lo mismo.
    mundo.insert(e, Rigidbody2D::default());
    mundo.insert(e, BoxCollider2D::new(mitad * 2.0));
}

/// Añade una pelota dinámica que rebota. El sprite mide el doble del radio.
fn anadir_pelota(mundo: &mut World, texturas: &Texturas, color: Color, posicion: Vec2, radio: f32) {
    let e = mundo.spawn();
    mundo.insert(e, Transform2D::from_position(posicion));
    mundo.insert(
        e,
        SpriteRenderer::new(texturas.circulo, Vec2::splat(radio * 2.0)).with_color(color),
    );
    mundo.insert(e, Rigidbody2D::default());
    mundo.insert(e, CircleCollider2D::new(radio).with_bounciness(0.7));
}

/// Añade un obstáculo fijo (suelo, pared, rampa) con su sprite.
fn anadir_obstaculo(
    mundo: &mut World,
    texturas: &Texturas,
    color: Color,
    posicion: Vec2,
    mitad: Vec2,
    angulo: f32,
) {
    let e = mundo.spawn();
    let mut transform = Transform2D::from_position(posicion);
    transform.rotation = angulo;
    mundo.insert(e, transform);
    mundo.insert(e, SpriteRenderer::new(texturas.blanco, mitad * 2.0).with_color(color));
    // Sin Rigidbody2D, un collider es un obstáculo fijo.
    mundo.insert(e, BoxCollider2D::new(mitad * 2.0).with_friction(0.6));
}

/// Crea las texturas y las entidades de la demo.
fn crear_escena(mundo: &mut World, renderer: &mut Renderer) -> Texturas {
    let blanco = renderer.create_texture_rgba(1, 1, &[255, 255, 255, 255], TextureFilter::Nearest);
    let circulo = crear_textura_circulo(renderer);
    let texturas = Texturas { blanco, circulo };

    // La pantalla de 1280 x 720 con zoom 40 muestra 32 x 18 unidades: x en [-16, 16], y en [-9, 9].
    let gris = Color::rgb(0.30, 0.32, 0.38);
    // Suelo (su cara superior queda en y = -7).
    anadir_obstaculo(mundo, &texturas, gris, Vec2::new(0.0, -8.0), Vec2::new(16.0, 1.0), 0.0);
    // Paredes (su cara interior queda en x = -15 y x = 15).
    anadir_obstaculo(mundo, &texturas, gris, Vec2::new(-16.0, 0.0), Vec2::new(1.0, 10.0), 0.0);
    anadir_obstaculo(mundo, &texturas, gris, Vec2::new(16.0, 0.0), Vec2::new(1.0, 10.0), 0.0);
    // Rampas inclinadas.
    anadir_obstaculo(mundo, &texturas, gris, Vec2::new(-7.0, -2.0), Vec2::new(5.0, 0.25), -0.35);
    anadir_obstaculo(mundo, &texturas, gris, Vec2::new(7.0, -4.0), Vec2::new(5.0, 0.25), 0.35);

    // Zona trigger (no bloquea, solo avisa): un rectángulo verde translúcido junto a la pared izquierda.
    let zona = mundo.create_game_object("Zona");
    let mut transform_zona = Transform2D::from_position(Vec2::new(-12.0, -5.5));
    transform_zona.rotation = 0.0;
    zona.add_component(mundo, transform_zona);
    zona.add_component(
        mundo,
        SpriteRenderer::new(texturas.blanco, Vec2::new(5.0, 3.0))
            .with_color(Color::rgba(0.2, 0.9, 0.3, 0.35))
            .with_z(-0.5),
    );
    zona.add_component(
        mundo,
        BoxCollider2D::new(Vec2::new(5.0, 3.0)).with_is_trigger(true),
    );

    // Una pila de cajas y varias pelotas que caen sobre las rampas.
    for i in 0..5 {
        let color = PALETA[i % PALETA.len()];
        anadir_caja(
            mundo,
            &texturas,
            color,
            Vec2::new(0.5 * (i % 2) as f32, 3.0 + i as f32 * 1.1),
            Vec2::splat(0.5),
            0.0,
        );
    }
    for i in 0..6 {
        let color = PALETA[(i + 2) % PALETA.len()];
        anadir_pelota(
            mundo,
            &texturas,
            color,
            Vec2::new(-10.0 + i as f32 * 0.9, 4.0 + i as f32 * 0.7),
            0.4,
        );
    }

    texturas
}

/// Textura procedural de un círculo con borde suave (64 x 64). Así la demo no necesita archivos.
fn crear_textura_circulo(renderer: &mut Renderer) -> TextureId {
    const N: u32 = 64;
    let centro = N as f32 * 0.5;
    let mut pixeles = vec![255u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let dx = x as f32 + 0.5 - centro;
            let dy = y as f32 + 0.5 - centro;
            let distancia = (dx * dx + dy * dy).sqrt();
            // 1 dentro del círculo, 0 fuera, con 1,5 píxeles de transición.
            let alfa = ((centro - distancia) / 1.5).clamp(0.0, 1.0);
            let i = ((y * N + x) * 4) as usize;
            pixeles[i + 3] = (alfa * 255.0) as u8;
        }
    }
    renderer.create_texture_rgba(N, N, &pixeles, TextureFilter::Linear)
}

fn main() {
    let config = WindowConfig {
        title: "H J U Engine - physics2d_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new()) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
