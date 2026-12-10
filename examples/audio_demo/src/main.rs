//! Demo de la Fase 3: audio por consola (no abre ventana).
//!
//! Al empezar suenan tres notas ascendentes. Después escribe una orden y pulsa Enter:
//!   1, 2, 3     tonos grave, medio y agudo
//!   a           reproduce el archivo una vez
//!   m           reproduce el archivo en bucle (música)
//!   s           detiene todos los sonidos
//!   v 0.5       volumen general (de 0 a 1)
//!   n           cuántos sonidos están sonando
//!   q           salir
//!
//! Para usar archivos (WAV, OGG, MP3 o FLAC), pasa la ruta al ejecutar:
//!   cargo run -p audio_demo --release -- C:\ruta\sonido.ogg

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

use hju_audio::AudioSystem;

fn main() {
    let mut audio = match AudioSystem::new() {
        Ok(audio) => audio,
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    };
    let archivo: Option<PathBuf> = std::env::args().nth(1).map(PathBuf::from);

    // Tres notas (do, mi, sol) para comprobar que el audio funciona.
    println!("Deberías oír tres notas ascendentes...");
    for frecuencia in [261.63, 329.63, 392.0] {
        audio.play_tone(frecuencia, 0.25, 0.4);
        std::thread::sleep(Duration::from_millis(300));
    }

    println!("Órdenes: 1 2 3 (tonos), a (archivo), m (música en bucle), s (parar), v 0.5 (volumen), n (activos), q (salir)");
    if archivo.is_none() {
        println!("(Sin archivo: pasa una ruta al ejecutar para usar 'a' y 'm'.)");
    }

    let entrada = io::stdin();
    loop {
        print!("> ");
        let _ = io::stdout().flush();

        let mut linea = String::new();
        if entrada.lock().read_line(&mut linea).unwrap_or(0) == 0 {
            break; // fin de la entrada
        }
        let orden = linea.trim();

        match orden {
            "1" => {
                audio.play_tone(220.0, 0.4, 0.5);
            }
            "2" => {
                audio.play_tone(440.0, 0.4, 0.5);
            }
            "3" => {
                audio.play_tone(880.0, 0.4, 0.5);
            }
            "a" | "m" => match &archivo {
                Some(ruta) => {
                    if let Err(e) = audio.play_file(ruta, 0.6, orden == "m") {
                        eprintln!("Error: {e}");
                    }
                }
                None => println!("Ejecuta la demo pasando la ruta de un archivo de sonido."),
            },
            "s" => audio.stop_all(),
            "n" => println!("Sonando ahora: {}", audio.active_count()),
            "q" => break,
            "" => {}
            _ => match orden.strip_prefix("v ").and_then(|v| v.trim().parse::<f32>().ok()) {
                Some(volumen) => {
                    audio.set_master_volume(volumen);
                    println!("Volumen general: {:.2}", audio.master_volume());
                }
                None => println!("Orden no reconocida: '{orden}'"),
            },
        }

        audio.clean_up();
    }
}
