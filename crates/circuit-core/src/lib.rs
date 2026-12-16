pub mod commands;
pub mod fixture;
pub mod model;
pub mod parser;

use std::path::{Path, PathBuf};

/// Default `.ckt` file path in the workspace (clearly marked as a prototype scratch file).
pub fn default_circuit_path() -> PathBuf {
    if let Ok(path) = std::env::var("CRAFT_CKT_FILE") {
        return PathBuf::from(path);
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("envelope_follower.prototype.ckt")
}

/// Ensure the circuit file exists on disk (seeding it from `DEFAULT_CKT_SOURCE` if missing)
/// and load it into a `StudioState`.
pub fn load_or_seed_state(path: &Path) -> std::io::Result<model::StudioState> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, fixture::DEFAULT_CKT_SOURCE)?;
    }
    let source = std::fs::read_to_string(path)?;
    Ok(model::StudioState::from_source(
        path.to_path_buf(),
        source,
        "Initial Load",
    ))
}
