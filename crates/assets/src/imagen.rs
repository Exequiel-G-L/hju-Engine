//! Carga de imágenes (PNG y JPEG) como datos RGBA de 8 bits.

use std::path::Path;

use hju_render::{Renderer, TextureFilter, TextureId};

use crate::error::AssetError;

/// Una imagen en memoria: 4 bytes por píxel (RGBA), filas de arriba a abajo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRgba {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Lee una imagen PNG o JPEG desde un archivo.
pub fn load_image(ruta: impl AsRef<Path>) -> Result<ImageRgba, AssetError> {
    let ruta = ruta.as_ref();
    let nombre = ruta.display().to_string();
    let imagen = image::open(ruta).map_err(|e| match e {
        image::ImageError::IoError(io) => AssetError::File {
            path: nombre.clone(),
            reason: io.to_string(),
        },
        otro => AssetError::Image {
            path: nombre.clone(),
            reason: otro.to_string(),
        },
    })?;
    Ok(convertir(imagen))
}

/// Lee una imagen PNG o JPEG que ya está en memoria (por ejemplo, incluida con `include_bytes!`).
pub fn load_image_bytes(bytes: &[u8]) -> Result<ImageRgba, AssetError> {
    let imagen = image::load_from_memory(bytes).map_err(|e| AssetError::Image {
        path: "<memoria>".to_string(),
        reason: e.to_string(),
    })?;
    Ok(convertir(imagen))
}

/// Lee una imagen y la sube a la GPU como textura. Atajo de `load_image` + `create_texture_rgba`.
pub fn load_texture(
    renderer: &mut Renderer,
    ruta: impl AsRef<Path>,
    filtro: TextureFilter,
) -> Result<TextureId, AssetError> {
    let imagen = load_image(ruta)?;
    Ok(renderer.create_texture_rgba(imagen.width, imagen.height, &imagen.data, filtro))
}

fn convertir(imagen: image::DynamicImage) -> ImageRgba {
    let rgba = imagen.to_rgba8();
    let (ancho, alto) = rgba.dimensions();
    ImageRgba {
        width: ancho,
        height: alto,
        data: rgba.into_raw(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Crea en memoria un PNG de 2x2 con colores conocidos.
    fn png_de_prueba() -> (Vec<u8>, Vec<u8>) {
        let pixeles: Vec<u8> = vec![
            255, 0, 0, 255, // rojo
            0, 255, 0, 255, // verde
            0, 0, 255, 255, // azul
            255, 255, 255, 128, // blanco semitransparente
        ];
        let imagen = image::RgbaImage::from_raw(2, 2, pixeles.clone()).unwrap();
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(imagen)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        (bytes, pixeles)
    }

    #[test]
    fn un_png_en_memoria_se_lee_con_sus_colores() {
        let (bytes, pixeles) = png_de_prueba();
        let imagen = load_image_bytes(&bytes).unwrap();
        assert_eq!((imagen.width, imagen.height), (2, 2));
        assert_eq!(imagen.data, pixeles);
    }

    #[test]
    fn bytes_que_no_son_una_imagen_dan_error_de_imagen() {
        let resultado = load_image_bytes(b"esto no es una imagen");
        assert!(matches!(resultado, Err(AssetError::Image { .. })));
    }

    #[test]
    fn un_archivo_inexistente_da_error_de_archivo() {
        let resultado = load_image("no_existe_esta_imagen.png");
        assert!(matches!(resultado, Err(AssetError::File { .. })));
    }
}
