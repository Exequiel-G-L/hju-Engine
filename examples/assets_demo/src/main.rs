//! Demo de la Fase 3: carga de assets.
//!  - Sin argumentos: muestra una piramide incluida en el propio programa (en formato glTF).
//!  - Con argumentos: cargas tu propio modelo y, opcionalmente, una imagen para el suelo:
//!      cargo run -p assets_demo --release -- C:\ruta\modelo.glb C:\ruta\imagen.png
//!  - La cámara gira sola alrededor del modelo. Esc: salir.

use hju_assets::{load_gltf, load_gltf_bytes, load_texture, GltfModel};
use hju_core::prelude::*;
use hju_render::{Color, Material, MeshData, MeshRenderer, Renderer, TextureFilter};
use hju_window::{run, App, Context, KeyCode, WindowConfig};

/// Pirámide en formato glTF con los datos incrustados (se carga con `load_gltf_bytes`).
const PIRAMIDE_GLTF: &str = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0,"name":"piramide"}],"meshes":[{"name":"piramide","primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},"indices":3,"material":0}]}],"materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.95,0.55,0.2,1.0]}}],"accessors":[{"bufferView":0,"componentType":5126,"count":18,"type":"VEC3","min":[-1,0,-1],"max":[1,1.6,1]},{"bufferView":1,"componentType":5126,"count":18,"type":"VEC3"},{"bufferView":2,"componentType":5126,"count":18,"type":"VEC2"},{"bufferView":3,"componentType":5123,"count":18,"type":"SCALAR"}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":216},{"buffer":0,"byteOffset":216,"byteLength":216},{"buffer":0,"byteOffset":432,"byteLength":144},{"buffer":0,"byteOffset":576,"byteLength":36}],"buffers":[{"byteLength":612,"uri":"data:application/octet-stream;base64,AACAvwAAAAAAAIA/AACAPwAAAAAAAIA/AAAAAM3MzD8AAAAAAACAPwAAAAAAAIA/AACAPwAAAAAAAIC/AAAAAM3MzD8AAAAAAACAPwAAAAAAAIC/AACAvwAAAAAAAIC/AAAAAM3MzD8AAAAAAACAvwAAAAAAAIC/AACAvwAAAAAAAIA/AAAAAM3MzD8AAAAAAACAvwAAAAAAAIC/AACAPwAAAAAAAIC/AACAPwAAAAAAAIA/AACAvwAAAAAAAIC/AACAPwAAAAAAAIA/AACAvwAAAAAAAIA/AAAAAAOuBz9rFlk/AAAAAAOuBz9rFlk/AAAAAAOuBz9rFlk/axZZPwOuBz8AAAAAaxZZPwOuBz8AAAAAaxZZPwOuBz8AAAAAAAAAAAOuBz9rFlm/AAAAAAOuBz9rFlm/AAAAAAOuBz9rFlm/axZZvwOuBz8AAAAAaxZZvwOuBz8AAAAAaxZZvwOuBz8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgD8AAIA/AACAPwAAAD8AAAAAAAAAAAAAgD8AAIA/AACAPwAAAD8AAAAAAAAAAAAAgD8AAIA/AACAPwAAAD8AAAAAAAAAAAAAgD8AAIA/AACAPwAAAD8AAAAAAAAAAAAAgD8AAIA/AACAPwAAAD8AAAAAAAAAAAAAgD8AAIA/AACAPwAAAD8AAAAAAAABAAIAAwAEAAUABgAHAAgACQAKAAsADAANAA4ADwAQABEA"}]}"#;

/// Tamaño al que se ajusta el modelo cargado (la dimensión más grande mide esto, en unidades).
const TAMANO_MODELO: f32 = 3.0;

struct Demo {
    mundo: World,
    camara: Option<Entity>,
    renderer: Option<Renderer>,
    ruta_modelo: Option<String>,
    ruta_imagen: Option<String>,
    fps_tiempo: f32,
    fps_cuadros: u32,
    descripcion: String,
}

impl Demo {
    fn new(ruta_modelo: Option<String>, ruta_imagen: Option<String>) -> Self {
        Self {
            mundo: World::new(),
            camara: None,
            renderer: None,
            ruta_modelo,
            ruta_imagen,
            fps_tiempo: 0.0,
            fps_cuadros: 0,
            descripcion: String::new(),
        }
    }
}

impl App for Demo {
    fn init(&mut self, ctx: &mut Context) {
        let (ancho, alto) = ctx.size();
        let mut renderer = pollster::block_on(Renderer::new(ctx.window.clone(), ancho, alto, true))
            .expect("no se pudo iniciar el renderer");
        renderer.clear_color = Color::rgb(0.08, 0.10, 0.14);

        // --- Modelo: el del archivo si se pudo cargar; si no, la piramide incluida ---
        let (modelo, origen) = match &self.ruta_modelo {
            Some(ruta) => match load_gltf(ruta) {
                Ok(modelo) => (modelo, ruta.clone()),
                Err(e) => {
                    eprintln!("Error: {e}\nSe usa la piramide incluida.");
                    (piramide(), "piramide incluida".to_string())
                }
            },
            None => (piramide(), "piramide incluida".to_string()),
        };
        self.descripcion = format!("{origen} ({} mallas)", modelo.meshes.len());

        // --- Suelo: con la imagen indicada si se pudo cargar; si no, un color liso ---
        let mut material_suelo = Material::new(Color::rgb(0.45, 0.47, 0.52)).with_specular(0.05, 8.0);
        if let Some(ruta) = &self.ruta_imagen {
            match load_texture(&mut renderer, ruta, TextureFilter::Linear) {
                Ok(textura) => material_suelo = Material::new(Color::WHITE).with_texture(textura),
                Err(e) => eprintln!("Error: {e}\nEl suelo queda sin textura."),
            }
        }
        let malla_suelo = renderer.create_mesh(&MeshData::plane(14.0, 14.0));
        let material_suelo = renderer.create_material(&material_suelo);
        let suelo = self.mundo.spawn();
        self.mundo.insert(suelo, Transform::default());
        self.mundo.insert(suelo, MeshRenderer::new(malla_suelo, material_suelo));

        // --- Modelo ajustado: centrado en el origen, apoyado en el suelo y con un tamaño razonable ---
        let (minimo, maximo) = modelo.bounds().unwrap_or((Vec3::ZERO, Vec3::ONE));
        let mayor_dimension = (maximo - minimo).max_element().max(1e-6);
        let escala = TAMANO_MODELO / mayor_dimension;
        let centro = (minimo + maximo) * 0.5;
        let posicion = Vec3::new(-centro.x * escala, -minimo.y * escala, -centro.z * escala);
        for (malla, material) in modelo.upload(&mut renderer) {
            let e = self.mundo.spawn();
            self.mundo.insert(
                e,
                Transform::from_position(posicion).with_scale(Vec3::splat(escala)),
            );
            self.mundo.insert(e, MeshRenderer::new(malla, material));
        }

        // --- Luces y cámara ---
        let sol = self.mundo.spawn();
        self.mundo
            .insert(sol, Transform::default().looking_to(Vec3::new(-0.5, -1.0, -0.4)));
        self.mundo
            .insert(sol, Light::directional(Vec3::new(1.0, 0.97, 0.9), 0.9));
        let camara = self.mundo.spawn();
        self.mundo.insert(camara, Transform::from_xyz(0.0, 3.5, 7.0));
        self.mundo.insert(camara, Camera::default());
        self.camara = Some(camara);

        self.renderer = Some(renderer);
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.request_exit();
        }

        // La cámara da vueltas alrededor del modelo.
        if let Some(camara) = self.camara {
            let angulo = ctx.time.time as f32 * 0.4;
            self.mundo.with_mut::<Transform, _>(camara, |transform| {
                transform.position = Vec3::new(angulo.cos() * 7.0, 3.5, angulo.sin() * 7.0);
                transform.look_at(Vec3::new(0.0, 1.2, 0.0));
            });
        }

        // FPS en el título (se reasigna un String una vez por segundo, no por fotograma).
        self.fps_tiempo += ctx.time.delta_time;
        self.fps_cuadros += 1;
        if self.fps_tiempo >= 1.0 {
            ctx.window.set_title(&format!(
                "H J U Engine - assets_demo | {} FPS | {}",
                self.fps_cuadros, self.descripcion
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

/// Carga la piramide incluida en el programa.
fn piramide() -> GltfModel {
    load_gltf_bytes(PIRAMIDE_GLTF.as_bytes()).expect("la piramide incluida debe ser válida")
}

fn main() {
    let mut argumentos = std::env::args().skip(1);
    let ruta_modelo = argumentos.next();
    let ruta_imagen = argumentos.next();

    let config = WindowConfig {
        title: "H J U Engine - assets_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new(ruta_modelo, ruta_imagen)) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
