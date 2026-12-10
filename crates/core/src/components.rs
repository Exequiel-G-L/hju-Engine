//! Componentes base compartidos por varios módulos del motor.
//!
//! Fase 1: `Transform2D`.
//! Fase 2: `Transform`, `Camera` y `Light` (direccional o puntual).

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// 2D (sin cambios respecto a la Fase 1)
// ---------------------------------------------------------------------------

/// Transformación 2D: posición, rotación (radianes, antihoraria) y escala.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct Transform2D {
    pub position: Vec2,
    pub rotation: f32,
    pub scale: Vec2,
}

impl Transform2D {
    pub fn from_position(position: Vec2) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }

    pub fn from_xy(x: f32, y: f32) -> Self {
        Self::from_position(Vec2::new(x, y))
    }
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            rotation: 0.0,
            scale: Vec2::ONE,
        }
    }
}

// ---------------------------------------------------------------------------
// Identidad
// ---------------------------------------------------------------------------

/// Nombre de una entidad (como el nombre de un GameObject en Unity).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Name(pub String);

impl Name {
    pub fn new(nombre: &str) -> Self {
        Self(nombre.to_string())
    }
}

/// Etiqueta de una entidad (como el Tag de un GameObject en Unity). Sirve para buscar grupos de
/// objetos, por ejemplo todos los "Enemigo".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag(pub String);

impl Tag {
    pub fn new(etiqueta: &str) -> Self {
        Self(etiqueta.to_string())
    }
}

/// Si la entidad está activa. Sin este componente, la entidad está activa.
/// Una entidad inactiva no se dibuja, y sus hijos tampoco (como `SetActive(false)` en Unity).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Active(pub bool);

impl Default for Active {
    fn default() -> Self {
        Self(true)
    }
}

// ---------------------------------------------------------------------------
// 3D
// ---------------------------------------------------------------------------

/// Transformación 3D: posición, rotación (cuaternión) y escala.
///
/// Convención del motor (la misma que usa wgpu/glam "rh"):
/// X a la derecha, Y hacia arriba y la cámara mira hacia -Z.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Transform {
    pub fn from_position(position: Vec3) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }

    pub fn from_xyz(x: f32, y: f32, z: f32) -> Self {
        Self::from_position(Vec3::new(x, y, z))
    }

    /// Devuelve una copia con otra rotación (útil para encadenar al crear).
    pub fn with_rotation(mut self, rotation: Quat) -> Self {
        self.rotation = rotation;
        self
    }

    /// Devuelve una copia con otra escala.
    pub fn with_scale(mut self, scale: Vec3) -> Self {
        self.scale = scale;
        self
    }

    /// Matriz de modelo: escala, luego rotación, luego traslación.
    pub fn model_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }

    /// Matriz de normales (3x3) calculada sin invertir matrices:
    /// para `escala * rotación` equivale a `rotación * (1 / escala)`.
    /// Con escala no uniforme, las normales siguen apuntando bien.
    pub fn normal_matrix(&self) -> Mat3 {
        // Evitamos dividir entre cero si alguna escala es 0.
        let inversa = Vec3::new(
            1.0 / nonzero(self.scale.x),
            1.0 / nonzero(self.scale.y),
            1.0 / nonzero(self.scale.z),
        );
        Mat3::from_quat(self.rotation) * Mat3::from_diagonal(inversa)
    }

    /// Hacia dónde mira este objeto (-Z local).
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::NEG_Z
    }

    /// Hacia la derecha (+X local).
    pub fn right(&self) -> Vec3 {
        self.rotation * Vec3::X
    }

    /// Hacia arriba (+Y local).
    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }

    /// Gira el objeto para que su -Z apunte hacia `objetivo`.
    /// Si el objetivo coincide con la posición, no hace nada.
    pub fn look_at(&mut self, objetivo: Vec3) {
        let Some(adelante) = (objetivo - self.position).try_normalize() else {
            return;
        };
        // Si miramos casi recto arriba o abajo, usamos Z como "arriba" auxiliar.
        let arriba_aux = if adelante.dot(Vec3::Y).abs() > 0.999 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let derecha = adelante.cross(arriba_aux).normalize();
        let arriba = derecha.cross(adelante);
        // Las columnas son los ejes locales X, Y, Z (y Z local = -adelante).
        self.rotation = Quat::from_mat3(&Mat3::from_cols(derecha, arriba, -adelante));
    }

    /// Gira el objeto para que su -Z apunte en la dirección dada (no importa dónde esté).
    /// Una dirección cero no hace nada.
    pub fn look_to(&mut self, direccion: Vec3) {
        self.look_at(self.position + direccion);
    }

    /// Igual que `look_to`, pero devuelve una copia (útil para encadenar al crear).
    pub fn looking_to(mut self, direccion: Vec3) -> Self {
        self.look_to(direccion);
        self
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

/// Evita ceros exactos en una escala (para poder dividir).
fn nonzero(v: f32) -> f32 {
    if v.abs() < 1e-8 {
        1e-8
    } else {
        v
    }
}

/// Cámara en perspectiva. Dónde está y hacia dónde mira lo dice el `Transform`
/// de la misma entidad. La escala del transform se ignora.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct Camera {
    /// Campo de visión vertical en RADIANES.
    pub fov_y: f32,
    /// Plano cercano (> 0).
    pub near: f32,
    /// Plano lejano (> near).
    pub far: f32,
}

impl Camera {
    pub fn new(fov_y_grados: f32, near: f32, far: f32) -> Self {
        Self {
            fov_y: fov_y_grados.to_radians(),
            near,
            far,
        }
    }

