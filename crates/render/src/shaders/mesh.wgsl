// Shader 3D: ambiente + luz direccional + hasta 8 luces puntuales (Blinn-Phong).
// Sin sombras y sin PBR (Fase 2).

struct PuntualGpu {
    pos_radio: vec4<f32>, // xyz = posición, w = radio
    color: vec4<f32>,     // rgb ya multiplicado por la intensidad
};

struct Escena {
    view_proj: mat4x4<f32>,
    camara_pos: vec4<f32>,
    ambiente: vec4<f32>,
    dir_luz: vec4<f32>,   // xyz = hacia dónde viaja la luz (normalizada)
    dir_color: vec4<f32>, // rgb ya multiplicado por la intensidad
    info: vec4<f32>,      // x = número de luces puntuales activas
    puntuales: array<PuntualGpu, 8>,
};

struct Material {
    color: vec4<f32>,
    params: vec4<f32>,    // x = fuerza del brillo especular, y = dureza (shininess)
};

@group(0) @binding(0) var<uniform> escena: Escena;
@group(1) @binding(0) var<uniform> material: Material;
@group(2) @binding(0) var textura: texture_2d<f32>;
@group(2) @binding(1) var muestreador: sampler;

struct EntradaVertice {
    @location(0) posicion: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Matriz de modelo por instancia (4 columnas).
    @location(3) modelo0: vec4<f32>,
    @location(4) modelo1: vec4<f32>,
    @location(5) modelo2: vec4<f32>,
    @location(6) modelo3: vec4<f32>,
    // Matriz de normales por instancia (3 columnas, la 4ª componente sobra).
    @location(7) normal0: vec4<f32>,
    @location(8) normal1: vec4<f32>,
    @location(9) normal2: vec4<f32>,
};

struct Salida {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos_mundo: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_main(entrada: EntradaVertice) -> Salida {
    let modelo = mat4x4<f32>(entrada.modelo0, entrada.modelo1, entrada.modelo2, entrada.modelo3);
    let mat_normal = mat3x3<f32>(entrada.normal0.xyz, entrada.normal1.xyz, entrada.normal2.xyz);
    let pos_mundo = modelo * vec4<f32>(entrada.posicion, 1.0);

    var salida: Salida;
    salida.clip = escena.view_proj * pos_mundo;
    salida.pos_mundo = pos_mundo.xyz;
    salida.normal = mat_normal * entrada.normal;
    salida.uv = entrada.uv;
    return salida;
}

@fragment
fn fs_main(entrada: Salida) -> @location(0) vec4<f32> {
    // La textura se muestrea antes de cualquier condicional (requisito de WGSL).
    let color_textura = textureSample(textura, muestreador, entrada.uv);
    let base = material.color * color_textura;

    let n = normalize(entrada.normal);
    let hacia_camara = normalize(escena.camara_pos.xyz - entrada.pos_mundo);
    let fuerza_esp = material.params.x;
    let dureza = max(material.params.y, 1.0);

    var difusa = escena.ambiente.rgb;
    var especular = vec3<f32>(0.0);

    // --- Luz direccional ---
    let l_dir = -escena.dir_luz.xyz;
    let nl_dir = max(dot(n, l_dir), 0.0);
    difusa = difusa + escena.dir_color.rgb * nl_dir;
    if (nl_dir > 0.0) {
        let h = normalize(l_dir + hacia_camara);
        especular = especular + escena.dir_color.rgb * pow(max(dot(n, h), 0.0), dureza) * fuerza_esp;
    }

    // --- Luces puntuales ---
    let cantidad = u32(escena.info.x);
    for (var i = 0u; i < cantidad; i = i + 1u) {
        let luz = escena.puntuales[i];
        let hacia_luz = luz.pos_radio.xyz - entrada.pos_mundo;
        let dist = length(hacia_luz);
        let radio = max(luz.pos_radio.w, 0.0001);
        // Atenuación suave: 1 en la luz y 0 exacto en el borde del radio.
        let t = saturate(1.0 - (dist * dist) / (radio * radio));
        let atenuacion = t * t;
        if (atenuacion > 0.0) {
            let l = hacia_luz / max(dist, 0.0001);
            let nl = max(dot(n, l), 0.0);
            difusa = difusa + luz.color.rgb * nl * atenuacion;
            if (nl > 0.0) {
                let h = normalize(l + hacia_camara);
                especular = especular + luz.color.rgb * pow(max(dot(n, h), 0.0), dureza) * fuerza_esp * atenuacion;
            }
        }
    }

    let rgb = base.rgb * difusa + especular;
    return vec4<f32>(rgb, 1.0);
}
