//! `AudioSource` y `AudioListener`: sonido por entidad, como en Unity.
//!
//! - `AudioSource`: un objeto que emite un sonido (un archivo o un tono). Puede sonar al empezar
//!   (`play_on_awake`), repetirse (`looping`) y ser posicional (`spatial_blend`): cuanto más lejos
//!   esté del oyente, más bajo suena.
//! - `AudioListener`: el "oído" de la escena. Se pone en la entidad de la cámara.
//!
//! Cada fotograma se llama a `AudioSystem::update_sources`, que arranca las fuentes nuevas,
//! ajusta el volumen según la distancia y detiene las de entidades destruidas.
//! Limitación actual: el sonido posicional baja el volumen con la distancia, pero todavía no
//! reparte el sonido entre el oído izquierdo y el derecho (panorama estéreo).

use std::path::Path;

use hju_core::components::Transform;
use hju_core::ecs::{Entity, World};
use hju_core::glam::Vec3;
use hju_core::hierarchy::GlobalTransform;
use hju_core::registry::ComponentRegistry;
use serde::{Deserialize, Serialize};

use crate::{limitar_volumen, AudioError, AudioSystem, PlaybackId};

/// Qué suena.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AudioClip {
    /// Un archivo de sonido (WAV, OGG, MP3 o FLAC). La ruta es relativa a la carpeta de la escena.
    File { path: String },
    /// Un tono puro, útil para pruebas y sonidos sencillos sin archivos.
    Tone { frequency_hz: f32, seconds: f32 },
}

impl Default for AudioClip {
    fn default() -> Self {
        AudioClip::File {
            path: String::new(),
        }
    }
}

/// Un emisor de sonido.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// Los campos que falten en un archivo toman su valor por defecto.
#[serde(default)]
pub struct AudioSource {
    pub clip: AudioClip,
    /// Volumen de 0 a 1.
    pub volume: f32,
    /// Si es `true`, el sonido se repite sin parar.
    pub looping: bool,
    /// Si es `true`, suena en cuanto aparece la entidad (la primera vez que se llama a `update_sources`).
    pub play_on_awake: bool,
    /// 0 = sonido normal (se oye igual desde cualquier lado), 1 = totalmente posicional.
    pub spatial_blend: f32,
    /// Hasta esta distancia al oyente suena a volumen completo.
    pub min_distance: f32,
    /// A esta distancia o más, ya no se oye.
    pub max_distance: f32,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            clip: AudioClip::default(),
            volume: 1.0,
            looping: false,
            play_on_awake: true,
            spatial_blend: 0.0,
            min_distance: 1.0,
            max_distance: 20.0,
        }
    }
}

impl AudioSource {
    /// Fuente que reproduce un archivo.
    pub fn from_file(ruta: &str) -> Self {
        Self {
            clip: AudioClip::File {
                path: ruta.to_string(),
            },
            ..Self::default()
        }
    }

    /// Fuente que reproduce un tono puro.
    pub fn from_tone(frecuencia_hz: f32, segundos: f32) -> Self {
        Self {
            clip: AudioClip::Tone {
                frequency_hz: frecuencia_hz,
                seconds: segundos,
            },
            ..Self::default()
        }
    }

    pub fn with_volume(mut self, volume: f32) -> Self {
        self.volume = volume;
        self
    }

    pub fn with_looping(mut self, looping: bool) -> Self {
        self.looping = looping;
        self
    }

    pub fn with_play_on_awake(mut self, play_on_awake: bool) -> Self {
        self.play_on_awake = play_on_awake;
        self
    }

    /// Hace el sonido posicional: a `min_distance` o menos suena completo y a `max_distance` o más no se oye.
    pub fn spatial(mut self, min_distance: f32, max_distance: f32) -> Self {
        self.spatial_blend = 1.0;
        self.min_distance = min_distance;
        self.max_distance = max_distance;
        self
    }
}

/// El oído de la escena: ponlo en la entidad de la cámara. Solo se usa el primero que se encuentre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioListener {}

/// Una fuente que no se pudo reproducir.
#[derive(Debug)]
pub struct SourceError {
    pub entity: Entity,
    pub error: AudioError,
}

/// Registra `AudioSource` y `AudioListener` para poder guardarlos y cargarlos en escenas.
pub fn register_components(registro: &mut ComponentRegistry) {
    registro.register::<AudioSource>("AudioSource");
    registro.register::<AudioListener>("AudioListener");
}

