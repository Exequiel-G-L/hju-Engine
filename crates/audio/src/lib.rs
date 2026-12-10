//! Audio de H J U Engine: efectos de sonido, música en bucle y tonos generados (envoltorio sobre rodio).
//!
//! Uso básico:
//! ```no_run
//! use hju_audio::AudioSystem;
//! let mut audio = AudioSystem::new().expect("sin dispositivo de audio");
//! audio.play_tone(440.0, 0.3, 0.5);                       // un "bip"
//! let musica = audio.play_file("musica.ogg", 0.4, true); // música en bucle
//! ```
//!
//! Sonido por entidad (como en Unity): un `AudioSource` en una entidad emite un sonido y un
//! `AudioListener` (normalmente en la cámara) es el oído. Con `AudioSystem::update_sources`
//! cada fotograma, las fuentes arrancan solas y el volumen baja con la distancia.
//!
//! Formatos de archivo: WAV, OGG (Vorbis), MP3 y FLAC.
//! Mantén el `AudioSystem` vivo mientras quieras oír sonido: al soltarlo, todo se detiene.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::path::Path;
use std::time::Duration;

use hju_core::ecs::Entity;
use rodio::source::SineWave;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

mod sources;

pub use sources::{
    register_components, spatial_gain, AudioClip, AudioListener, AudioSource, SourceError,
};

/// Errores del sistema de audio.
#[derive(Debug)]
pub enum AudioError {
    /// No hay dispositivo de salida de audio (o no se pudo abrir).
    NoDevice(String),
    /// No se pudo abrir el archivo de sonido.
    OpenFile { path: String, reason: String },
    /// El archivo existe pero su formato no se pudo leer.
    InvalidFormat { path: String, reason: String },
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::NoDevice(reason) => {
                write!(f, "no se pudo abrir el dispositivo de audio: {reason}")
            }
            AudioError::OpenFile { path, reason } => {
                write!(f, "no se pudo abrir '{path}': {reason}")
            }
            AudioError::InvalidFormat { path, reason } => {
                write!(f, "formato de audio no válido en '{path}': {reason}")
            }
        }
    }
}

impl std::error::Error for AudioError {}

/// Identifica un sonido que está sonando (para poder detenerlo después).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlaybackId(u64);

/// Un sonido en reproducción.
struct Activo {
    id: PlaybackId,
    /// Volumen propio del sonido (sin contar el volumen maestro).
    volumen: f32,
    player: Player,
}

/// Motor de audio: abre el dispositivo de salida y gestiona los sonidos que suenan.
pub struct AudioSystem {
    // OJO: el orden de los campos importa. Los sonidos se sueltan antes que el dispositivo.
    activos: Vec<Activo>,
    /// Qué sonido está reproduciendo cada entidad con `AudioSource`.
    fuentes: HashMap<Entity, PlaybackId>,
    /// Entidades cuyo `AudioSource` ya se procesó (para no reproducirlo otra vez cada fotograma).
    iniciadas: HashSet<Entity>,
    dispositivo: MixerDeviceSink,
    siguiente_id: u64,
    master_volume: f32,
}

impl AudioSystem {
    /// Abre el dispositivo de audio por defecto del sistema.
    pub fn new() -> Result<Self, AudioError> {
        let dispositivo = DeviceSinkBuilder::open_default_sink()
            .map_err(|e| AudioError::NoDevice(e.to_string()))?;
        Ok(Self {
            activos: Vec::with_capacity(32),
            fuentes: HashMap::new(),
            iniciadas: HashSet::new(),
            dispositivo,
            siguiente_id: 0,
            master_volume: 1.0,
        })
    }

    /// Reproduce un archivo de sonido. `volumen` va de 0.0 a 1.0 (valores mayores se recortan).
    /// Con `bucle = true` se repite sin parar (música): se decodifica a memoria una vez y se reutiliza.
    pub fn play_file(
        &mut self,
        ruta: impl AsRef<Path>,
        volumen: f32,
        bucle: bool,
    ) -> Result<PlaybackId, AudioError> {
        let ruta = ruta.as_ref();
        let nombre = ruta.display().to_string();

        let archivo = File::open(ruta).map_err(|e| AudioError::OpenFile {
            path: nombre.clone(),
            reason: e.to_string(),
        })?;
        let fuente = Decoder::try_from(archivo).map_err(|e| AudioError::InvalidFormat {
            path: nombre,
            reason: e.to_string(),
        })?;

        let volumen = limitar_volumen(volumen);
        let player = self.nuevo_player(volumen);
        if bucle {
            // `buffered` permite clonar la fuente, que es lo que necesita `repeat_infinite`.
            player.append(fuente.buffered().repeat_infinite());
        } else {
            player.append(fuente);
        }
        Ok(self.registrar(player, volumen))
    }

    /// Reproduce un tono puro (onda senoidal). Útil para pruebas y sonidos sencillos, sin archivos.
    /// `frecuencia_hz` se limita a 20..20000 y `duracion_s` a 0,01..30 segundos.
    pub fn play_tone(
        &mut self,
        frecuencia_hz: f32,
        duracion_s: f32,
        volumen: f32,
    ) -> PlaybackId {
        self.tono(frecuencia_hz, duracion_s, volumen, false)
    }

