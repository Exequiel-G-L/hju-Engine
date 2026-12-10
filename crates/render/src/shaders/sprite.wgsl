// Sprites instanciados: un quad unitario + datos por instancia.

struct Camara {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camara: Camara;
@group(1) @binding(0) var textura: texture_2d<f32>;
@group(1) @binding(1) var muestreador: sampler;

struct EntradaVertice {
    // Esquina del quad unitario, en [-0.5, 0.5].
    @location(0) esquina: vec2<f32>,
    // Datos por instancia.
    @location(1) posicion: vec2<f32>,
    @location(2) tamano: vec2<f32>,
    @location(3) rot_z: vec2<f32>,   // x = rotación (rad), y = z
    @location(4) uv_rect: vec4<f32>, // u, v, ancho, alto
    @location(5) color: vec4<f32>,
};

struct SalidaVertice {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(v: EntradaVertice) -> SalidaVertice {
    let local = v.esquina * v.tamano;
    let c = cos(v.rot_z.x);
    let s = sin(v.rot_z.x);
    let rotado = vec2<f32>(local.x * c - local.y * s, local.x * s + local.y * c);
    let mundo = vec3<f32>(rotado + v.posicion, v.rot_z.y);

    // La arriba del sprite (y positivo) corresponde a la fila 0 de la textura.
    let uv_unitario = vec2<f32>(v.esquina.x + 0.5, 0.5 - v.esquina.y);

    var salida: SalidaVertice;
    salida.clip = camara.view_proj * vec4<f32>(mundo, 1.0);
    salida.uv = v.uv_rect.xy + uv_unitario * v.uv_rect.zw;
    salida.color = v.color;
    return salida;
}

@fragment
fn fs_main(e: SalidaVertice) -> @location(0) vec4<f32> {
    return textureSample(textura, muestreador, e.uv) * e.color;
}