/// Cuánto se atenúa un sonido según la distancia: 1 = completo, 0 = silencio.
///
/// - Hasta `min` suena completo; a `max` o más, nada; entre medias baja en línea recta.
/// - `blend` (0 a 1) mezcla con el sonido normal: con 0 siempre da 1.
pub fn spatial_gain(distancia: f32, min: f32, max: f32, blend: f32) -> f32 {
    let blend = blend.clamp(0.0, 1.0);
    let ganancia_3d = if max <= min {
        if distancia <= min {
            1.0
        } else {
            0.0
        }
    } else {
        (1.0 - (distancia - min) / (max - min)).clamp(0.0, 1.0)
    };
    1.0 + (ganancia_3d - 1.0) * blend
}

/// Posición en el mundo de una entidad (usa su transformación global si está en una jerarquía).
fn posicion_global(mundo: &World, entidad: Entity) -> Option<Vec3> {
    match mundo.get_copy::<GlobalTransform>(entidad) {
        Some(global) => Some(global.position()),
        None => mundo.get_copy::<Transform>(entidad).map(|t| t.position),
    }
}

impl AudioSystem {
    /// Pone al día todas las fuentes de sonido del mundo. Llámalo una vez por fotograma.
    ///
    /// 1. Detiene el sonido de las entidades que ya fueron destruidas.
    /// 2. Arranca las fuentes nuevas que tengan `play_on_awake` (los archivos se buscan en `carpeta_base`).
    /// 3. Ajusta el volumen de cada fuente según su `volume` y su distancia al `AudioListener`.
    ///
    /// Devuelve las fuentes que no se pudieron reproducir (por ejemplo, un archivo que no existe).
    /// Cada fuente se intenta una sola vez: el error se informa una vez, no en cada fotograma.
    pub fn update_sources(&mut self, mundo: &World, carpeta_base: &Path) -> Vec<SourceError> {
        let mut errores = Vec::new();

        // 1) Entidades destruidas.
        let muertas: Vec<Entity> = self
            .iniciadas
            .iter()
            .copied()
            .filter(|&e| !mundo.is_alive(e))
            .collect();
        for entidad in muertas {
            self.iniciadas.remove(&entidad);
            self.stop_source(entidad);
        }

        // 2) Fuentes nuevas.
        let mut nuevas: Vec<(Entity, AudioSource)> = Vec::new();
        let iniciadas = &self.iniciadas;
        mundo.each::<AudioSource>(|entidad, fuente| {
            if !iniciadas.contains(&entidad) {
                nuevas.push((entidad, fuente.clone()));
            }
        });
        for (entidad, fuente) in nuevas {
            self.iniciadas.insert(entidad);
            if fuente.play_on_awake {
                match self.reproducir_fuente(&fuente, carpeta_base) {
                    Ok(id) => {
                        self.fuentes.insert(entidad, id);
                    }
                    Err(error) => errores.push(SourceError { entity: entidad, error }),
                }
            }
        }

        // 3) Volumen según la distancia al oyente.
        let mut oyente = None;
        mundo.each::<AudioListener>(|entidad, _| {
            if oyente.is_none() {
                oyente = posicion_global(mundo, entidad);
            }
        });
        let maestro = self.master_volume;
        for (&entidad, &id) in &self.fuentes {
            let Some((volumen, mezcla, minimo, maximo)) = mundo.with::<AudioSource, _>(entidad, |f| {
                (f.volume, f.spatial_blend, f.min_distance, f.max_distance)
            }) else {
                continue;
            };
            let ganancia = match (mezcla > 0.0, oyente, posicion_global(mundo, entidad)) {
                (true, Some(oyente), Some(fuente)) => {
                    spatial_gain((fuente - oyente).length(), minimo, maximo, mezcla)
                }
                _ => 1.0,
            };
            if let Some(activo) = self.activos.iter_mut().find(|a| a.id == id) {
                let nuevo = limitar_volumen(volumen * ganancia);
                activo.volumen = nuevo;
                activo.player.set_volume(nuevo * maestro);
            }
        }

        errores
    }

