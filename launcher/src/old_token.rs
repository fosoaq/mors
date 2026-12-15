//! Launchers before 0.9.0 kept an access token for the then private repository: in the macOS
//! keychain, elsewhere in a file only the user could read. Releases are public now, so the token is
//! removed once, at the first start of a launcher that needs none.

use crate::home::Home;

const SERVICE: &str = "mors-launcher";
const ACCOUNT: &str = "github-token";

/// Removes the kept token, if any. Errors are ignored: nothing reads it any more.
pub fn forget(home: &Home) {
    #[cfg(target_os = "macos")]
    {
        let _ = home;
        let _ = security_framework::passwords::delete_generic_password(SERVICE, ACCOUNT);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = std::fs::remove_file(home.root.join(format!("{SERVICE}-{ACCOUNT}")));
    }
}
