//! The third-party modules that are installed (docs/third_party_modules.md 6): the folder and
//! its scan. The scan reads the manifests and no drawing. It reads files: call it off the UI's
//! thread.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::Path;

use orb_modules::{ModulesDir, Registry, modules_dir_from, scan};

/// The modules folder of an app whose settings are in `settings_file`: `ORB_MODULES_DIR`, else
/// `modules` beside that file. `None` for an app without a settings file and without the
/// variable: the user's configuration folder is never looked for here.
pub fn folder(settings_file: Option<&Path>) -> Option<ModulesDir> {
    folder_from(settings_file, |name| std::env::var_os(name))
}

/// [`folder`] with the environment as a function. Only `ORB_MODULES_DIR` is asked of it.
fn folder_from(
    settings_file: Option<&Path>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Option<ModulesDir> {
    let named = env("ORB_MODULES_DIR").filter(|v| !v.is_empty());
    if named.is_none() && settings_file.is_none() {
        return None;
    }
    // the settings file stands for `ORB_UI_CONFIG`, and no other variable is passed on
    modules_dir_from(None, |name| match name {
        "ORB_MODULES_DIR" => named.clone(),
        "ORB_UI_CONFIG" => settings_file.map(|f| f.as_os_str().to_owned()),
        _ => None,
    })
}

/// What a scan found.
#[derive(Debug, Default)]
pub struct Installed {
    pub registry: Registry,
    /// Why the folder could not be read: the registry is then empty.
    pub error: Option<String>,
}

/// The modules of `dir`. A folder that is not there holds none, and is not made.
pub fn installed(dir: Option<&ModulesDir>) -> Installed {
    match dir.map(scan) {
        Some(Ok(registry)) => Installed {
            registry,
            error: None,
        },
        Some(Err(e)) if e.error.kind() != ErrorKind::NotFound => Installed {
            registry: Registry::default(),
            error: Some(e.to_string()),
        },
        _ => Installed::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A user's environment: every variable names something of the user's.
    fn users(name: &str) -> Option<OsString> {
        (name != "ORB_MODULES_DIR").then(|| format!("/user/{name}").into())
    }

    #[test]
    fn an_app_without_a_settings_file_looks_nowhere() {
        assert_eq!(folder_from(None, users), None);
        let empty = |name: &str| match name {
            "ORB_MODULES_DIR" => Some(OsString::new()),
            other => users(other),
        };
        assert_eq!(folder_from(None, empty), None);
    }

    #[test]
    fn the_folder_is_the_variables_else_beside_the_settings_file() {
        let settings = Path::new("/scratch/ui.toml");
        let beside = folder_from(Some(settings), users).unwrap();
        assert_eq!(beside.path, Path::new("/scratch/modules"));
        let named = |_: &str| Some(OsString::from("/named"));
        for file in [None, Some(settings)] {
            let found = folder_from(file, named).unwrap();
            assert_eq!(found.path, Path::new("/named"));
        }
    }
}
