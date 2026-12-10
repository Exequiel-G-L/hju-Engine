//! Demo de la Fase 3.5: jerarquía y `GameObject` (padre / hijo, activar, buscar y destruir).
//!
//!  - Un "Sol" (esfera amarilla, con una luz) gira sobre sí mismo.
//!  - Un "Planeta" (cubo) es HIJO del sol: orbita con él y además gira por su cuenta.
//!  - Una "Luna" (esfera) es HIJA del planeta, y lleva una luz puntual que se mueve con ella.
//!  - Ningún objeto se mueve a mano: solo se rota al padre y los hijos lo siguen.
//!
//!  - Espacio: activa / desactiva el "Planeta". Su Luna (y la luz de la Luna) desaparecen con él.
//!  - X: destruye la "Luna" (con `Destroy`).
//!  - Esc: salir.

use hju_core::prelude::*;
use hju_render::{Color, Material, MeshData, MeshRenderer, Renderer};
use hju_window::{run, App, Context, KeyCode, WindowConfig};

/// Gira la entidad sobre su propio eje (radianes por segundo).
struct Giro {
    eje: Vec3,
    velocidad: f32,
}

struct Demo {
    mundo: World,
    propagador: TransformPropagator,
    renderer: Option<Renderer>,
    fps_tiempo: f32,
    fps_cuadros: u32,
}

impl Demo {
    fn new() -> Self {
        Self {
            mundo: World::new(),
            propagador: TransformPropagator::new(),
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
        renderer.clear_color = Color::rgb(0.04, 0.05, 0.09);
        renderer.ambient_light = Color::rgb(0.08, 0.08, 0.10);
        crear_escena(&mut self.mundo, &mut renderer);
        self.renderer = Some(renderer);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        // Solo giramos a cada objeto sobre sí mismo. Los hijos siguen a sus padres solos.
        let dt = ctx.time.fixed_delta_time;
        self.mundo
            .each2_mut::<Transform, Giro>(|_, transform, giro| {
                let paso = Quat::from_axis_angle(giro.eje, giro.velocidad * dt);
                transform.rotation = (paso * transform.rotation).normalize();
            });
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.request_exit();
        }

        // Espacio: activar / desactivar el planeta (`SetActive`).
        if ctx.input.key_pressed(KeyCode::Space) {
            if let Some(planeta) = self.mundo.find("Planeta") {
                let activo = planeta.active_self(&self.mundo);
                planeta.set_active(&mut self.mundo, !activo);
            }
        }
        // X: destruir la luna (`Destroy`).
        if ctx.input.key_pressed(KeyCode::KeyX) {
            if let Some(luna) = self.mundo.find("Luna") {
                self.mundo.destroy(luna);
            }
        }

        // Después de mover cosas y antes de dibujar: calcular las transformaciones globales.
        self.propagador.update(&mut self.mundo);

        // FPS en el título (se reasigna un String una vez por segundo, no por fotograma).
        self.fps_tiempo += ctx.time.delta_time;
        self.fps_cuadros += 1;
        if self.fps_tiempo >= 1.0 {
            ctx.window.set_title(&format!(
                "H J U Engine - hierarchy_demo | {} FPS | {} objetos | Espacio: planeta, X: destruir luna",
                self.fps_cuadros,
                self.mundo.entity_count()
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

fn crear_escena(mundo: &mut World, renderer: &mut Renderer) {
    let malla_suelo = renderer.create_mesh(&MeshData::plane(30.0, 30.0));
    let malla_cubo = renderer.create_mesh(&MeshData::cube(2.0));
    let malla_esfera = renderer.create_mesh(&MeshData::sphere(1.0, 32, 16));

    let mat_suelo =
        renderer.create_material(&Material::new(Color::rgb(0.30, 0.32, 0.38)).with_specular(0.05, 8.0));
    let mat_sol =
        renderer.create_material(&Material::new(Color::rgb(1.0, 0.8, 0.2)).with_specular(0.0, 1.0));
    let mat_planeta =
        renderer.create_material(&Material::new(Color::rgb(0.25, 0.5, 0.95)).with_specular(0.5, 48.0));
    let mat_luna =
        renderer.create_material(&Material::new(Color::rgb(0.85, 0.85, 0.9)).with_specular(0.2, 16.0));

    // Suelo.
    let suelo = mundo.create_game_object("Suelo");
    suelo.add_component(mundo, MeshRenderer::new(malla_suelo, mat_suelo));

    // Sol: gira sobre sí mismo en el centro.
    let sol = mundo.create_game_object("Sol");
    sol.add_component(mundo, Transform::from_xyz(0.0, 2.5, 0.0).with_scale(Vec3::splat(1.2)));
    sol.add_component(mundo, MeshRenderer::new(malla_esfera, mat_sol));
    sol.add_component(mundo, Giro { eje: Vec3::Y, velocidad: 0.5 });
    sol.add_component(mundo, Light::point(Vec3::new(1.0, 0.85, 0.5), 3.0, 18.0));

    // Planeta: hijo del sol, a 5 unidades de distancia (en coordenadas LOCALES del sol).
    let planeta = mundo.create_game_object("Planeta");
    planeta.add_component(mundo, Transform::from_xyz(5.0, 0.0, 0.0).with_scale(Vec3::splat(0.5)));
    planeta.add_component(mundo, MeshRenderer::new(malla_cubo, mat_planeta));
    planeta.add_component(mundo, Giro { eje: Vec3::new(0.3, 1.0, 0.2).normalize(), velocidad: 1.5 });
    planeta.set_parent(mundo, Some(sol)).expect("jerarquía válida");

    // Luna: hija del planeta. Lleva una luz que se mueve con ella.
    let luna = mundo.create_game_object("Luna");
    luna.add_component(mundo, Transform::from_xyz(2.6, 0.0, 0.0).with_scale(Vec3::splat(0.4)));
    luna.add_component(mundo, MeshRenderer::new(malla_esfera, mat_luna));
    luna.add_component(mundo, Light::point(Vec3::new(1.0, 0.75, 0.5), 2.0, 9.0));
    luna.add_component(mundo, Giro { eje: Vec3::Y, velocidad: 2.5 });
    luna.set_parent(mundo, Some(planeta)).expect("jerarquía válida");

    // Una luz direccional suave para ver el suelo.
    let luz = mundo.create_game_object("Luz");
    luz.add_component(mundo, Transform::default().looking_to(Vec3::new(-0.3, -1.0, -0.4)));
    luz.add_component(mundo, Light::directional(Vec3::ONE, 0.25));

    // Cámara fija mirando al sistema.
    let camara = mundo.create_game_object("Camera");
    let mut transform = Transform::from_xyz(0.0, 8.0, 14.0);
    transform.look_at(Vec3::new(0.0, 2.0, 0.0));
    camara.add_component(mundo, transform);
    camara.add_component(mundo, Camera::default());
}

fn main() {
    let config = WindowConfig {
        title: "H J U Engine - hierarchy_demo".to_string(),
        width: 1280,
        height: 720,
        ..Default::default()
    };

    if let Err(e) = run(config, Demo::new()) {
        eprintln!("Error fatal: {e}");
        std::process::exit(1);
    }
}