    /// Tono con opción de repetirse sin parar (lo usa `AudioSource`).
    fn tono(&mut self, frecuencia_hz: f32, duracion_s: f32, volumen: f32, bucle: bool) -> PlaybackId {
        let duracion = Duration::from_secs_f32(duracion_s.clamp(0.01, 30.0));
        let fuente = SineWave::new(frecuencia_hz.clamp(20.0, 20_000.0))
            .take_duration(duracion)
            .amplify(0.5);

        let volumen = limitar_volumen(volumen);
        let player = self.nuevo_player(volumen);
        if bucle {
            // `buffered` permite clonar la fuente, que es lo que necesita `repeat_infinite`.
            player.append(fuente.buffered().repeat_infinite());
        } else {
            player.append(fuente);
        }
        self.registrar(player, volumen)
    }

    /// Cambia el volumen propio de un sonido que está sonando (0.0 a 1.0).
    pub fn set_volume(&mut self, id: PlaybackId, volumen: f32) {
        let volumen = limitar_volumen(volumen);
        let maestro = self.master_volume;
        if let Some(activo) = self.activos.iter_mut().find(|a| a.id == id) {
            activo.volumen = volumen;
            activo.player.set_volume(volumen * maestro);
        }
    }

    /// ¿Sigue sonando este sonido?
    pub fn is_playing(&self, id: PlaybackId) -> bool {
        self.activos.iter().any(|a| a.id == id && !a.player.empty())
    }

    /// Detiene un sonido concreto. Si ya había terminado, no hace nada.
    pub fn stop(&mut self, id: PlaybackId) {
        if let Some(posicion) = self.activos.iter().position(|a| a.id == id) {
            let activo = self.activos.swap_remove(posicion);
            activo.player.stop();
        }
    }

    /// Detiene todos los sonidos.
    pub fn stop_all(&mut self) {
        for activo in self.activos.drain(..) {
            activo.player.stop();
        }
    }

    /// Cambia el volumen general (0.0 a 1.0). Afecta también a los sonidos que ya suenan.
    pub fn set_master_volume(&mut self, volumen: f32) {
        self.master_volume = limitar_volumen(volumen);
        for activo in &self.activos {
            activo.player.set_volume(activo.volumen * self.master_volume);
        }
    }

    /// Volumen general actual.
    pub fn master_volume(&self) -> f32 {
        self.master_volume
    }

    /// Libera los sonidos que ya terminaron. Llámalo de vez en cuando (por ejemplo, una vez por fotograma).
    pub fn clean_up(&mut self) {
        self.activos.retain(|a| !a.player.empty());
    }

    /// Cuántos sonidos están sonando ahora mismo.
    pub fn active_count(&self) -> usize {
        self.activos.iter().filter(|a| !a.player.empty()).count()
    }

    fn nuevo_player(&self, volumen: f32) -> Player {
        let player = Player::connect_new(&self.dispositivo.mixer());
        player.set_volume(volumen * self.master_volume);
        player
    }

    fn registrar(&mut self, player: Player, volumen: f32) -> PlaybackId {
        let id = PlaybackId(self.siguiente_id);
        self.siguiente_id += 1;
        self.activos.push(Activo {
            id,
            volumen,
            player,
        });
        id
    }
}

/// Limita un volumen al rango 0..1 (y trata NaN como silencio).
fn limitar_volumen(volumen: f32) -> f32 {
    if volumen.is_nan() {
        0.0
    } else {
        volumen.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_volumen_se_limita_entre_0_y_1() {
        assert_eq!(limitar_volumen(-3.0), 0.0);
        assert_eq!(limitar_volumen(0.4), 0.4);
        assert_eq!(limitar_volumen(7.0), 1.0);
        assert_eq!(limitar_volumen(f32::NAN), 0.0);
    }

    #[test]
    fn los_errores_se_explican_en_espanol() {
        let e = AudioError::OpenFile {
            path: "a.ogg".to_string(),
            reason: "no existe".to_string(),
        };
        let texto = e.to_string();
        assert!(texto.contains("a.ogg") && texto.contains("no existe"));
    }

    /// Abrir el audio puede fallar si el equipo no tiene salida de sonido (p. ej. un servidor),
    /// y eso es válido. Lo que no debe pasar es un pánico.
    #[test]
    fn abrir_el_audio_no_provoca_panico() {
        if let Ok(mut audio) = AudioSystem::new() {
            let id = audio.play_tone(440.0, 0.05, 0.0); // volumen 0: no se oye nada
            audio.stop(id);
            assert_eq!(audio.active_count(), 0);
        }
    }

    #[test]
    fn un_archivo_inexistente_da_error_de_archivo() {
        if let Ok(mut audio) = AudioSystem::new() {
            let resultado = audio.play_file("no_existe_este_archivo.ogg", 1.0, false);
            assert!(matches!(resultado, Err(AudioError::OpenFile { .. })));
        }
    }
}
