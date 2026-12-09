//! The player's token (GitHub's or GitLab's): in the macOS keychain; elsewhere a file only the user can read.

use crate::home::Home;

const SERVICE: &str = "mors-launcher";
const ACCOUNT: &str = "github-token";

/// The token: `MORS_GITLAB_TOKEN` or `MORS_GITHUB_TOKEN` when set (checks without a window), else
/// the stored one.
pub fn get(home: &Home) -> Option<String> {
    for var in ["MORS_GITLAB_TOKEN", "MORS_GITHUB_TOKEN"] {
        if let Some(token) = std::env::var(var).ok().filter(|t| !t.trim().is_empty()) {
            return Some(token.trim().to_owned());
        }
    }
    imp::get(home).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

pub fn set(home: &Home, token: &str) -> Result<(), String> {
    imp::set(home, token.trim())
}

pub fn forget(home: &Home) -> Result<(), String> {
    imp::forget(home)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use security_framework::passwords;

    pub fn get(_: &Home) -> Option<String> {
        passwords::get_generic_password(SERVICE, ACCOUNT)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    pub fn set(_: &Home, token: &str) -> Result<(), String> {
        passwords::set_generic_password(SERVICE, ACCOUNT, token.as_bytes())
            .map_err(|e| format!("The keychain did not keep the token: {e}"))
    }

    pub fn forget(_: &Home) -> Result<(), String> {
        match passwords::delete_generic_password(SERVICE, ACCOUNT) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()), // errSecItemNotFound
            Err(e) => Err(format!("The keychain did not remove the token: {e}")),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;
    use std::fs;

    fn path(home: &Home) -> std::path::PathBuf {
        home.root.join(format!("{SERVICE}-{ACCOUNT}"))
    }

    pub fn get(home: &Home) -> Option<String> {
        fs::read_to_string(path(home)).ok()
    }

    pub fn set(home: &Home, token: &str) -> Result<(), String> {
        fs::create_dir_all(&home.root).map_err(|e| e.to_string())?;
        let file = path(home);
        fs::write(&file, token).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn forget(home: &Home) -> Result<(), String> {
        match fs::remove_file(path(home)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}
