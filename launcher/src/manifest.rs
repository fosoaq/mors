//! A release's manifest: what it holds, signed with Mors' release key (minisign).

use serde::{Deserialize, Serialize};

/// Mors' release public key (`mors-release keygen` wrote it).
pub const PUBLIC_KEY: &str = include_str!("../mors.pub");

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileRef {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

/// Horizon's own signed launcher program, as Horizon released it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cli {
    pub version: String,
    pub archive: FileRef,
    /// The program inside the archive.
    pub program: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub format: u32,
    /// Mors' version.
    pub version: String,
    /// The Minecraft version this release plays (`"26.4.1"`, `"26.3"`…); older releases omitted it (`"26.3"`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub game: String,
    /// The Horizon commit the game is built from (the fork's).
    pub horizon: String,
    pub platform: String,
    /// The base version folder in the package.
    pub base: String,
    /// The native build folder with Mors in the package.
    pub build: String,
    pub package: FileRef,
    pub cli: Cli,
    /// The Mors launcher of this release (launchers before 0.2.0 don't read it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher: Option<LauncherRef>,
    /// The mod tools: what building native mods beside Mors needs (older releases have none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdk: Option<SdkRef>,
    /// Native mods that come with this release (older releases have none): put in the player's native mods folder once, for the next Build.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<BundledMod>,
    /// Builds of this release with first-party native mods in them, made ahead of time (older releases have none):
    /// the player who turns those mods on gets the ready files instead of a compile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prebuilt: Vec<PrebuiltBuild>,
}

/// A build of the release with some first-party native mods in it: only the files that differ from the release's own
/// build (their libraries and `native-mods.json`'s rows), in one archive.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PrebuiltBuild {
    /// Exactly these mods are in it, each as the `.hmod` it was built from.
    pub mods: Vec<PrebuiltMod>,
    pub archive: FileRef,
}

/// A mod in a ready build: the `.hmod` it was compiled from, by version and by the SHA-256 of the file.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PrebuiltMod {
    pub id: String,
    pub version: String,
    pub sha256: String,
}

/// A native mod the release brings: its `.hmod` and whether it starts turned on.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BundledMod {
    pub id: String,
    pub version: String,
    /// Turned on when the player first gets it.
    pub on: bool,
    pub archive: FileRef,
}

/// The fork's prebuilt mod SDK and the developer provenance of the base, as one archive holding
/// `sdk/` (the SDK folder) and `developer/` (`developer.json` and `developer-source.tar`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SdkRef {
    /// The developer base's version tag the build runs on (`developer-<digest>`).
    pub tag: String,
    /// The Horizon commit the SDK was built from.
    pub revision: String,
    pub archive: FileRef,
}

/// The launcher itself: its version and the archive holding it (`program` inside it: the app on
/// macOS, the program elsewhere).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LauncherRef {
    pub version: String,
    pub archive: FileRef,
    pub program: String,
}

pub const FORMAT: u32 = 1;

/// Dotted numeric version key (`"26.4.1"` → `[26, 4, 1]`) for ordering game, Mors and CLI versions.
pub fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|n| n.parse::<u64>().unwrap_or(0)).collect()
}

/// The Minecraft version a Mors release targets when its manifest or release notes omit it
/// (every release up to 0.36.1 targeted 26.3; newer ones target 26.4.1).
pub fn infer_game(mors_version: &str) -> &'static str {
    if !mors_version.is_empty() && version_key(mors_version) <= vec![0, 36, 1] {
        "26.3"
    } else {
        crate::content::DEFAULT_GAME
    }
}

impl Manifest {
    /// The Minecraft version this release targets (`"26.4.1"`, `"26.3"`…).
    pub fn game_version(&self) -> &str {
        if self.game.is_empty() { infer_game(&self.version) } else { &self.game }
    }

    /// The release tagged `tag` as far as this manifest names its files: enough to download any
    /// of them without asking GitHub's API for the release.
    pub fn release(&self, tag: &str) -> crate::github::Release {
        let files = [&self.package, &self.cli.archive]
            .into_iter()
            .chain(self.launcher.iter().map(|l| &l.archive))
            .chain(self.sdk.iter().map(|s| &s.archive))
            .chain(self.mods.iter().map(|m| &m.archive))
            .chain(self.prebuilt.iter().map(|p| &p.archive));
        release_of(tag, files)
    }
}

/// The release tagged `tag`, as far as `files` name its assets.
pub fn release_of<'a>(tag: &str, files: impl Iterator<Item = &'a FileRef>) -> crate::github::Release {
    crate::github::Release {
        tag_name: tag.to_owned(),
        assets: files
            .map(|f| crate::github::Asset {
                id: 0,
                name: f.file.clone(),
                size: f.size,
                browser_download_url: crate::github::asset_url(tag, &f.file),
            })
            .collect(),
        body: None,
        published_at: None,
        prerelease: false,
        draft: false,
    }
}

