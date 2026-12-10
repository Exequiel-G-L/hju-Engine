# H J U Engine

Motor de videojuegos en Rust, concebido como una alternativa ligera a Unity.

## Estado del proyecto

- Fase 1: ventana, ECS y sprites 2D — completada.
- Fase 2: cámara 3D, mallas y luces — completada.
- Fase 3 y 3.5: física 2D/3D, audio, assets, escenas, prefabs y jerarquías — completadas.
- Fase 4: scripting en Rust, C, C++ y Python — pendiente.
- Fase 5: editor visual — pendiente.

## Compilar y ejecutar

Desde la carpeta raíz del repositorio, en PowerShell:

```powershell
cargo build --workspace
cargo test --workspace
cargo run -p sprite_demo --release
cargo run -p scene_demo --release
```

En `scene_demo`, pulsa **P** para lanzar el prefab de caja con física, **R** para
recargar la escena y **Esc** para salir. Las escenas y prefabs de ejemplo se guardan
en `escena_demo.json` y `prefab_caja.json`.

## Arquitectura

- `crates/core`: tiempo, ECS, componentes, jerarquía y escenas.
- `crates/window`: ventana y entrada mediante winit.
- `crates/render`: renderizado 2D/3D mediante wgpu.
- `crates/physics` y `crates/physics2d`: física con Rapier.
- `crates/audio`: reproducción de audio con Rodio.
- `crates/assets`: imágenes y modelos glTF.
- `crates/scene`: carga de escenas, prefabs y recursos.
- `examples`: demos independientes para probar cada módulo.

Requisitos: Rust estable >= 1.76 y una GPU compatible con Vulkan, DX12 o Metal.
