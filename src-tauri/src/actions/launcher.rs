use super::{catalog::ResolvedTarget, types::ActionError};
use std::process::Command;

pub trait LaunchAdapter: Send + Sync {
    fn launch(&self, target: &ResolvedTarget) -> Result<(), ActionError>;
}

pub struct WindowsLauncher;

impl LaunchAdapter for WindowsLauncher {
    fn launch(&self, target: &ResolvedTarget) -> Result<(), ActionError> {
        Command::new(&target.path)
            .spawn()
            .map(|_| ())
            .map_err(|_| ActionError::DispatchFailed)
    }
}
