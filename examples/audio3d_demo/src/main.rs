//! Demo de la Fase 3.5: sonido por entidad (`AudioSource`) con volumen según la distancia.
//!
//!  - La esfera amarilla emite un tono sin parar y se pasea de un lado a otro de la escena.
//!  - La cámara lleva un `AudioListener` (el "oído"): cuanto más lejos está la esfera, más bajo
//!    suena. Pasa justo por delante a mitad de camino y se aleja hacia los lados.
//!  - Espacio: parar / reanudar el sonido de la esfera (`Stop` y `Play`).
//!  - Esc: salir.
//!
//! No necesita archivos de sonido: usa un tono generado. Con un archivo real se usaría
//! `AudioSource::from_file("sonidos/motor.ogg")` en lugar de `from_tone`.

use std::path::PathBuf;

use hju_audio::{spatial_gain, AudioListener, AudioSource, AudioSystem};
use hju_core::prelude::*;
use hju_render::{Color, Material, MeshData, MeshRenderer, Renderer};
use hju_window::{run, App, Context, KeyCode, WindowConfig};

/// Distancias de la fuente: volumen completo hasta MINIMA y silencio desde MAXIMA.
const MINIMA: f32 = 3.0;
const MAXIMA: f32 = 16.0;

struct Demo {
    mundo: World,
    renderer: Option<Renderer>,
    audio: Option<AudioSystem>,
    emisor: Option<Entity>,
    camara: Option<Entity>,
    carpeta: PathBuf,
    titulo_tiempo: f32,
}

impl Demo {
    fn new() -> Self {
        Self {
            mundo: World::new(),
            renderer: None,
            audio: None,
            emisor: None,
            camara: None,
            carpeta: PathBuf::from("."),
            titulo_tiempo: 0.0,
        }
    }

    fn crear_escena(&mut self, renderer: &mut Renderer) {
        let malla_suelo = renderer.create_mesh(&MeshData::plane(30.0, 30.0));
        let malla_esfera = renderer.create_mesh(&MeshData::sphere(0.5, 32, 16));
        let mat_suelo =
            renderer.create_material(&Material::new(Color::rgb(0.30, 0.32, 0.38)).with_specular(0.05, 8.0));
        let mat_emisor =
            renderer.create_material(&Material::new(Color::rgb(1.0, 0.8, 0.2)).with_specular(0.6, 48.0));

        let mundo = &mut self.mundo;

        let suelo = mundo.create_game_object("Suelo");
        suelo.add_component(mundo, MeshRenderer::new(malla_suelo, mat_suelo));

        // El emisor: una esfera con un AudioSource posicional que se repite sin parar.
        let emisor = mundo.create_game_object("Emisor");
        emisor.add_component(mundo, Transform::from_xyz(0.0, 1.0, 0.0));
        emisor.add_component(mundo, MeshRenderer::new(malla_esfera, mat_emisor));
        emisor.add_component(
            mundo,
            AudioSource::from_tone(330.0, 0.5)
                .with_volume(0.8)
                .with_looping(true)
                .spatial(MINIMA, MAXIMA),
        );
        self.emisor = Some(emisor.entity());

        let luz = mundo.create_game_object("Sol");
        luz.add_component(mundo, Transform::default().looking_to(Vec3::new(-0.4, -1.0, -0.3)));
        luz.add_component(mundo, Light::directional(Vec3::ONE, 0.8));

        // La cámara es también el oído de la escena.
        let camara = mundo.create_game_object("Camera");
        let mut transform = Transform::from_xyz(0.0, 3.0, 7.0);
        transform.look_at(Vec3::new(0.0, 1.0, 0.0));
        camara.add_component(mundo, transform);
        camara.add_component(mundo, Camera::default());
        camara.add_component(mundo, AudioListener {});
        self.camara = Some(camara.entity());
    }
}

impl App for Demo {
    fn init(&mut self, ctx: &mut Context) {
        let (ancho, alto) = ctx.size();
        let mut renderer = pollster::block_on(Renderer::new(ctx.window.clone(), ancho, alto, true))
            .expect("no se pudo iniciar el renderer");
        renderer.clear_color = Color::rgb(0.08, 0.10, 0.14);
        self.crear_escena(&mut renderer);
        self.renderer = Some(renderer);

        // Si el equipo no tiene salida de audio, la demo sigue funcionando pero sin sonido.
        match AudioSystem::new() {
            Ok(audio) => self.audio = Some(audio),
            Err(e) => eprintln!("Sin audio: {e}"),
        }
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.request_exit();
        }

        // El emisor va y viene a lo largo del eje X, pasando por delante de la cámara.
        if let Some(emisor) = self.emisor {
            let x = 12.0 * (ctx.time.time as f32 * 0.5).sin();
            self.mundo.with_mut::<Transform, _>(emisor, |t| {
                t.position = Vec3::new(x, 1.0, 0.0);
            });
        }

        if let (Some(audio), Some(emisor)) = (self.audio.as_mut(), self.emisor) {
            // Espacio: Stop / Play, como en `AudioSource`.
            if ctx.input.key_pressed(KeyCode::Space) {
                if audio.is_source_playing(emisor) {
                    audio.stop_source(emisor);
                } else if let Err(e) = audio.play_source(&self.mundo, emisor, &self.carpeta) {
                    eprintln!("No se pudo reproducir: {e}");
                }
            }
            // Cada fotograma: arranca las fuentes nuevas y ajusta el volumen por la distancia.
            for fallo in audio.update_sources(&self.mundo, &self.carpeta) {
                eprintln!("Fuente de audio con error: {}", fallo.error);
            }
            audio.clean_up();
        }

        // Título (cuatro veces por segundo): distancia, volumen y estado.
        self.titulo_tiempo += ctx.time.delta_time;
        if self.titulo_tiempo >= 0.25 {
            self.titulo_tiempo = 0.0;
            if let (Some(emisor), Some(camara)) = (self.emisor, self.camara) {
                let posicion = |e| self.mundo.get_copy::<Transform>(e).map(|t| t.position);
                let distancia = match (posicion(emisor), posicion(camara)) {
                    (Some(a), Some(b)) => (a - b).length(),
                    _ => 0.0,
                };
                let volumen = spatial_gain(distancia, MINIMA, MAXIMA, 1.0) * 100.0;
                let estado = match &self.audio {
                    Some(audio) if audio.is_source_playing(emisor) => "sonando",
                    Some(_) => "parado",
                    None => "sin audio",
                };
                ctx.window.set_title(&format!(
                    "H J U Engine - audio3d_demo | distancia {distancia:.1} | volumen {volumen:.0}% | {estado} | Espacio: parar/seguir"
                ));
            }
        }
    }

    fn render(&mut self, ctx: &mut Context) {
        if let Some(renderer) = self.renderer.as_mut() {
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

fn main() {
    let config = WindowConfig {
        title: "H J U Engine - audio3d_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new()) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
