//! Componentes de física 2D, con los nombres y campos de Unity (`Rigidbody2D`, `BoxCollider2D`,
//! `CircleCollider2D`).
//!
//! Una entidad con collider pero SIN `Rigidbody2D` es un obstáculo fijo (suelo, paredes, rampas).
//! Con `is_trigger = true`, el collider no bloquea: solo avisa cuando algo entra o sale.
//! Las medidas de un collider son las de la forma SIN escalar y se multiplican por la escala del
//! `Transform2D` (como en Unity).

use hju_core::glam::Vec2;
use serde::{Deserialize, Serialize};

/// Cómo se mueve un `Rigidbody2D` (igual que `RigidbodyType2D` en Unity).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyType2D {
    /// Se mueve por la gravedad y los choques.
    Dynamic,
    /// No lo mueve la física: lo mueves tú cambiando su `Transform2D`, y empuja a los demás
    /// (plataformas móviles). Solo se sigue su posición, no su rotación.
    Kinematic,
    /// No se mueve nunca.
    Static,
}

/// Cuerpo rígido 2D: la entidad se mueve por la física.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct Rigidbody2D {
    pub body_type: BodyType2D,
    /// Masa (si es 0 o negativa, se calcula a partir del tamaño del collider).
    pub mass: f32,
    /// Cuánto le afecta la gravedad: 1 = normal, 0 = nada, negativo = hacia arriba.
    pub gravity_scale: f32,
}

impl Default for Rigidbody2D {
    fn default() -> Self {
        Self {
            body_type: BodyType2D::Dynamic,
            mass: 1.0,
            gravity_scale: 1.0,
        }
    }
}

impl Rigidbody2D {
    pub fn with_body_type(mut self, body_type: BodyType2D) -> Self {
        self.body_type = body_type;
        self
    }

    pub fn with_mass(mut self, mass: f32) -> Self {
        self.mass = mass;
        self
    }

    pub fn with_gravity_scale(mut self, gravity_scale: f32) -> Self {
        self.gravity_scale = gravity_scale;
        self
    }
}

/// Collider rectangular.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoxCollider2D {
    /// Desplazamiento del centro respecto al `Transform2D` (sin escalar).
    pub offset: Vec2,
    /// Medidas completas (ancho y alto), sin escalar.
    pub size: Vec2,
    /// Si es `true`, no bloquea: solo genera eventos de entrada y salida.
    pub is_trigger: bool,
    /// Rebote: 0 = no rebota, 1 = rebota sin perder energía.
    pub bounciness: f32,
    /// Rozamiento: 0 = resbala como hielo, 1 = agarra mucho.
    pub friction: f32,
}

impl Default for BoxCollider2D {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            size: Vec2::ONE,
            is_trigger: false,
            bounciness: 0.0,
            friction: 0.4,
        }
    }
}

impl BoxCollider2D {
    pub fn new(size: Vec2) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    pub fn with_offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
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

/// Collider circular.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CircleCollider2D {
    /// Desplazamiento del centro respecto al `Transform2D` (sin escalar).
    pub offset: Vec2,
    /// Radio sin escalar (con escala distinta en cada eje se usa la mayor, como en Unity).
    pub radius: f32,
    /// Si es `true`, no bloquea: solo genera eventos de entrada y salida.
    pub is_trigger: bool,
    /// Rebote: 0 = no rebota, 1 = rebota sin perder energía.
    pub bounciness: f32,
    /// Rozamiento: 0 = resbala como hielo, 1 = agarra mucho.
    pub friction: f32,
}

impl Default for CircleCollider2D {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            radius: 0.5,
            is_trigger: false,
            bounciness: 0.0,
            friction: 0.4,
        }
    }
}

impl CircleCollider2D {
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            ..Self::default()
        }
    }

    pub fn with_offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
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
