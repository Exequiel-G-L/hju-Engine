//! Demo de la Fase 3.5: escenas y prefabs en archivos JSON, con física y recarga en caliente.
//!
//! Al empezar busca dos archivos en la carpeta desde la que ejecutas el programa:
//!   - `escena_demo.json`: la escena (suelo, cajas, esfera, luces y cámara).
//!   - `prefab_caja.json`: un prefab (una caja con física y una bolita decorativa hija suya).
//! Si no existen, los crea. Después los carga: edítalos con el Bloc de notas cuando quieras.
//!
//!  - P: lanza una copia del prefab (la caja cae, choca y rueda).
//!  - R: vuelve a leer los dos archivos. Si hay un error, se muestra en la consola y se conserva
//!       la escena actual.
//!  - Esc: salir.
//!  - La cámara gira sola alrededor del centro de la escena.
//!
//! También puedes usar otra escena: cargo run -p scene_demo --release -- C:\ruta\mi_escena.json

use std::path::{Path, PathBuf};

use hju_core::prelude::*;
use hju_physics::{
    register_components as registrar_fisica, BoxCollider, Physics, Rigidbody, SphereCollider,
};
use hju_render::{Color, Renderer};
use hju_scene::{
    read_scene, register_components as registrar_escena, write_scene, AssetResolver, MaterialRef,
    MeshRef, MeshRendererAsset,
};
use hju_window::{run, App, Context, KeyCode, WindowConfig};

const RADIO_CAMARA: f32 = 11.0;
const ALTURA_CAMARA: f32 = 5.0;
const OBJETIVO: Vec3 = Vec3::new(0.0, 1.0, 0.0);
/// Para no saturar la simulación al lanzar muchos prefabs.
const MAX_CUERPOS: usize = 300;

struct Demo {
    mundo: World,
    registro: ComponentRegistry,
    resolvedor: AssetResolver,
    fisica: Physics,
    propagador: TransformPropagator,
    renderer: Option<Renderer>,
    ruta_escena: PathBuf,
    ruta_prefab: PathBuf,
    carpeta: PathBuf,
    /// Todas las entidades creadas desde archivos (escena y prefabs lanzados).
    entidades: Vec<Entity>,
    prefab: Option<SceneData>,
    camara: Option<Entity>,
    lanzados: usize,
    fps_tiempo: f32,
    fps_cuadros: u32,
}

impl Demo {
    fn new(ruta_escena: PathBuf) -> Self {
        let carpeta = ruta_escena
            .parent()
            .map(Path::to_path_buf)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from("."));
        let ruta_prefab = carpeta.join("prefab_caja.json");

        // Todo componente que se quiera guardar se registra una vez.
        let mut registro = ComponentRegistry::with_core_components();
        registrar_fisica(&mut registro);
        registrar_escena(&mut registro);

        Self {
            mundo: World::new(),
            registro,
            resolvedor: AssetResolver::new(),
            fisica: Physics::new(),
            propagador: TransformPropagator::new(),
            renderer: None,
            ruta_escena,
            ruta_prefab,
            carpeta,
            entidades: Vec::new(),
            prefab: None,
            camara: None,
            lanzados: 0,
            fps_tiempo: 0.0,
            fps_cuadros: 0,
        }
    }

    /// Resuelve los recursos de las entidades nuevas (mallas, materiales, texturas).
    fn resolver_recursos(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let informe = self
            .resolvedor
            .resolve(&mut self.mundo, renderer, &self.carpeta);
        for error in &informe.errors {
            eprintln!("Recurso no disponible: {}", error.message);
        }
    }

    /// Lee la escena y el prefab. Si algo falla, no toca la escena actual.
    fn cargar(&mut self) -> Result<(), String> {
        let escena = read_scene(&self.ruta_escena).map_err(|e| e.to_string())?;
        let prefab = read_scene(&self.ruta_prefab).map_err(|e| e.to_string())?;

        // `instantiate` es "todo o nada": si falla, no se creó nada y la escena actual sigue intacta.
        let informe = escena
            .instantiate(&mut self.mundo, &self.registro)
            .map_err(|e| e.to_string())?;
        for nombre in &informe.unknown_components {
            eprintln!("Aviso: componente desconocido '{nombre}' (se ignoró).");
        }

        // Ahora sí: remove lo anterior (y sus cuerpos de física).
        for entidad in std::mem::take(&mut self.entidades) {
            self.fisica.remove(&mut self.mundo, entidad);
            self.mundo.despawn(entidad);
        }
        self.entidades = informe.entities;
        self.prefab = Some(prefab);
        self.lanzados = 0;

        self.resolver_recursos();

        // La cámara es la entidad que se llama "Camera".
        self.camara = None;
        self.mundo.each::<Name>(|entidad, nombre| {
            if nombre.0 == "Camera" && self.camara.is_none() {
                self.camara = Some(entidad);
            }
        });
        println!("Escena cargada: {} entidades.", self.entidades.len());
        Ok(())
    }

    /// Lanza una copia del prefab sobre la escena.
    fn lanzar_prefab(&mut self) {
        let Some(prefab) = &self.prefab else {
            return;
        };
        if self.fisica.body_count() >= MAX_CUERPOS {
            return;
        }
        match prefab.instantiate(&mut self.mundo, &self.registro) {
            Ok(informe) => {
                // La primera entidad del prefab es la raíz: la colocamos en un círculo, en el aire.
                let angulo = self.lanzados as f32 * 0.9;
                if let Some(&raiz) = informe.entities.first() {
                    self.mundo.with_mut::<Transform, _>(raiz, |t| {
                        t.position = Vec3::new(angulo.cos() * 3.0, 7.0, angulo.sin() * 3.0);
                    });
                }
                self.entidades.extend(informe.entities);
                self.lanzados += 1;
                self.resolver_recursos();
            }
            Err(e) => eprintln!("No se pudo instanciar el prefab: {e}"),
        }
    }
}

