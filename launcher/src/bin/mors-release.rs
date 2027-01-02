//! Packs and signs a Mors release (the release workflow, or a Mac).
//!
//!   mors-release keygen
//!       A new release key: the secret in ~/.config/mors/minisign.key (never in the repository),
//!       the public one written to launcher/mors.pub, which the launcher is built with.
//!   mors-release rehearsal-key DIR
//!       A one-time key for a release rehearsal (a pull request, where the real key is not): writes
//!       DIR/secret.key, DIR/public.key and DIR/password. With MORS_REHEARSAL_PUBLIC_KEY set to the public
//!       one, `add-launcher`, `sign` and `verify` check signatures against it instead of Mors' own key.
//!   mors-release add-launcher --manifest FILE --launcher-app PATH --launcher-version VER --out DIR
//!       A launcher for a release already out: its archive, and the release's manifest (as
//!       downloaded) naming it, signed again. Mors' own files are untouched. Any platform's:
//!       PATH is Mors.app for a macOS manifest, else a folder holding the program CI built.
//!       For macOS, on a Mac, it also builds the installer (as `dmg` does), and so does `package`.
//!   mors-release sign --manifest FILE --platform P --version V --out DIR
//!       A manifest built unsigned (`package --no-sign yes`) signed with the release key (the
//!       release workflow does this, with the MORS_SIGN_KEY and MORS_SIGN_PASSWORD secrets).
//!   mors-release dmg --launcher-app Mors.app --out DIR
//!       Only the installer, Mors-macOS-arm64.dmg, with dmgbuild (`MORS_DMGBUILD`, else PATH;
//!       pinned in packaging/macos/requirements.txt).
//!   mors-release verify DIR
//!       A release's manifests as downloaded into DIR (each with its .minisig), checked as the
//!       launcher checks them; with DIR/assets.json (`gh api repos/…/releases/tags/TAG`) every
//!       file they name must be on the release with that size and checksum.
//!   mors-release prebuilt-pack --versions DIR --stock TAG --build TAG --mods ID:VERSION:SHA256,... --version VER
//!                              --out DIR --entries DIR
//!       A build with first-party mods in it (`--build`, made by Horizon's launcher program) against the release's
//!       own build `--stock`: only the files that differ, in `mors-mods-....tar.gz` in `--out`, and the manifest row
//!       for it in `--entries`. `package --ready DIR` and `add-prebuilt` read the rows.
//!   mors-release add-prebuilt --manifest FILE --entries DIR --archives DIR --out DIR
//!       The ready builds whose rows are in `--entries` (their archives in `--archives`), put into a release's
//!       manifest (everything else kept) and signed again.
//!   mors-release package --versions DIR --build TAG --base-name NAME --cli-app PATH
//!                        --cli-version VER --version VER --out DIR [--no-sign yes]
//!                        [--launcher-app PATH --launcher-version VER] [--ready DIR]
//!       From a Horizon launcher's versions folder: the native build TAG (Mors in it) and its
//!       developer base, the base renamed NAME (a Nightly-style tag). Writes the package, the
//!       archive of Horizon's own signed launcher program, the manifest and its signature.

use mors_launcher::{
    archive::{self, Folder},
    github::sha256_file,
    manifest::{self, Cli, FileRef, Manifest, PrebuiltBuild, PrebuiltMod},
};
use sha2::Digest;
use std::{
    collections::HashMap,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

/// What a build folder holds that is not shipped: Mojang's files prepared on this machine, the
/// developer install's provenance and source, and the launcher's own bookkeeping.
const LEAVE_OUT: &[&str] = &[".local", "developer.json", "developer-source.tar", ".last-used"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => keygen(args.iter().any(|a| a == "--force")),
        Some("package") => package(&flags(&args[1..])),
        Some("rehearsal-key") => rehearsal_key(Path::new(args.get(1).map(String::as_str).unwrap_or("."))),
        Some("add-launcher") => add_launcher(&flags(&args[1..])),
        Some("dmg") => dmg(&flags(&args[1..])),
        Some("sign") => sign_manifest(&flags(&args[1..])),
        Some("sdk-pack") => sdk_pack(&flags(&args[1..])),
        Some("add-sdk") => add_sdk(&flags(&args[1..])),
        Some("add-mods") => add_mods(&flags(&args[1..])),
        Some("prebuilt-pack") => prebuilt_pack(&flags(&args[1..])),
        Some("add-prebuilt") => add_prebuilt(&flags(&args[1..])),
        Some("verify") => verify(Path::new(args.get(1).map(String::as_str).unwrap_or("."))),
        Some("sign-profiles") => sign_profiles(Path::new(args.get(1).map(String::as_str).unwrap_or("profiles"))),
        Some("sign-mods") => sign_mods(Path::new(args.get(1).map(String::as_str).unwrap_or("mods"))),
        Some("publish-mod") => publish_mod(&flags(&args[1..])),
        _ => Err("usage: mors-release keygen [--force] | rehearsal-key DIR | sign-profiles [DIR] | sign-mods [DIR] | publish-mod --hmod FILE --repo OWNER/REPO --tag vX.Y.Z [--mods-dir DIR] | verify DIR | add-launcher … | dmg --launcher-app Mors.app --out DIR | package --versions DIR --build TAG --base-name NAME --cli-app PATH --cli-version VER --version VER --out DIR".into()),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn flags(args: &[String]) -> HashMap<String, String> {
    args.chunks(2)
        .filter_map(|pair| Some((pair[0].trim_start_matches("--").to_owned(), pair.get(1)?.clone())))
        .collect()
}

fn need<'a>(flags: &'a HashMap<String, String>, name: &str) -> Result<&'a str, String> {
    flags.get(name).map(String::as_str).ok_or_else(|| format!("--{name} is required"))
}

fn secret_path() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/mors/minisign.key")
}

