//! Ventana, entrada y bucle principal del motor (sobre winit).

mod app;
mod input;

pub use app::{run, App, Context, WindowConfig};
pub use input::Input;

// Reexportamos lo que el usuario del motor necesita para leer la entrada.
pub use winit;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
pub use winit::window::Window;
