pub mod api;
pub mod pieces;
pub mod poem;
pub mod render;
pub mod solver;
pub mod syllables;
pub mod whole;
#[cfg(target_arch = "wasm32")]
mod wasm;
