//! Reloj del motor: delta time variable + paso de tiempo fijo con acumulador.

use std::time::Instant;

/// Instantánea del tiempo de un fotograma. Es `Copy`, así que se pasa barata a los sistemas.
#[derive(Clone, Copy, Debug, Default)]
pub struct Time {
    /// Segundos transcurridos desde el fotograma anterior (variable).
    pub delta_time: f32,
    /// Duración del paso fijo en segundos (constante, p. ej. 1/60).
    pub fixed_delta_time: f32,
    /// Segundos totales desde que arrancó el reloj.
    pub time: f64,
    /// Número de fotogramas procesados.
    pub frame: u64,
    /// Fracción [0, 1) del siguiente paso fijo ya acumulada (útil para interpolar).
    pub alpha: f32,
}

/// Reloj con acumulador: cada fotograma llamas a `tick()` y luego repites
/// `consume_fixed_step()` mientras devuelva `true` para ejecutar la lógica fija.
pub struct Clock {
    ultimo: Instant,
    tiempo: Time,
    acumulador: f32,
    /// Tope del delta para evitar la "espiral de la muerte" tras una pausa larga.
    delta_maximo: f32,
}

impl Clock {
    /// Crea un reloj con `fixed_hz` pasos fijos por segundo (por ejemplo 60).
    pub fn new(fixed_hz: u32) -> Self {
        let fijo = 1.0 / (fixed_hz.max(1) as f32);
        Self {
            ultimo: Instant::now(),
            tiempo: Time {
                fixed_delta_time: fijo,
                ..Time::default()
            },
            acumulador: 0.0,
            delta_maximo: 0.25,
        }
    }

    /// Avanza el reloj. Llamar una vez al inicio de cada fotograma.
    pub fn tick(&mut self) {
        let ahora = Instant::now();
        let dt = (ahora - self.ultimo).as_secs_f32().min(self.delta_maximo);
        self.ultimo = ahora;

        self.tiempo.delta_time = dt;
        self.tiempo.time += dt as f64;
        self.tiempo.frame += 1;
        self.acumulador += dt;
    }

    /// Devuelve `true` si queda un paso fijo por ejecutar (y lo consume).
    pub fn consume_fixed_step(&mut self) -> bool {
        if self.acumulador >= self.tiempo.fixed_delta_time {
            self.acumulador -= self.tiempo.fixed_delta_time;
            true
        } else {
            self.tiempo.alpha = self.acumulador / self.tiempo.fixed_delta_time;
            false
        }
    }

    /// Instantánea actual del tiempo.
    pub fn time(&self) -> Time {
        self.tiempo
    }
}