    /// Reproduce la fuente de una entidad (como `AudioSource.Play()`). Si ya sonaba, la reinicia.
    /// Si la entidad no tiene `AudioSource`, no hace nada.
    pub fn play_source(
        &mut self,
        mundo: &World,
        entidad: Entity,
        carpeta_base: &Path,
    ) -> Result<(), AudioError> {
        let Some(fuente) = mundo.with::<AudioSource, _>(entidad, |f| f.clone()) else {
            return Ok(());
        };
        self.stop_source(entidad);
        self.iniciadas.insert(entidad);
        let id = self.reproducir_fuente(&fuente, carpeta_base)?;
        self.fuentes.insert(entidad, id);
        Ok(())
    }

    /// Detiene la fuente de una entidad (como `AudioSource.Stop()`).
    pub fn stop_source(&mut self, entidad: Entity) {
        if let Some(id) = self.fuentes.remove(&entidad) {
            self.stop(id);
        }
    }

    /// ¿Está sonando la fuente de esta entidad? (como `AudioSource.isPlaying`)
    pub fn is_source_playing(&self, entidad: Entity) -> bool {
        self.fuentes
            .get(&entidad)
            .map_or(false, |&id| self.is_playing(id))
    }

    /// Cuántas fuentes de entidades están asociadas a un sonido ahora mismo.
    pub fn source_count(&self) -> usize {
        self.fuentes.len()
    }