/// A random password for a key: 48 hex digits.
fn random_password() -> Result<String, String> {
    let mut seed = [0u8; 24];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut seed))
        .map_err(|e| e.to_string())?;
    Ok(seed.iter().map(|b| format!("{b:02x}")).collect())
}

/// A new key pair, the secret one encrypted with `password`: (the secret key's text, the public key's).
fn make_keypair(password: String) -> Result<(String, String), String> {
    let minisign::KeyPair { pk, sk } =
        minisign::KeyPair::generate_encrypted_keypair(Some(password)).map_err(|e| e.to_string())?;
    let secret = sk.to_box(None).map_err(|e| e.to_string())?.to_string();
    let public = pk.to_box().map_err(|e| e.to_string())?.to_string();
    Ok((secret, public))
}

/// `rehearsal-key DIR`: a key for one rehearsal only, so the release key never leaves the release job.
fn rehearsal_key(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let password = random_password()?;
    let (secret, public) = make_keypair(password.clone())?;
    for (name, text) in [("secret.key", secret), ("public.key", public), ("password", password)] {
        fs::write(dir.join(name), text).map_err(|e| e.to_string())?;
    }
    println!("a one-time rehearsal key in {}", dir.display());
    Ok(())
}

/// The public key signatures are checked against: Mors' own, or in a rehearsal the one-time key's.
fn public_key() -> String {
    match std::env::var("MORS_REHEARSAL_PUBLIC_KEY") {
        Ok(key) if !key.trim().is_empty() => key,
        _ => manifest::PUBLIC_KEY.to_owned(),
    }
}

fn keygen(force: bool) -> Result<(), String> {
    let secret = secret_path();
    if secret.exists() && !force {
        return Err(format!("{} exists; --force replaces it (old releases then stop verifying)", secret.display()));
    }
    // The secret key is encrypted with a random password kept in the keychain, so the file alone
    // signs nothing.
    let password = random_password()?;
    set_password(&password)?;
    let (sk_box, public) = make_keypair(password)?;
    fs::create_dir_all(secret.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&secret, sk_box).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("mors.pub");
    fs::write(&out, &public).map_err(|e| e.to_string())?;
    println!("secret key: {}\npublic key: {}", secret.display(), out.display());
    Ok(())
}

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "mors-release";
#[cfg(target_os = "macos")]
const KEYCHAIN_ACCOUNT: &str = "minisign-password";

#[cfg(target_os = "macos")]
fn set_password(password: &str) -> Result<(), String> {
    security_framework::passwords::set_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT, password.as_bytes())
        .map_err(|e| format!("The keychain did not keep the key's password: {e}"))
}

/// The key's password: MORS_SIGN_PASSWORD (a secret of the release job), else this Mac's keychain.
#[cfg(target_os = "macos")]
fn password() -> Result<String, minisign::PError> {
    if let Some(given) = std::env::var("MORS_SIGN_PASSWORD").ok().filter(|p| !p.is_empty()) {
        return Ok(given);
    }
    security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(|| minisign::PError::new(minisign::ErrorKind::Io, "the key's password is not in the keychain"))
}

#[cfg(not(target_os = "macos"))]
fn set_password(_: &str) -> Result<(), String> {
    Err("releases are signed on macOS".into())
}

/// Elsewhere (CI): the password from MORS_SIGN_PASSWORD, a secret of the release job.
#[cfg(not(target_os = "macos"))]
fn password() -> Result<String, minisign::PError> {
    std::env::var("MORS_SIGN_PASSWORD")
        .map_err(|_| minisign::PError::new(minisign::ErrorKind::Io, "MORS_SIGN_PASSWORD is not set"))
}

/// `sign-profiles DIR`: lists the profiles from Mors (`DIR/<name>.txt`) in `DIR/index.json` with
/// their checksums and signs it (`index.json.minisig`); launchers take only what it lists.
fn sign_profiles(dir: &Path) -> Result<(), String> {
    let mut list = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let file = e.file_name().to_string_lossy().into_owned();
        let Some(name) = file.strip_suffix(".txt") else { continue };
        let bytes = fs::read(e.path()).map_err(|e| e.to_string())?;
        if !bytes.starts_with(b"# mors profile") {
            return Err(format!("{file} is not a Mors profile."));
        }
        list.push(serde_json::json!({ "name": name, "sha256": mors_launcher::github::hex(&sha2::Sha256::digest(&bytes)), "size": bytes.len() }));
    }
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({ "profiles": list })).map_err(|e| e.to_string())?;
    let secret = match std::env::var("MORS_SIGN_KEY") {
        Ok(key) if !key.trim().is_empty() => key,
        _ => fs::read_to_string(secret_path()).map_err(|e| format!("{}: {e}", secret_path().display()))?,
    };
    let sk = minisign::SecretKeyBox::from_string(&secret)
        .and_then(|b| b.into_secret_key(Some(password()?)))
        .map_err(|e| e.to_string())?;
    let signature =
        minisign::sign(None, &sk, Cursor::new(&bytes), Some("mors profiles"), None).map_err(|e| e.to_string())?;
    manifest::signed(&bytes, &signature.to_string(), manifest::PUBLIC_KEY)?;
    fs::write(dir.join("index.json"), &bytes).map_err(|e| e.to_string())?;
    fs::write(dir.join("index.json.minisig"), signature.to_string()).map_err(|e| e.to_string())?;
    println!("{} profiles listed and signed in {}", list.len(), dir.display());
    Ok(())
}

fn load_secret_key() -> Result<minisign::SecretKey, String> {
    let secret = match std::env::var("MORS_SIGN_KEY") {
        Ok(key) if !key.trim().is_empty() => key,
        _ => fs::read_to_string(secret_path()).map_err(|e| format!("{}: {e}", secret_path().display()))?,
    };
    minisign::SecretKeyBox::from_string(&secret)
        .and_then(|b| b.into_secret_key(Some(password()?)))
        .map_err(|e| e.to_string())
}

