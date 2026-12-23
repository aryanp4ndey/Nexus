use crate::ipc::DesktopError;
use serde::Serialize;
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

pub const DEFAULT: &str = "Ctrl+Alt+Space";

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ShortcutStatus {
    pub chord: String,
    pub active: bool,
    pub issue: Option<DesktopError>,
}

pub struct Binding {
    status: Mutex<ShortcutStatus>,
    file: Option<PathBuf>,
}

fn parse(chord: &str) -> Result<Shortcut, DesktopError> {
    if chord.len() > "Ctrl+Shift+Space".len() {
        return Err(DesktopError::InvalidShortcut);
    }
    let (modifiers, key) = chord
        .rsplit_once('+')
        .ok_or(DesktopError::InvalidShortcut)?;
    if !matches!(modifiers, "Ctrl+Alt" | "Ctrl+Shift" | "Alt+Shift")
        || !(key == "Space" || (key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase()))
    {
        return Err(DesktopError::InvalidShortcut);
    }
    chord.parse().map_err(|_| DesktopError::InvalidShortcut)
}

trait Registrar {
    fn register(&self, key: Shortcut) -> Result<(), DesktopError>;
    fn remove(&self, key: Shortcut) -> Result<(), DesktopError>;
}
impl Registrar for AppHandle {
    fn register(&self, key: Shortcut) -> Result<(), DesktopError> {
        self.global_shortcut().register(key).map_err(|e| {
            // The plugin erases the platform error variant, retaining its message.
            if e.to_string()
                .to_ascii_lowercase()
                .contains("already registered")
            {
                DesktopError::InUse
            } else {
                DesktopError::RegistrationFailed
            }
        })
    }
    fn remove(&self, key: Shortcut) -> Result<(), DesktopError> {
        self.global_shortcut()
            .unregister(key)
            .map_err(|_| DesktopError::RegistrationFailed)
    }
}

impl ShortcutStatus {
    fn start(registrar: &impl Registrar, chord: String) -> Self {
        let issue = parse(&chord).and_then(|s| registrar.register(s)).err();
        Self {
            chord,
            active: issue.is_none(),
            issue,
        }
    }

    fn replace(&mut self, registrar: &impl Registrar, chord: String) -> Result<(), DesktopError> {
        let next = parse(&chord)?;
        if self.active && self.chord == chord {
            return Ok(());
        }
        registrar.register(next)?;
        if self.active {
            if let Err(e) = registrar.remove(parse(&self.chord)?) {
                registrar.remove(next)?;
                return Err(e);
            }
        }
        *self = Self {
            chord,
            active: true,
            issue: None,
        };
        Ok(())
    }
}

impl Binding {
    pub fn init(app: &AppHandle) -> Self {
        let file = app
            .path()
            .app_config_dir()
            .ok()
            .map(|dir| dir.join("palette-shortcut.txt"));
        let chord = file
            .as_ref()
            .filter(|path| {
                path.metadata()
                    .is_ok_and(|info| info.is_file() && info.len() <= 16)
            })
            .and_then(|p| fs::read_to_string(p).ok())
            .filter(|value| parse(value).is_ok())
            .unwrap_or_else(|| DEFAULT.to_owned());
        Self {
            status: Mutex::new(ShortcutStatus::start(app, chord)),
            file,
        }
    }

    pub fn current(&self) -> Result<ShortcutStatus, DesktopError> {
        self.status
            .try_lock()
            .map(|s| s.clone())
            .map_err(|_| DesktopError::Busy)
    }

    pub fn set(&self, app: &AppHandle, chord: String) -> Result<ShortcutStatus, DesktopError> {
        // Never wait on this lock on the event loop. Registration dispatches to the UI thread.
        let mut status = self.status.try_lock().map_err(|_| DesktopError::Busy)?;
        status.replace(app, chord)?;
        let saved = self.file.as_ref().is_some_and(|path| {
            let Some(dir) = path.parent() else {
                return false;
            };
            let temp = path.with_extension("tmp");
            fs::create_dir_all(dir)
                .and_then(|_| fs::write(&temp, &status.chord))
                .and_then(|_| fs::rename(&temp, path))
                .is_ok()
        });
        status.issue = (!saved).then_some(DesktopError::NotSaved);
        Ok(status.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Keys(RefCell<Vec<Shortcut>>);
    impl Registrar for Keys {
        fn register(&self, key: Shortcut) -> Result<(), DesktopError> {
            let mut keys = self.0.borrow_mut();
            if keys.contains(&key) {
                return Err(DesktopError::InUse);
            }
            keys.push(key);
            Ok(())
        }
        fn remove(&self, key: Shortcut) -> Result<(), DesktopError> {
            self.0.borrow_mut().retain(|k| *k != key);
            Ok(())
        }
    }
    #[test]
    fn conflicts_preserve_binding_and_duplicates_are_noops() {
        let keys = Keys::default();
        let mut status = ShortcutStatus::start(&keys, DEFAULT.into());
        status.replace(&keys, DEFAULT.into()).unwrap();
        let taken = "Ctrl+Shift+K";
        keys.register(parse(taken).unwrap()).unwrap();
        assert_eq!(
            status.replace(&keys, taken.into()),
            Err(DesktopError::InUse)
        );
        assert_eq!(status.chord, DEFAULT);
        assert_eq!(keys.0.borrow().len(), 2);
        status.replace(&keys, "Ctrl+Alt+J".into()).unwrap();
        assert!(!keys.0.borrow().contains(&parse(DEFAULT).unwrap()));
    }
    #[test]
    fn startup_conflict_can_be_retried() {
        let keys = Keys::default();
        let default = parse(DEFAULT).unwrap();
        keys.register(default).unwrap();
        let mut status = ShortcutStatus::start(&keys, DEFAULT.into());
        assert!(!status.active);
        keys.remove(default).unwrap();
        status.replace(&keys, DEFAULT.into()).unwrap();
        assert!(status.active);
    }
    #[test]
    fn only_supported_chords() {
        for input in [
            "A",
            "Ctrl+Alt+",
            "Ctrl+Ctrl+X",
            "Ctrl+Alt+F4",
            "Ctrl+Alt+AB",
            "Alt+Shift+a",
            "Win+Space",
            "Ctrl+Alt+Z ",
        ] {
            assert!(parse(input).is_err())
        }
        for prefix in ["Ctrl+Alt", "Ctrl+Shift", "Alt+Shift"] {
            for key in 'A'..='Z' {
                assert!(parse(&format!("{prefix}+{key}")).is_ok())
            }
        }
    }
}