    fn reproducir_fuente(
        &mut self,
        fuente: &AudioSource,
        carpeta_base: &Path,
    ) -> Result<PlaybackId, AudioError> {
        match &fuente.clip {
            AudioClip::File { path } => {
                self.play_file(carpeta_base.join(path), fuente.volume, fuente.looping)
            }
            AudioClip::Tone {
                frequency_hz,
                seconds,
            } => Ok(self.tono(*frequency_hz, *seconds, fuente.volume, fuente.looping)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hju_core::prelude::*;

    fn registro() -> ComponentRegistry {
        let mut registro = ComponentRegistry::with_core_components();
        register_components(&mut registro);
        registro
    }

    #[test]
    fn la_ganancia_baja_con_la_distancia() {
        // Hasta la distancia mínima: completo.
        assert_eq!(spatial_gain(0.5, 1.0, 11.0, 1.0), 1.0);
        assert_eq!(spatial_gain(1.0, 1.0, 11.0, 1.0), 1.0);
        // A medio camino: la mitad.
        assert!((spatial_gain(6.0, 1.0, 11.0, 1.0) - 0.5).abs() < 1e-6);
        // En la distancia máxima o más allá: silencio.
        assert_eq!(spatial_gain(11.0, 1.0, 11.0, 1.0), 0.0);
        assert_eq!(spatial_gain(100.0, 1.0, 11.0, 1.0), 0.0);
    }

    #[test]
    fn el_blend_mezcla_con_el_sonido_normal() {
        // Con blend 0 la distancia no importa.
        assert_eq!(spatial_gain(100.0, 1.0, 11.0, 0.0), 1.0);
        // Con blend 0,5 y silencio total posicional queda la mitad.
        assert!((spatial_gain(100.0, 1.0, 11.0, 0.5) - 0.5).abs() < 1e-6);
        // Un blend fuera de rango se limita.
        assert_eq!(spatial_gain(100.0, 1.0, 11.0, 7.0), 0.0);
    }

    #[test]
    fn si_el_maximo_no_supera_al_minimo_corta_en_seco() {
        assert_eq!(spatial_gain(2.0, 5.0, 5.0, 1.0), 1.0);
        assert_eq!(spatial_gain(6.0, 5.0, 5.0, 1.0), 0.0);
    }

    #[test]
    fn los_componentes_de_audio_se_guardan_y_se_cargan() {
        let registro = registro();
        let mut mundo = World::new();
        let emisor = mundo.spawn();
        let fuente = AudioSource::from_file("sonidos/motor.ogg")
            .with_volume(0.8)
            .with_looping(true)
            .spatial(2.0, 30.0);
        mundo.insert(emisor, fuente.clone());
        let camara = mundo.spawn();
        mundo.insert(camara, AudioListener {});
        let tono = mundo.spawn();
        mundo.insert(tono, AudioSource::from_tone(440.0, 0.5).with_play_on_awake(false));

        let texto = SceneData::capture_world(&mundo, &registro).to_json().unwrap();
        let mut destino = World::new();
        let informe = SceneData::from_json(&texto)
            .unwrap()
            .instantiate(&mut destino, &registro)
            .unwrap();

        assert_eq!(destino.with::<AudioSource, _>(informe.entities[0], |f| f.clone()), Some(fuente));
        assert!(destino.has::<AudioListener>(informe.entities[1]));
        assert_eq!(
            destino.with::<AudioSource, _>(informe.entities[2], |f| f.clone()),
            Some(AudioSource::from_tone(440.0, 0.5).with_play_on_awake(false))
        );
    }

    #[test]
    fn los_campos_omitidos_toman_valores_de_unity() {
        let registro = registro();
        let texto = r#"{"entities":[{"id":0,"components":{"AudioSource":{"clip":{"Tone":{"frequency_hz":440,"seconds":1}}},"AudioListener":{}}}]}"#;
        let mut mundo = World::new();
        let informe = SceneData::from_json(texto)
            .unwrap()
            .instantiate(&mut mundo, &registro)
            .unwrap();
        let fuente = mundo
            .with::<AudioSource, _>(informe.entities[0], |f| f.clone())
            .unwrap();
        assert_eq!(fuente.volume, 1.0);
        assert!(!fuente.looping);
        assert!(fuente.play_on_awake);
        assert_eq!(fuente.spatial_blend, 0.0);
        assert_eq!(fuente.min_distance, 1.0);
        assert_eq!(fuente.max_distance, 20.0);
    }

    #[test]
    fn la_posicion_global_usa_el_transform_o_la_transformacion_global() {
        let mut mundo = World::new();
        let e = mundo.spawn();
        assert_eq!(posicion_global(&mundo, e), None);
        mundo.insert(e, Transform::from_xyz(1.0, 2.0, 3.0));
        assert_eq!(posicion_global(&mundo, e), Some(Vec3::new(1.0, 2.0, 3.0)));

        // Con jerarquía, manda la transformación global.
        let padre = mundo.spawn();
        mundo.insert(padre, Transform::from_xyz(10.0, 0.0, 0.0));
        mundo.set_parent(e, padre).unwrap();
        TransformPropagator::new().update(&mut mundo);
        assert_eq!(posicion_global(&mundo, e), Some(Vec3::new(11.0, 2.0, 3.0)));
    }

    // Las pruebas siguientes necesitan una salida de sonido. Si el equipo no tiene (por ejemplo,
    // un servidor), se saltan sin fallar. Todas usan volumen 0: no se oye nada.

    #[test]
    fn una_fuente_con_play_on_awake_suena_y_se_detiene_al_destruir_la_entidad() {
        let Ok(mut audio) = AudioSystem::new() else { return };
        let mut mundo = World::new();
        let e = mundo.spawn();
        mundo.insert(e, AudioSource::from_tone(440.0, 5.0).with_volume(0.0));

        let errores = audio.update_sources(&mundo, Path::new("."));
        assert!(errores.is_empty());
        assert_eq!(audio.source_count(), 1);
        assert!(audio.is_source_playing(e));

        mundo.despawn(e);
        audio.update_sources(&mundo, Path::new("."));
        assert_eq!(audio.source_count(), 0);
    }

    #[test]
    fn una_fuente_sin_play_on_awake_no_suena_hasta_llamar_a_play_source() {
        let Ok(mut audio) = AudioSystem::new() else { return };
        let mut mundo = World::new();
        let e = mundo.spawn();
        mundo.insert(
            e,
            AudioSource::from_tone(440.0, 5.0)
                .with_volume(0.0)
                .with_play_on_awake(false),
        );
        audio.update_sources(&mundo, Path::new("."));
        assert!(!audio.is_source_playing(e));

        audio.play_source(&mundo, e, Path::new(".")).unwrap();
        assert!(audio.is_source_playing(e));
        audio.stop_source(e);
        assert!(!audio.is_source_playing(e));
    }

    #[test]
    fn un_archivo_inexistente_se_informa_una_sola_vez() {
        let Ok(mut audio) = AudioSystem::new() else { return };
        let mut mundo = World::new();
        let e = mundo.spawn();
        mundo.insert(e, AudioSource::from_file("no_existe_este_sonido.ogg").with_volume(0.0));

        let primera = audio.update_sources(&mundo, Path::new("."));
        assert_eq!(primera.len(), 1);
        assert_eq!(primera[0].entity, e);
        assert!(matches!(primera[0].error, AudioError::OpenFile { .. }));
        // En el siguiente fotograma no se vuelve a intentar ni a informar.
        assert!(audio.update_sources(&mundo, Path::new(".")).is_empty());
    }
}