/// `sign-mods [DIR]`: validates `DIR/index.json` (first-party optional mods), formats it, and
/// writes `DIR/index.json.minisig` checked against `manifest::PUBLIC_KEY`.
fn sign_mods(dir: &Path) -> Result<(), String> {
    let index_path = dir.join("index.json");
    let raw = fs::read(&index_path).map_err(|e| format!("{}: {e}", index_path.display()))?;
    let mut index: mors_launcher::first_party::Index =
        serde_json::from_slice(&raw).map_err(|e| format!("index.json: {e}"))?;
    let repo_root = dir.parent().unwrap_or(dir);
    for entry in &mut index.mods {
        if !entry.valid() {
            return Err(format!("mod entry {:?} is not valid", entry.id));
        }
        if !entry.icon.is_empty() {
            let icon_file = repo_root.join(&entry.icon);
            if icon_file.is_file() {
                entry.icon_sha256 = sha256_file(&icon_file)?;
            }
        }
    }
    let bytes = serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?;
    let sk = load_secret_key()?;
    let signature =
        minisign::sign(None, &sk, Cursor::new(&bytes), Some("mors mods"), None).map_err(|e| e.to_string())?;
    mors_launcher::first_party::verify_index(&bytes, &signature.to_string(), manifest::PUBLIC_KEY)?;
    fs::write(&index_path, &bytes).map_err(|e| e.to_string())?;
    fs::write(dir.join("index.json.minisig"), signature.to_string()).map_err(|e| e.to_string())?;
    println!("{} first-party mods verified and signed in {}", index.mods.len(), dir.display());
    Ok(())
}

/// Reads `[native] horizon` out of a `.hmod`'s `horizon-mod.toml`.
fn hmod_horizon_pin(file: &Path) -> Option<String> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(fs::File::open(file).ok()?).ok()?;
    let mut text = String::new();
    zip.by_name("horizon-mod.toml").ok()?.take(1 << 20).read_to_string(&mut text).ok()?;
    let table: toml::Table = text.parse().ok()?;
    table.get("native")?.as_table()?.get("horizon")?.as_str().map(str::to_owned)
}