/// The manifest's file name for a platform; its signature adds `.minisig`.
pub fn name(platform: &str) -> String {
    format!("manifest-{platform}.json")
}

pub fn platform() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-arm64"
    } else if cfg!(target_os = "macos") {
        "macos-x64"
    } else if cfg!(windows) {
        "windows-x64"
    } else {
        "linux-x64"
    }
}

/// The key's base64 line (the file's last line; its first is a comment).
fn key_line(text: &str) -> &str {
    text.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("")
}

/// The manifest, when `signature` is Mors' over exactly `bytes`.
/// Whether `bytes` are signed by Mors' key (any signed file: the manifest, the profiles' index).
pub fn signed(bytes: &[u8], signature: &str, key: &str) -> Result<(), String> {
    let key = minisign_verify::PublicKey::from_base64(key_line(key))
        .map_err(|e| format!("The launcher's release key does not read: {e}"))?;
    let signature =
        minisign_verify::Signature::decode(signature).map_err(|e| format!("The signature does not read: {e}"))?;
    key.verify(bytes, &signature, false).map_err(|_| "Not signed by Mors' key: refused.".to_string())
}

pub fn verify(bytes: &[u8], signature: &str, key: &str) -> Result<Manifest, String> {
    let key = minisign_verify::PublicKey::from_base64(key_line(key))
        .map_err(|e| format!("The launcher's release key does not read: {e}"))?;
    let signature = minisign_verify::Signature::decode(signature)
        .map_err(|e| format!("The release's signature does not read: {e}"))?;
    key.verify(bytes, &signature, false)
        .map_err(|_| "The release is not signed by Mors' key: it was not installed.".to_string())?;
    let manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|e| format!("The release's manifest does not read: {e}"))?;
    if manifest.format != FORMAT {
        return Err(format!(
            "The release has manifest format {}; this launcher reads {FORMAT}. Update the launcher.",
            manifest.format
        ));
    }
    for name in [&manifest.base, &manifest.build] {
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(format!("The manifest names a bad version folder: {name:?}"));
        }
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn sample() -> Vec<u8> {
        let file = FileRef { file: "p.tar.gz".into(), size: 1, sha256: "00".into() };
        serde_json::to_vec(&Manifest {
            format: FORMAT,
            version: "0.1.0".into(),
            game: "26.3".into(),
            horizon: "ae632ed".into(),
            platform: "macos-arm64".into(),
            base: "nightly-2026-11-24-ae632ed".into(),
            build: "native-ae632ed-x".into(),
            package: file.clone(),
            cli: Cli { version: "0.2.107".into(), archive: file, program: "Horizon.app/x".into() },
            launcher: None,
            sdk: None,
            mods: Vec::new(),
            prebuilt: Vec::new(),
        })
        .unwrap()
    }

    #[test]
    fn only_the_signed_bytes_and_the_right_key_pass() {
        let minisign::KeyPair { pk, sk } = minisign::KeyPair::generate_encrypted_keypair(Some(String::new())).unwrap();
        let key = pk.to_box().unwrap().to_string();
        let bytes = sample();
        let sig = minisign::sign(None, &sk, Cursor::new(&bytes), None, None).unwrap().to_string();
        assert!(verify(&bytes, &sig, &key).is_ok());
        // A changed manifest, or Mors' real key against a test signature, is refused.
        let mut changed = bytes.clone();
        changed[10] ^= 1;
        assert!(verify(&changed, &sig, &key).is_err());
        assert!(verify(&bytes, &sig, PUBLIC_KEY).is_err());
    }

    #[test]
    fn a_manifest_without_ready_builds_reads_and_one_with_them_names_their_archives() {
        let mut m: Manifest = serde_json::from_slice(&sample()).unwrap();
        assert!(m.prebuilt.is_empty() && !String::from_utf8(sample()).unwrap().contains("prebuilt"));
        m.prebuilt.push(PrebuiltBuild {
            mods: vec![PrebuiltMod { id: "emi".into(), version: "0.6.0".into(), sha256: "ab".into() }],
            archive: FileRef { file: "mors-mods-emi.tar.gz".into(), size: 7, sha256: "cd".into() },
        });
        let back: Manifest = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        assert!(m.release("mors-v0.1.0").asset("mors-mods-emi.tar.gz").is_ok());
    }

    #[test]
    fn game_version_uses_explicit_field_and_falls_back_cleanly() {
        let mut m: Manifest = serde_json::from_slice(&sample()).unwrap();
        assert_eq!(m.game_version(), "26.3");
        m.game.clear();
        m.version = "0.36.1".into();
        assert_eq!(m.game_version(), "26.3");
        m.version = "0.37.0".into();
        assert_eq!(m.game_version(), "26.4.1");
        m.game = "26.5".into();
        assert_eq!(m.game_version(), "26.5");
        assert!(version_key("26.4.1") > version_key("26.3"));
    }
}