impl App for Demo {
    fn init(&mut self, ctx: &mut Context) {
        let (ancho, alto) = ctx.size();
        let renderer = pollster::block_on(Renderer::new(ctx.window.clone(), ancho, alto, true))
            .expect("no se pudo iniciar el renderer");
        self.renderer = Some(renderer);

        // Si faltan los archivos, los creamos con el ejemplo para que puedas editarlos.
        if !self.ruta_escena.exists() {
            crear_archivo(&self.ruta_escena, &escena_de_ejemplo(&self.registro));
        }
        if !self.ruta_prefab.exists() {
            crear_archivo(&self.ruta_prefab, &prefab_de_ejemplo(&self.registro));
        }
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.clear_color = Color::rgb(0.08, 0.10, 0.14);
        }
        if let Err(e) = self.cargar() {
            eprintln!("Error al cargar: {e}");
            ctx.request_exit();
        }
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        self.fisica.step(&mut self.mundo, ctx.time.fixed_delta_time);
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.request_exit();
        }
        if ctx.input.key_pressed(KeyCode::KeyP) {
            self.lanzar_prefab();
        }
        if ctx.input.key_pressed(KeyCode::KeyR) {
            match self.cargar() {
                Ok(()) => println!("Recargado."),
                Err(e) => eprintln!("No se pudo recargar (se conserva la escena actual): {e}"),
            }
        }

        // La cámara da vueltas alrededor del centro.
        if let Some(camara) = self.camara {
            let angulo = ctx.time.time as f32 * 0.3;
            self.mundo.with_mut::<Transform, _>(camara, |transform| {
                transform.position = Vec3::new(
                    angulo.cos() * RADIO_CAMARA,
                    ALTURA_CAMARA,
                    angulo.sin() * RADIO_CAMARA,
                );
                transform.look_at(OBJETIVO);
            });
        }

        // Después de mover cosas y antes de dibujar: transformaciones globales (jerarquía).
        self.propagador.update(&mut self.mundo);

        // FPS en el título (se reasigna un String una vez por segundo, no por fotograma).
        self.fps_tiempo += ctx.time.delta_time;
        self.fps_cuadros += 1;
        if self.fps_tiempo >= 1.0 {
            ctx.window.set_title(&format!(
                "H J U Engine - scene_demo | {} FPS | {} cuerpos | P prefab, R recarga",
                self.fps_cuadros,
                self.fisica.body_count()
            ));
            self.fps_tiempo = 0.0;
            self.fps_cuadros = 0;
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

fn crear_archivo(ruta: &Path, datos: &SceneData) {
    match write_scene(ruta, datos) {
        Ok(()) => println!("Se creó '{}'.", ruta.display()),
        Err(e) => eprintln!("Error: {e}"),
    }
}

/// Añade una entidad con nombre, posición y malla.
fn objeto(
    mundo: &mut World,
    nombre: &str,
    posicion: Vec3,
    malla: MeshRef,
    material: MaterialRef,
) -> Entity {
    let e = mundo.spawn();
    mundo.insert(e, Name::new(nombre));
    mundo.insert(e, Transform::from_position(posicion));
    mundo.insert(e, MeshRendererAsset::new(malla, material));
    e
}

/// Construye en un mundo temporal la escena de ejemplo y la convierte a datos.
/// (Así el archivo de ejemplo se genera con el mismo sistema que luego lo lee.)
fn escena_de_ejemplo(registro: &ComponentRegistry) -> SceneData {
    let mut mundo = World::new();

    // Suelo visible y suelo físico (invisible), cuya cara superior queda en y = 0.
    objeto(
        &mut mundo,
        "Suelo",
        Vec3::ZERO,
        MeshRef::Plane {
            width: 24.0,
            depth: 24.0,
        },
        MaterialRef::color(0.45, 0.47, 0.52).with_specular(0.05, 8.0),
    );
    let suelo_fisico = mundo.spawn();
    mundo.insert(suelo_fisico, Name::new("SueloFisico"));
    mundo.insert(suelo_fisico, Transform::from_xyz(0.0, -0.5, 0.0));
    // Sin Rigidbody, un collider es un obstáculo fijo.
    mundo.insert(suelo_fisico, BoxCollider::new(Vec3::new(24.0, 1.0, 24.0)));

    // Una pared de cajas de 1 x 1 x 1 (3 x 3), con un hueco mínimo para evitar vibraciones.
    for fila in 0..3 {
        for columna in 0..3 {
            let caja = objeto(
                &mut mundo,
                "Caja",
                Vec3::new(-1.05 + columna as f32 * 1.05, 0.5 + fila as f32 * 1.02, -2.0),
                MeshRef::Cube { side: 1.0 },
                MaterialRef::color(0.9 - 0.25 * columna as f32, 0.3 + 0.2 * fila as f32, 0.25),
            );
            mundo.insert(caja, Rigidbody::default());
            mundo.insert(caja, BoxCollider::new(Vec3::ONE));
        }
    }

    // Una pelota que rebota.
    let pelota = objeto(
        &mut mundo,
        "Pelota",
        Vec3::new(3.0, 5.0, 1.0),
        MeshRef::Sphere {
            radius: 0.6,
            segments: 32,
            rings: 16,
        },
        MaterialRef::color(0.2, 0.45, 0.95).with_specular(0.9, 96.0),
    );
    mundo.insert(pelota, Rigidbody::default());
    mundo.insert(pelota, SphereCollider::new(0.6).with_bounciness(0.8));

    // Luces y cámara.
    let sol = mundo.spawn();
    mundo.insert(sol, Name::new("Sol"));
    mundo.insert(sol, Transform::default().looking_to(Vec3::new(-0.4, -1.0, -0.3)));
    mundo.insert(sol, Light::directional(Vec3::new(1.0, 0.97, 0.9), 0.7));
    let lampara = mundo.spawn();
    mundo.insert(lampara, Name::new("Lampara"));
    mundo.insert(lampara, Transform::from_xyz(0.0, 4.0, 3.0));
    mundo.insert(lampara, Light::point(Vec3::new(1.0, 0.8, 0.5), 1.6, 14.0));
    let camara = mundo.spawn();
    mundo.insert(camara, Name::new("Camera"));
    mundo.insert(camara, Transform::from_xyz(0.0, ALTURA_CAMARA, RADIO_CAMARA));
    mundo.insert(camara, Camera::default());

    SceneData::capture_world(&mundo, registro)
}

/// Prefab de ejemplo: una caja con física y una bolita decorativa que es HIJA de la caja.
fn prefab_de_ejemplo(registro: &ComponentRegistry) -> SceneData {
    let mut mundo = World::new();
    let caja = objeto(
        &mut mundo,
        "CajaPrefab",
        Vec3::new(0.0, 7.0, 0.0),
        MeshRef::Cube { side: 1.0 },
        MaterialRef::color(0.95, 0.75, 0.2).with_specular(0.4, 32.0),
    );
    mundo.insert(caja, Rigidbody::default());
    mundo.insert(caja, BoxCollider::new(Vec3::ONE));

    let adorno = objeto(
        &mut mundo,
        "Adorno",
        Vec3::new(0.0, 0.75, 0.0), // posición LOCAL: encima de la caja
        MeshRef::Sphere {
            radius: 0.25,
            segments: 16,
            rings: 8,
        },
        MaterialRef::color(0.9, 0.2, 0.3),
    );
    mundo.set_parent(adorno, caja).expect("jerarquía válida");

    SceneData::capture_tree(&mundo, registro, caja)
}

fn main() {
    let ruta = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("escena_demo.json"));

    let config = WindowConfig {
        title: "H J U Engine - scene_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new(ruta)) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