/// `publish-mod --hmod FILE --repo OWNER/REPO --tag vX.Y.Z [--allow-new yes] [--mods-dir mods] [--summary …] [--changelog …] [--categories a,b] [--published ISO] [--fallback-release TAG]`
/// Extracts metadata and `icon.png` from `FILE`, updates `<mods-dir>/index.json` and signs `<mods-dir>/index.json.minisig`.
fn publish_mod(flags: &HashMap<String, String>) -> Result<(), String> {
    let hmod = PathBuf::from(need(flags, "hmod")?);
    let repo = need(flags, "repo")?;
    let tag = need(flags, "tag")?;
    let mods_dir = PathBuf::from(flags.get("mods-dir").map(String::as_str).unwrap_or("mods"));
    // What the feed signs must read the same to every zip reader, the game's included.
    mors_launcher::native::strict(&hmod).map_err(|e| format!("{}: {e}", hmod.display()))?;
    let pkg = mors_launcher::native::read(&hmod).map_err(|e| format!("{}: {e}", hmod.display()))?;
    if !pkg.native {
        return Err(format!("{} is not a native .hmod", hmod.display()));
    }
    if mors_launcher::native::is_core(&pkg.id) {
        return Err(format!("{} is a core built-in mod, not an optional Discover mod", pkg.id));
    }
    let file_meta = file_ref(&hmod)?;
    let index_path = mods_dir.join("index.json");
    let mut index: mors_launcher::first_party::Index =
        fs::read(&index_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let existing = index.mods.iter().find(|e| e.id == pkg.id).cloned();
    // A mod id stays with the repository that brought it; a new id only when asked for (`--allow-new yes`).
    match &existing {
        Some(e) if e.repo != repo => {
            return Err(format!(
                "{} names the mod '{}', which belongs to {} in the feed, not {repo}",
                hmod.display(),
                pkg.id,
                e.repo
            ));
        }
        None if flags.get("allow-new").map(String::as_str) != Some("yes") => {
            return Err(format!("'{}' is not in the feed yet: add it with --allow-new yes", pkg.id));
        }
        _ => {}
    }
    // Only now, with the entry allowed, anything is written.
    let icons_dir = mods_dir.join("icons");
    fs::create_dir_all(&icons_dir).map_err(|e| e.to_string())?;
    let (icon_rel, icon_sha) = match &pkg.icon {
        Some(png) => {
            let icon_path = icons_dir.join(format!("{}.png", pkg.id));
            fs::write(&icon_path, png).map_err(|e| e.to_string())?;
            (format!("mods/icons/{}.png", pkg.id), sha256_file(&icon_path)?)
        }
        None => (String::new(), String::new()),
    };
    let summary = flags
        .get("summary")
        .cloned()
        .or_else(|| existing.as_ref().map(|e| e.summary.clone()).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| pkg.description.clone());
    let description = flags
        .get("description")
        .cloned()
        .or_else(|| existing.as_ref().map(|e| e.description.clone()).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| pkg.description.clone());
    let changelog = flags
        .get("changelog")
        .cloned()
        .or_else(|| existing.as_ref().filter(|e| e.version == pkg.version).map(|e| e.changelog.clone()))
        .unwrap_or_default();
    let categories = flags
        .get("categories")
        .map(|c| c.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect())
        .or_else(|| existing.as_ref().map(|e| e.categories.clone()).filter(|c| !c.is_empty()))
        .unwrap_or_else(|| vec!["utility".into()]);
    let published = flags
        .get("published")
        .cloned()
        .or_else(|| {
            existing
                .as_ref()
                .filter(|e| e.version == pkg.version)
                .map(|e| e.published.clone())
                .filter(|p| !p.is_empty())
        })
        .unwrap_or_default();
    let fallback_release = match flags.get("fallback-release").map(String::as_str) {
        Some("") | Some("none") => None,
        Some(t) => Some(t.to_owned()),
        None => existing.as_ref().filter(|e| e.version == pkg.version).and_then(|e| e.fallback_release.clone()),
    };
    let entry = mors_launcher::first_party::Entry {
        id: pkg.id.clone(),
        name: if pkg.name.is_empty() { pkg.id.clone() } else { pkg.name },
        version: pkg.version,
        repo: repo.to_owned(),
        tag: tag.to_owned(),
        file: file_meta.file,
        size: file_meta.size,
        sha256: file_meta.sha256,
        fallback_release,
        published,
        summary,
        description,
        changelog,
        authors: pkg.authors,
        license: pkg.license,
        credits: pkg.credits,
        homepage: pkg.homepage,
        issues: pkg.issues,
        icon: if icon_rel.is_empty() {
            existing.as_ref().map(|e| e.icon.clone()).unwrap_or_default()
        } else {
            icon_rel
        },
        icon_sha256: if icon_sha.is_empty() {
            existing.as_ref().map(|e| e.icon_sha256.clone()).unwrap_or_default()
        } else {
            icon_sha
        },
        categories,
        horizon: hmod_horizon_pin(&hmod).unwrap_or_default(),
    };
    if !entry.valid() {
        return Err(format!("constructed entry for {} failed validation", entry.id));
    }
    if let Some(slot) = index.mods.iter_mut().find(|e| e.id == entry.id) {
        *slot = entry;
    } else {
        index.mods.push(entry);
    }
    fs::write(&index_path, serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    sign_mods(&mods_dir)
}

fn file_ref(path: &Path) -> Result<FileRef, String> {
    Ok(FileRef {
        file: path.file_name().unwrap().to_string_lossy().into_owned(),
        size: fs::metadata(path).map_err(|e| e.to_string())?.len(),
        sha256: sha256_file(path)?,
    })
}

fn package(flags: &HashMap<String, String>) -> Result<(), String> {
    let versions = PathBuf::from(need(flags, "versions")?);
    let build = need(flags, "build")?;
    let base_name = need(flags, "base-name")?;
    let cli_app = PathBuf::from(need(flags, "cli-app")?);
    let cli_version = need(flags, "cli-version")?;
    let version = need(flags, "version")?;
    let out = PathBuf::from(need(flags, "out")?);
    let platform = manifest::platform();
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;

    // The build's record names its developer base and Horizon commit.
    let build_dir = versions.join(build);
    let record_path = build_dir.join("native-mods.json");
    let mut record: serde_json::Value =
        serde_json::from_slice(&fs::read(&record_path).map_err(|e| format!("{}: {e}", record_path.display()))?)
            .map_err(|e| e.to_string())?;
    let developer_base = record["base"].as_str().ok_or("native-mods.json names no base")?.to_owned();
    let horizon = record["horizon"].as_str().ok_or("native-mods.json names no horizon")?.to_owned();
    record["base"] = serde_json::Value::String(base_name.to_owned());
    let record = serde_json::to_vec(&record).map_err(|e| e.to_string())?;
    let base_dir = versions.join(&developer_base);
    for dir in [&build_dir, &base_dir] {
        if !dir.join(".installed").is_file() {
            return Err(format!("{} is not a complete installed version", dir.display()));
        }
    }

    let short = &horizon[..7.min(horizon.len())];
    let package = out.join(format!("mors-{version}-{short}-{platform}.tar.gz"));
    println!("packing {} …", package.display());
    archive::pack(
        &package,
        &[
            Folder { source: &base_dir, name: &format!("versions/{base_name}"), skip: LEAVE_OUT, replace: &[] },
            Folder {
                source: &build_dir,
                name: &format!("versions/{build}"),
                skip: LEAVE_OUT,
                replace: &[("native-mods.json", record)],
            },
        ],
    )?;

    let app_name = cli_app.file_name().ok_or("--cli-app has no name")?.to_string_lossy().into_owned();
    let cli_archive = out.join(format!("horizon-launcher-{cli_version}-{platform}.tar.gz"));
    println!("packing {} …", cli_archive.display());
    archive::pack(&cli_archive, &[Folder { source: &cli_app, name: &app_name, skip: &[], replace: &[] }])?;
    let program = if cfg!(target_os = "macos") {
        format!("{app_name}/Contents/MacOS/horizon-launcher")
    } else if cfg!(windows) {
        format!("{app_name}/horizon-launcher.exe")
    } else {
        format!("{app_name}/horizon-launcher")
    };

    // The launcher itself, when given: `--launcher-app` (Mors.app on macOS; elsewhere a folder
    // holding the program) and `--launcher-version`.
    let launcher = match (flags.get("launcher-app"), flags.get("launcher-version")) {
        (Some(app), Some(lv)) => {
            let packed = pack_launcher(Path::new(app), lv, &out, platform)?;
            // Beside the archive the launcher updates itself from: the installer for a first install.
            if platform.starts_with("macos") {
                make_dmg(Path::new(app), &out)?;
            }
            Some(packed)
        }
        _ => None,
    };
    let sdk = match (flags.get("sdk"), flags.get("developer"), flags.get("mixins")) {
        (Some(sdk), Some(developer), Some(mixins)) => {
            Some(pack_sdk(Path::new(sdk), Path::new(developer), Path::new(mixins), &horizon, &out, platform)?)
        }
        (None, None, None) => None,
        _ => return Err("--sdk, --developer and --mixins go together".into()),
    };
    let game = flags
        .get("game")
        .cloned()
        .or_else(|| {
            let lock = fs::read(base_dir.join("research-lock.json")).ok()?;
            serde_json::from_slice::<serde_json::Value>(&lock).ok()?["minecraft"]["version"].as_str().map(str::to_owned)
        })
        .unwrap_or_else(|| mors_launcher::content::DEFAULT_GAME.to_owned());
    let manifest = Manifest {
        format: manifest::FORMAT,
        version: version.to_owned(),
        game,
        horizon,
        platform: platform.to_owned(),
        base: base_name.to_owned(),
        build: build.to_owned(),
        package: file_ref(&package)?,
        cli: Cli { version: cli_version.to_owned(), archive: file_ref(&cli_archive)?, program },
        launcher,
        sdk,
        mods: bundled_mods(flags, &out)?,
        prebuilt: match flags.get("ready") {
            Some(dir) => ready_builds(Path::new(dir), &out)?,
            None => Vec::new(),
        },
    };
    let (manifest_path, signature_path) = write_signed(&manifest, &out, flags.get("no-sign").is_some())?;
    for path in [&package, &cli_archive, &manifest_path].into_iter().chain(signature_path.as_ref()) {
        println!("{}  {}", fs::metadata(path).map(|m| m.len()).unwrap_or(0), path.display());
    }
    Ok(())
}

/// `sdk-pack --sdk DIR --developer DIR --out DIR`: the mod tools archive alone (`package` makes it
/// too, with `--sdk` and `--developer`).
fn sdk_pack(flags: &HashMap<String, String>) -> Result<(), String> {
    let developer = PathBuf::from(need(flags, "developer")?);
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let record = fs::read(developer.join("developer.json")).map_err(|e| format!("developer.json: {e}"))?;
    let horizon = serde_json::from_slice::<serde_json::Value>(&record)
        .ok()
        .and_then(|v| v["revision"].as_str().map(str::to_owned))
        .ok_or("developer.json names no revision")?;
    let sdk = pack_sdk(
        Path::new(need(flags, "sdk")?),
        &developer,
        Path::new(need(flags, "mixins")?),
        &horizon,
        &out,
        manifest::platform(),
    )?;
    println!("{}  {}  {}", sdk.tag, sdk.revision, sdk.archive.file);
    Ok(())
}

/// `--mods FILE[:off],FILE[:off]...`: the native mods the release brings. Each `.hmod` is read for its id and version, copied into `out`
/// and listed in the manifest; `:off` is a mod that starts turned off.
fn bundled_mods(flags: &HashMap<String, String>, out: &Path) -> Result<Vec<manifest::BundledMod>, String> {
    let Some(list) = flags.get("mods") else { return Ok(Vec::new()) };
    let mut mods = Vec::new();
    for item in list.split(',').filter(|i| !i.is_empty()) {
        let (path, on) = match item.strip_suffix(":off") {
            Some(p) => (p, false),
            None => (item, true),
        };
        let path = Path::new(path);
        let p = mors_launcher::native::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !p.native {
            return Err(format!("{} is not a native mod", path.display()));
        }
        let name = path.file_name().ok_or("no file name")?;
        let to = out.join(name);
        if fs::canonicalize(path).ok() != fs::canonicalize(&to).ok() {
            fs::copy(path, &to).map_err(|e| e.to_string())?;
        }
        mods.push(manifest::BundledMod { id: p.id, version: p.version, on, archive: file_ref(&to)? });
    }
    Ok(mods)
}

/// `add-mods --manifest FILE --mods FILE[:off],... --out DIR`: puts the bundled mods into a release's manifest and signs it again.
fn add_mods(flags: &HashMap<String, String>) -> Result<(), String> {
    let given = PathBuf::from(need(flags, "manifest")?);
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut m: Manifest = serde_json::from_slice(&fs::read(&given).map_err(|e| format!("{}: {e}", given.display()))?)
        .map_err(|e| format!("the manifest does not read: {e}"))?;
    m.mods = bundled_mods(flags, &out)?;
    let (manifest_path, signature_path) = write_signed(&m, &out, flags.get("no-sign").is_some())?;
    for path in m.mods.iter().map(|b| out.join(&b.archive.file)).chain([manifest_path]).chain(signature_path) {
        println!("{}  {}", fs::metadata(&path).map(|m| m.len()).unwrap_or(0), path.display());
    }
    Ok(())
}

/// `--mods ID:VERSION:SHA256,...`: the mods a ready build holds, each as the `.hmod` it was compiled from.
fn prebuilt_mods(list: &str) -> Result<Vec<PrebuiltMod>, String> {
    let mods: Vec<PrebuiltMod> = list
        .split(',')
        .filter(|i| !i.is_empty())
        .map(|item| {
            let parts: Vec<&str> = item.split(':').collect();
            match parts[..] {
                [id, version, sha256] if sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()) => {
                    Ok(PrebuiltMod { id: id.into(), version: version.into(), sha256: sha256.to_lowercase() })
                }
                _ => Err(format!("--mods wants ID:VERSION:SHA256, not {item:?}")),
            }
        })
        .collect::<Result<_, _>>()?;
    if mods.is_empty() {
        return Err("--mods names no mod".into());
    }
    Ok(mods)
}

/// `prebuilt-pack`: the archive of a build with first-party mods in it, and its manifest row.
fn prebuilt_pack(flags: &HashMap<String, String>) -> Result<(), String> {
    let versions = PathBuf::from(need(flags, "versions")?);
    let (stock, build) = (need(flags, "stock")?, need(flags, "build")?);
    let version = need(flags, "version")?;
    let out = PathBuf::from(need(flags, "out")?);
    let entries = PathBuf::from(need(flags, "entries")?);
    let mut mods = prebuilt_mods(need(flags, "mods")?)?;
    mods.sort_by(|a, b| a.id.cmp(&b.id));
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    fs::create_dir_all(&entries).map_err(|e| e.to_string())?;
    let record: serde_json::Value = serde_json::from_slice(
        &fs::read(versions.join(build).join("native-mods.json")).map_err(|e| format!("native-mods.json: {e}"))?,
    )
    .map_err(|e| e.to_string())?;
    // Each mod is in the build, at the version its `.hmod` says.
    for m in &mods {
        let held = record["mods"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| r["id"] == m.id.as_str() && r["version"] == m.version.as_str());
        if !held {
            return Err(format!("the build {build} does not hold {} {}", m.id, m.version));
        }
    }
    let horizon = record["horizon"].as_str().ok_or("native-mods.json names no horizon")?;
    let short = &horizon[..7.min(horizon.len())];
    // The mods' versions and the start of the archive's checksum are in the name: a release gets new ready builds
    // later (a mod came out), and an archive a manifest still names is never overwritten. The libraries are not
    // reproducible, so the same mods built twice are two archives with two names.
    let named: Vec<String> = mods.iter().map(|m| format!("{}-{}", m.id, m.version)).collect();
    let stem = format!("mors-mods-{}-{version}-{short}-{}", named.join("+"), manifest::platform());
    let packed = out.join(format!("{stem}.tar.gz.partial"));
    mors_launcher::prebuilt::pack(&versions.join(stock), &versions.join(build), &packed)?;
    let digest = file_ref(&packed)?.sha256;
    let archive_path = out.join(format!("{stem}-{}.tar.gz", &digest[..8]));
    fs::rename(&packed, &archive_path).map_err(|e| e.to_string())?;
    let entry = PrebuiltBuild { mods, archive: file_ref(&archive_path)? };
    let entry_path = entries.join(format!("{}.entry.json", entry.archive.file.trim_end_matches(".tar.gz")));
    fs::write(&entry_path, serde_json::to_vec_pretty(&entry).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{}  {}", entry.archive.size, archive_path.display());
    Ok(())
}

/// The ready builds whose rows (`*.entry.json`) are in `dir`, their archives in `archives`, as the manifest lists
/// them, in a fixed order.
fn ready_builds(dir: &Path, archives: &Path) -> Result<Vec<PrebuiltBuild>, String> {
    let mut rows: Vec<PrebuiltBuild> = Vec::new();
    for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".entry.json") {
            continue;
        }
        let row: PrebuiltBuild = serde_json::from_slice(&fs::read(e.path()).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{name}: {e}"))?;
        // The archive the row names must be beside it, as the row says.
        let archive = archives.join(&row.archive.file);
        if file_ref(&archive)? != row.archive {
            return Err(format!("{name}: {} is not the file the row names", row.archive.file));
        }
        rows.push(row);
    }
    rows.sort_by(|a, b| a.archive.file.cmp(&b.archive.file));
    Ok(rows)
}

/// `add-prebuilt --manifest FILE --entries DIR --out DIR`: the ready builds put into a release's manifest, signed again.
fn add_prebuilt(flags: &HashMap<String, String>) -> Result<(), String> {
    let given = PathBuf::from(need(flags, "manifest")?);
    let entries = PathBuf::from(need(flags, "entries")?);
    let archives = PathBuf::from(need(flags, "archives")?);
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut m: Manifest = serde_json::from_slice(&fs::read(&given).map_err(|e| format!("{}: {e}", given.display()))?)
        .map_err(|e| format!("the manifest does not read: {e}"))?;
    m.prebuilt = ready_builds(&entries, &archives)?;
    let (manifest_path, signature_path) = write_signed(&m, &out, flags.get("no-sign").is_some())?;
    for path in [Some(&manifest_path), signature_path.as_ref()].into_iter().flatten() {
        println!("{}  {}", fs::metadata(path).map(|m| m.len()).unwrap_or(0), path.display());
    }
    Ok(())
}

/// `add-sdk --manifest FILE --sdk DIR --developer DIR --mixins DIR --out DIR`: puts the mod tools
/// into a release's manifest (as `add-launcher` does the launcher) and signs it again.
fn add_sdk(flags: &HashMap<String, String>) -> Result<(), String> {
    let given = PathBuf::from(need(flags, "manifest")?);
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut m: Manifest = serde_json::from_slice(&fs::read(&given).map_err(|e| format!("{}: {e}", given.display()))?)
        .map_err(|e| format!("the manifest does not read: {e}"))?;
    m.sdk = Some(pack_sdk(
        Path::new(need(flags, "sdk")?),
        Path::new(need(flags, "developer")?),
        Path::new(need(flags, "mixins")?),
        &m.horizon.clone(),
        &out,
        &m.platform.clone(),
    )?);
    let (manifest_path, signature_path) = write_signed(&m, &out, flags.get("no-sign").is_some())?;
    for path in [
        Some(&out.join(m.sdk.as_ref().map(|s| s.archive.file.clone()).unwrap_or_default())),
        Some(&manifest_path),
        signature_path.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        println!("{}  {}", fs::metadata(path).map(|m| m.len()).unwrap_or(0), path.display());
    }
    Ok(())
}

/// Packs the mod tools: the SDK folder (`--sdk`, the fork's prebuilt SDK for this computer) and the
/// developer base's provenance (`--developer`, its `versions/developer-<digest>` folder: only
/// `developer.json` and `developer-source.tar` go in, the game itself is in the main package).
fn pack_sdk(
    sdk: &Path,
    developer: &Path,
    mixins: &Path,
    horizon: &str,
    out: &Path,
    platform: &str,
) -> Result<manifest::SdkRef, String> {
    let tag = developer.file_name().ok_or("--developer has no name")?.to_string_lossy().into_owned();
    if !tag.starts_with("developer-") {
        return Err("--developer is not a developer-… version folder".into());
    }
    let record = fs::read(developer.join("developer.json")).map_err(|e| format!("developer.json: {e}"))?;
    let revision = serde_json::from_slice::<serde_json::Value>(&record)
        .ok()
        .and_then(|v| v["revision"].as_str().map(str::to_owned))
        .ok_or("developer.json names no revision")?;
    if revision != horizon {
        return Err(format!("the developer base is {revision}, the release {horizon}"));
    }
    if !sdk.join("horizon-prebuilt.json").is_file() {
        return Err("--sdk is not the fork's prebuilt SDK folder (no horizon-prebuilt.json)".into());
    }
    // The patched horizon-mixins tool (`native/tools/<pin>/patched-<hash>` of a launcher that built
    // Mors): the game's own source for it is gone, so a player's launcher cannot build it.
    let (pin, patched) = match (mixins.parent().and_then(Path::file_name), mixins.file_name()) {
        (Some(pin), Some(patched)) if patched.to_string_lossy().starts_with("patched-") => {
            (pin.to_string_lossy().into_owned(), patched.to_string_lossy().into_owned())
        }
        _ => return Err("--mixins is not a native/tools/<pin>/patched-<hash> folder".into()),
    };
    let tool = format!("bin/horizon-mixins{}", std::env::consts::EXE_SUFFIX);
    if !mixins.join(&tool).is_file() {
        return Err(format!("--mixins holds no {tool}"));
    }
    let tools_name = format!("tools/{pin}/{patched}");
    let stage = out.join(".developer-stage");
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    for name in ["developer.json", "developer-source.tar"] {
        fs::copy(developer.join(name), stage.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    let short = &horizon[..7.min(horizon.len())];
    let archive = out.join(format!("mors-sdk-{short}-{platform}.tar.gz"));
    println!("packing {} …", archive.display());
    archive::pack(
        &archive,
        &[
            Folder { source: sdk, name: "sdk", skip: &[], replace: &[] },
            Folder { source: &stage, name: "developer", skip: &[], replace: &[] },
            Folder { source: mixins, name: &tools_name, skip: &[".last-used"], replace: &[] },
        ],
    )?;
    let _ = fs::remove_dir_all(&stage);
    Ok(manifest::SdkRef { tag, revision, archive: file_ref(&archive)? })
}

/// Packs the launcher app (`Mors.app` on macOS; elsewhere a folder holding the program).
fn pack_launcher(app: &Path, lv: &str, out: &Path, platform: &str) -> Result<manifest::LauncherRef, String> {
    let name = app.file_name().ok_or("--launcher-app has no name")?.to_string_lossy().into_owned();
    let archive_path = out.join(format!("mors-launcher-{lv}-{platform}.tar.gz"));
    println!("packing {} …", archive_path.display());
    archive::pack(&archive_path, &[Folder { source: app, name: &name, skip: &[], replace: &[] }])?;
    let program = if platform.starts_with("macos") {
        name
    } else if platform.starts_with("windows") {
        format!("{name}/mors-launcher.exe")
    } else {
        format!("{name}/mors-launcher")
    };
    let in_app = if platform.starts_with("macos") {
        app.join("Contents/MacOS/mors-launcher")
    } else {
        app.with_file_name(&program)
    };
    if !in_app.is_file() {
        return Err(format!("{} is not there: not a {platform} launcher", in_app.display()));
    }
    Ok(manifest::LauncherRef { version: lv.to_owned(), archive: file_ref(&archive_path)?, program })
}

/// The macOS installer's name. It carries no version, so
/// `releases/latest/download/<this>` always gives the newest one.
const DMG: &str = "Mors-macOS-arm64.dmg";

/// `Mors-macOS-arm64.dmg`: Mors.app beside a link to Applications, in a window that says to drag
/// one onto the other (`packaging/macos`). Needs dmgbuild: `MORS_DMGBUILD`, else the one on PATH.
fn make_dmg(app: &Path, out: &Path) -> Result<PathBuf, String> {
    if !app.join("Contents/MacOS/mors-launcher").is_file() {
        return Err(format!("{} is not Mors.app", app.display()));
    }
    let packaging = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/macos");
    let dmg = out.join(DMG);
    let program = std::env::var_os("MORS_DMGBUILD").unwrap_or_else(|| "dmgbuild".into());
    println!("building {} …", dmg.display());
    let define = |name: &str, path: &Path| format!("{name}={}", path.display());
    let status = std::process::Command::new(&program)
        .arg("-s")
        .arg(packaging.join("settings.py"))
        .args(["-D", &define("app", app), "-D", &define("here", &packaging), "Mors"])
        .arg(&dmg)
        .status()
        .map_err(|e| format!(
            "{}: {e}. Install it with `pip install -r launcher/packaging/macos/requirements.txt` in a venv and point MORS_DMGBUILD at its dmgbuild",
            program.to_string_lossy()
        ))?;
    if !status.success() || !dmg.is_file() {
        return Err("dmgbuild did not make the disk image".into());
    }
    Ok(dmg)
}

/// `dmg`: only the installer, from a Mors.app.
fn dmg(flags: &HashMap<String, String>) -> Result<(), String> {
    let app = PathBuf::from(need(flags, "launcher-app")?);
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let dmg = make_dmg(&app, &out)?;
    println!("{}  {}", fs::metadata(&dmg).map(|m| m.len()).unwrap_or(0), dmg.display());
    Ok(())
}

/// Writes the manifest and (unless `unsigned`, a trial) its signature, checked as the launcher
/// will check it.
fn write_signed(manifest: &Manifest, out: &Path, unsigned: bool) -> Result<(PathBuf, Option<PathBuf>), String> {
    let platform = manifest.platform.as_str();
    let version = manifest.version.as_str();
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?;
    let manifest_path = out.join(manifest::name(platform));
    fs::write(&manifest_path, &bytes).map_err(|e| e.to_string())?;
    if unsigned {
        println!("not signed: {}", manifest_path.display());
        return Ok((manifest_path, None));
    }
    // The secret key: MORS_SIGN_KEY (CI's secret) or the key file.
    let secret = match std::env::var("MORS_SIGN_KEY") {
        Ok(key) if !key.trim().is_empty() => key,
        _ => fs::read_to_string(secret_path()).map_err(|e| format!("{}: {e}", secret_path().display()))?,
    };
    let sk = minisign::SecretKeyBox::from_string(&secret)
        .and_then(|b| b.into_secret_key(Some(password()?)))
        .map_err(|e| e.to_string())?;
    let signature = minisign::sign(None, &sk, Cursor::new(&bytes), Some(&format!("mors {version} {platform}")), None)
        .map_err(|e| e.to_string())?;
    let signature_path = out.join(format!("{}.minisig", manifest::name(platform)));
    fs::write(&signature_path, signature.to_string()).map_err(|e| e.to_string())?;
    manifest::verify(&bytes, &signature.to_string(), &public_key())?;
    Ok((manifest_path, Some(signature_path)))
}

/// `verify`: a downloaded release as the launcher sees it.
fn verify(dir: &Path) -> Result<(), String> {
    let assets: Option<serde_json::Value> = match fs::read(dir.join("assets.json")) {
        Ok(bytes) => Some(serde_json::from_slice(&bytes).map_err(|e| format!("assets.json: {e}"))?),
        Err(_) => None,
    };
    let mut seen = 0;
    for platform in ["macos-arm64", "windows-x64", "linux-x64"] {
        let path = dir.join(manifest::name(platform));
        let Ok(bytes) = fs::read(&path) else {
            println!("{platform}: no manifest");
            continue;
        };
        let signature = fs::read_to_string(dir.join(format!("{}.minisig", manifest::name(platform))))
            .map_err(|e| format!("{platform}: the signature: {e}"))?;
        let m = manifest::verify(&bytes, &signature, &public_key()).map_err(|e| format!("{platform}: {e}"))?;
        if m.platform != platform {
            return Err(format!("{platform}: the manifest is for {}", m.platform));
        }
        println!(
            "{platform}: signed, Mors {} ({}), Horizon's program {}, launcher {}",
            m.version,
            m.build,
            m.cli.version,
            m.launcher.as_ref().map_or("not named", |l| l.version.as_str())
        );
        let files = [
            Some(&m.package),
            Some(&m.cli.archive),
            m.launcher.as_ref().map(|l| &l.archive),
            m.sdk.as_ref().map(|s| &s.archive),
        ];
        for file in files.into_iter().flatten().chain(m.prebuilt.iter().map(|p| &p.archive)) {
            let Some(assets) = &assets else { continue };
            let asset = assets["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|a| a["name"] == file.file.as_str())
                .ok_or_else(|| format!("{platform}: {} is not on the release", file.file))?;
            if asset["size"].as_u64() != Some(file.size)
                || asset["digest"] != format!("sha256:{}", file.sha256).as_str()
            {
                return Err(format!("{platform}: {} on the release is not the file the manifest names", file.file));
            }
            println!("  {} matches", file.file);
        }
        seen += 1;
    }
    if seen == 0 {
        return Err(format!("no manifest in {}", dir.display()));
    }
    Ok(())
}

/// `sign`: the signature of a manifest made unsigned, so the key stays where the release job is.
fn sign_manifest(flags: &HashMap<String, String>) -> Result<(), String> {
    let given = PathBuf::from(need(flags, "manifest")?);
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_slice(&fs::read(&given).map_err(|e| format!("{}: {e}", given.display()))?)
        .map_err(|e| format!("the manifest does not read: {e}"))?;
    // Only the manifest asked for: its platform and version must be the ones named.
    let (platform, version) = (need(flags, "platform")?, need(flags, "version")?);
    if m.platform != platform || m.version != version {
        return Err(format!(
            "the manifest is Mors {} for {}, not {version} for {platform}: not signed",
            m.version, m.platform
        ));
    }
    let (path, signature) = write_signed(&m, &out, false)?;
    println!("{}  {}", path.display(), signature.map_or(String::new(), |s| s.display().to_string()));
    Ok(())
}

/// `add-launcher`: names a launcher in a release's manifest that is already out.
fn add_launcher(flags: &HashMap<String, String>) -> Result<(), String> {
    let given = PathBuf::from(need(flags, "manifest")?);
    let app = PathBuf::from(need(flags, "launcher-app")?);
    let lv = need(flags, "launcher-version")?;
    let out = PathBuf::from(need(flags, "out")?);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut m: Manifest = serde_json::from_slice(&fs::read(&given).map_err(|e| format!("{}: {e}", given.display()))?)
        .map_err(|e| format!("the manifest does not read: {e}"))?;
    m.launcher = Some(pack_launcher(&app, lv, &out, &m.platform.clone())?);
    // Only a Mac makes disk images: elsewhere the installer comes from where the app was built.
    let dmg =
        (cfg!(target_os = "macos") && m.platform.starts_with("macos")).then(|| make_dmg(&app, &out)).transpose()?;
    let (manifest_path, signature_path) = write_signed(&m, &out, false)?;
    for path in [
        Some(&out.join(format!("mors-launcher-{lv}-{}.tar.gz", m.platform))),
        dmg.as_ref(),
        Some(&manifest_path),
        signature_path.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        println!("{}  {}", fs::metadata(path).map(|m| m.len()).unwrap_or(0), path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rehearsal's one-time key signs what its own public key accepts, and Mors' real key refuses.
    #[test]
    fn rehearsal_key_signs_and_only_it_verifies() {
        let password = random_password().unwrap();
        assert_eq!(password.len(), 48);
        let (secret, public) = make_keypair(password.clone()).unwrap();
        let sk = minisign::SecretKeyBox::from_string(&secret).unwrap().into_secret_key(Some(password)).unwrap();
        let bytes = b"a manifest";
        let signature = minisign::sign(None, &sk, Cursor::new(&bytes[..]), None, None).unwrap().to_string();
        assert!(manifest::signed(bytes, &signature, &public).is_ok());
        assert!(manifest::signed(bytes, &signature, manifest::PUBLIC_KEY).is_err());
    }
}
