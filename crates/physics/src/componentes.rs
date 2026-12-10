//! Componentes de física 3D, con los nombres y campos de Unity.
//!
//! - `Rigidbody`: hace que la entidad se mueva por la física (gravedad, choques).
//! - `BoxCollider` y `SphereCollider`: la forma con la que choca.
//!   Una entidad con collider pero SIN `Rigidbody` es un obstáculo fijo (suelo, paredes).
//!   Con `is_trigger = true`, el collider no bloquea: solo avisa cuando algo entra o sale.
//!
//! Las medidas de un collider son las de la forma SIN escalar: se multiplican por la escala
//! del `Transform` (como en Unity). Un cubo de malla de lado 1 con `BoxCollider::new(Vec3::ONE)`
//! encaja exactamente, sea cual sea su escala.

use hju_core::glam::Vec3;
use serde::{Deserialize, Serialize};

/// Cuerpo rígido: la entidad se mueve por la física.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct Rigidbody {
    /// Masa en kilogramos (si es 0 o negativa, se calcula a partir del tamaño del collider).
    pub mass: f32,
    /// ¿Le afecta la gravedad?
    pub use_gravity: bool,
    /// Un cuerpo cinemático no lo mueve la física: lo mueves tú cambiando su `Transform`, y
    /// empuja a los demás cuerpos (plataformas móviles). Solo se sigue su posición, no su rotación.
    pub is_kinematic: bool,
}

impl Default for Rigidbody {
    fn default() -> Self {
        Self {
            mass: 1.0,
            use_gravity: true,
            is_kinematic: false,
        }
    }
}

impl Rigidbody {
    pub fn with_mass(mut self, mass: f32) -> Self {
        self.mass = mass;
        self
    }

    pub fn with_use_gravity(mut self, use_gravity: bool) -> Self {
        self.use_gravity = use_gravity;
        self
    }

    pub fn with_is_kinematic(mut self, is_kinematic: bool) -> Self {
        self.is_kinematic = is_kinematic;
        self
    }
}

/// Collider en forma de caja alineada con los ejes del objeto.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoxCollider {
    /// Desplazamiento del centro respecto al `Transform` (sin escalar).
    pub center: Vec3,
    /// Medidas completas de la caja (ancho, alto, profundo), sin escalar.
    pub size: Vec3,
    /// Si es `true`, no bloquea: solo genera eventos de entrada y salida.
    pub is_trigger: bool,
    /// Rebote: 0 = no rebota, 1 = rebota sin perder energía.
    pub bounciness: f32,
    /// Rozamiento: 0 = resbala como hielo, 1 = agarra mucho.
    pub friction: f32,
}

impl Default for BoxCollider {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            size: Vec3::ONE,
            is_trigger: false,
            bounciness: 0.0,
            friction: 0.6,
        }
    }
}

impl BoxCollider {
    pub fn new(size: Vec3) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    pub fn with_center(mut self, center: Vec3) -> Self {
        self.center = center;
        self
    }

    pub fn with_is_trigger(mut self, is_trigger: bool) -> Self {
        self.is_trigger = is_trigger;
        self
    }

    pub fn with_bounciness(mut self, bounciness: f32) -> Self {
        self.bounciness = bounciness;
        self
    }

    pub fn with_friction(mut self, friction: f32) -> Self {
        self.friction = friction;
        self
    }
}

/// Collider en forma de esfera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SphereCollider {
    /// Desplazamiento del centro respecto al `Transform` (sin escalar).
    pub center: Vec3,
    /// Radio sin escalar (con escala distinta en cada eje se usa la mayor, como en Unity).
    pub radius: f32,
    /// Si es `true`, no bloquea: solo genera eventos de entrada y salida.
    pub is_trigger: bool,
    /// Rebote: 0 = no rebota, 1 = rebota sin perder energía.
    pub bounciness: f32,
    /// Rozamiento: 0 = resbala como hielo, 1 = agarra mucho.
    pub friction: f32,
}

impl Default for SphereCollider {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            radius: 0.5,
            is_trigger: false,
            bounciness: 0.0,
            friction: 0.6,
        }
    }
}

impl SphereCollider {
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            ..Self::default()
        }
    }

    pub fn with_center(mut self, center: Vec3) -> Self {
        self.center = center;
        self
    }

    pub fn with_is_trigger(mut self, is_trigger: bool) -> Self {
        self.is_trigger = is_trigger;
        self
    }

    pub fn with_bounciness(mut self, bounciness: f32) -> Self {
        self.bounciness = bounciness;
        self
    }

    pub fn with_friction(mut self, friction: f32) -> Self {
        self.friction = friction;
        self
    }
}
