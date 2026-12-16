pub mod catalog;
pub mod commands;
pub mod fixture;
pub mod model;

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::PathBuf;

/// Throwaway discovery record written by `workbench-studio` when its loopback `ControlChannel` starts.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ControlEndpoint {
    pub addr: SocketAddr,
    pub token: String,
    pub pid: u32,
}

/// Throwaway path in `/tmp` for auto-discovering the live prototype GUI from `workbench-cli`.
pub fn control_discovery_path() -> PathBuf {
    std::env::temp_dir().join("workbench-studio-proto-control.json")
}

pub fn write_control_endpoint(endpoint: &ControlEndpoint) -> std::io::Result<()> {
    let path = control_discovery_path();
    let json = serde_json::to_string_pretty(endpoint)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&path, json)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn read_control_endpoint() -> Option<ControlEndpoint> {
    let bytes = std::fs::read(control_discovery_path()).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn remove_control_endpoint() {
    let _ = std::fs::remove_file(control_discovery_path());
}