    /// Matriz de proyección. `aspecto` = ancho / alto de la ventana.
    /// El rango de profundidad es [0, 1] (el que usa wgpu).
    pub fn projection(&self, aspecto: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov_y, aspecto, self.near, self.far)
    }

    /// Matriz de vista: la inversa de la posición y rotación de la cámara.
    pub fn view_matrix(transform: &Transform) -> Mat4 {
        Mat4::from_rotation_translation(transform.rotation, transform.position).inverse()
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::new(60.0, 0.1, 1000.0)
    }
}

/// Qué tipo de luz es.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    /// Como el sol: ilumina toda la escena hacia donde mira el objeto (su -Z, `transform.forward()`).
    /// Su posición no importa.
    Directional,
    /// Como una bombilla: ilumina alrededor de su posición hasta una distancia (`range`).
    Point,
}

/// Una luz (como el componente `Light` de Unity). Necesita un `Transform` en la misma entidad:
/// la luz puntual usa su posición y la direccional usa hacia dónde mira.
///
/// Para apuntar un sol hacia abajo: `Transform::default().looking_to(Vec3::new(-0.4, -1.0, -0.3))`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct Light {
    pub kind: LightKind,
    /// Color RGB lineal, cada canal entre 0 y 1.
    pub color: Vec3,
    pub intensity: f32,
    /// Distancia a la que una luz puntual se apaga por completo (en unidades de mundo).
    /// La luz direccional lo ignora.
    pub range: f32,
}

impl Light {
    /// Luz direccional (el "sol").
    pub fn directional(color: Vec3, intensity: f32) -> Self {
        Self {
            kind: LightKind::Directional,
            color,
            intensity,
            range: 10.0,
        }
    }

    /// Luz puntual (la "bombilla").
    pub fn point(color: Vec3, intensity: f32, range: f32) -> Self {
        Self {
            kind: LightKind::Point,
            color,
            intensity,
            range,
        }
    }
}

impl Default for Light {
    fn default() -> Self {
        Self::point(Vec3::ONE, 1.0, 10.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casi_igual(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn matriz_de_modelo_aplica_escala_y_traslacion() {
        let t = Transform::from_xyz(1.0, 2.0, 3.0).with_scale(Vec3::splat(2.0));
        let p = t.model_matrix().transform_point3(Vec3::ONE);
        assert!(casi_igual(p, Vec3::new(3.0, 4.0, 5.0)));
    }

    #[test]
    fn por_defecto_mira_hacia_menos_z() {
        let t = Transform::default();
        assert!(casi_igual(t.forward(), Vec3::NEG_Z));
        assert!(casi_igual(t.right(), Vec3::X));
        assert!(casi_igual(t.up(), Vec3::Y));
    }

    #[test]
    fn look_at_apunta_al_objetivo() {
        let mut t = Transform::from_xyz(0.0, 0.0, 0.0);
        t.look_at(Vec3::new(10.0, 0.0, 0.0));
        assert!(casi_igual(t.forward(), Vec3::X));

        // Caso límite: mirar recto hacia arriba no debe dar NaN.
        t.look_at(Vec3::new(0.0, 5.0, 0.0));
        assert!(casi_igual(t.forward(), Vec3::Y));
        assert!(!t.rotation.is_nan());
    }

    #[test]
    fn matriz_de_normales_con_escala_no_uniforme() {
        // Una superficie con tangente (1,1,0) y normal (1,-1,0) estirada 4 veces en Y.
        let t = Transform::default().with_scale(Vec3::new(1.0, 4.0, 1.0));
        let tangente = t.model_matrix().transform_vector3(Vec3::new(1.0, 1.0, 0.0));
        let normal = t.normal_matrix() * Vec3::new(1.0, -1.0, 0.0);
        // La normal debe seguir siendo perpendicular a la tangente.
        assert!(tangente.dot(normal).abs() < 1e-4);
    }

    #[test]
    fn proyeccion_mapea_near_a_0_y_far_a_1() {
        let c = Camera::new(60.0, 0.1, 100.0);
        let m = c.projection(16.0 / 9.0);
        let cerca = m * Vec3::new(0.0, 0.0, -0.1).extend(1.0);
        let lejos = m * Vec3::new(0.0, 0.0, -100.0).extend(1.0);
        assert!((cerca.z / cerca.w).abs() < 1e-4);
        assert!((lejos.z / lejos.w - 1.0).abs() < 1e-4);
    }

    #[test]
    fn matriz_de_vista_lleva_la_camara_al_origen() {
        let t = Transform::from_xyz(5.0, 2.0, 7.0);
        let p = Camera::view_matrix(&t).transform_point3(t.position);
        assert!(casi_igual(p, Vec3::ZERO));
    }

    #[test]
    fn las_luces_se_crean_con_su_tipo() {
        let sol = Light::directional(Vec3::ONE, 0.5);
        assert_eq!(sol.kind, LightKind::Directional);
        assert_eq!(sol.intensity, 0.5);
        let bombilla = Light::point(Vec3::new(1.0, 0.5, 0.0), 2.0, 8.0);
        assert_eq!(bombilla.kind, LightKind::Point);
        assert_eq!(bombilla.range, 8.0);
        assert_eq!(Light::default().kind, LightKind::Point);
    }

    #[test]
    fn look_to_apunta_en_una_direccion_sin_importar_la_posicion() {
        let t = Transform::from_xyz(5.0, 5.0, 5.0).looking_to(Vec3::new(0.0, -3.0, 0.0));
        assert!(casi_igual(t.forward(), Vec3::NEG_Y));
        // Una dirección cero no cambia nada ni produce NaN.
        let mut u = Transform::default();
        u.look_to(Vec3::ZERO);
        assert!(casi_igual(u.forward(), Vec3::NEG_Z));
    }
}
