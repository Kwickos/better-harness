//! Updates of the app itself, from the GitHub releases of Kwickos/better-harness.
//!
//! The package, its signature and `latest.json` are the ones the web version reads, so both
//! follow the same releases. A new version downloads in the background; it takes the app's
//! place on a click, or when the app quits.
//!
//! Only the package is signed, not `latest.json`: the version is therefore read again inside the
//! package, and an older one is refused whatever the manifest says.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::engine::hub::Hub;
use crate::engine::i18n::tr;

const LATEST: &str = "https://github.com/Kwickos/better-harness/releases/latest/download/latest.json";
const RELEASES: &str = "https://api.github.com/repos/Kwickos/better-harness/releases?per_page=30";
/// Same key as the web version: its private half never leaves the Mac that publishes.
const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IENFNDIxQjJDNzUzODA3MzcKUldRM0J6aDFMQnRDenZQQk5yWGhOeWR4R0tkcU9RUm96QTd1bCtvenFQY0tJV1haK0I0aVJSM2MK";
/// Test builds (another identifier) never replace themselves with a release.
const BUNDLE_ID: &str = "dev.betterharness.desktop";

/// Shortly after launch, so startup is not slowed down.
const FIRST_CHECK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Downloading { version: String },
    Ready { version: String },
    Error { message: String },
}

/// A verified version, unpacked and waiting to take the app's place.
struct Staged {
    version: Version,
    app: PathBuf,
}

pub struct Updates {
    hub: Arc<Hub>,
    /// The `.app` that runs, when it is a release.
    bundle: Option<PathBuf>,
    cache: PathBuf,
    state: Mutex<UpdateState>,
    staged: Mutex<Option<Staged>>,
    /// The user asked for the update now: the app opens again after it.
    again: AtomicBool,
    /// One check at a time (automatic check and the Settings button).
    running: tokio::sync::Mutex<()>,
}

pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the version of the crate")
}

impl Updates {
    pub fn new(hub: Arc<Hub>, cache: PathBuf) -> Self {
        let bundle = std::env::current_exe().ok().and_then(|exe| bundle_of(&exe)).filter(|app| identifier(app).as_deref() == Some(BUNDLE_ID));
        Self { hub, bundle, cache, state: Mutex::default(), staged: Mutex::default(), again: AtomicBool::new(false), running: tokio::sync::Mutex::new(()) }
    }

    /// False for a test build, which has nothing to replace.
    pub fn enabled(&self) -> bool {
        self.bundle.is_some()
    }

    fn set(&self, state: UpdateState) {
        *self.state.lock().unwrap() = state.clone();
        self.hub.emit(crate::engine::events::UiEvent::Update { state });
    }

    /// Looks for a newer version and downloads it.
    pub async fn check(&self) {
        let Some(bundle) = &self.bundle else { return };
        let Ok(_guard) = self.running.try_lock() else { return };
        self.set(UpdateState::Checking);
        let state = self.fetch(bundle).await.unwrap_or_else(|message| UpdateState::Error { message });
        self.set(state);
    }

    async fn fetch(&self, bundle: &Path) -> Result<UpdateState, String> {
        let beta = self.hub.settings.lock().unwrap().update_channel == "beta";
        let ready = self.staged.lock().unwrap().as_ref().map(|s| s.version.clone());
        let manifest: Manifest = read_json(&manifest_url(beta).await?).await?;
        let version = Version::parse(&manifest.version).map_err(|e| e.to_string())?;
        if version <= current() || ready.as_ref().is_some_and(|r| *r >= version) {
            return Ok(ready.map_or(UpdateState::UpToDate, |v| UpdateState::Ready { version: v.to_string() }));
        }
        replaceable(bundle)?;
        let package = manifest.platforms.get(PLATFORM).ok_or(tr("This release has nothing for this Mac.", "Cette version n'a rien pour ce Mac."))?;
        self.set(UpdateState::Downloading { version: version.to_string() });
        let staged = self.stage(package).await?;
        let shown = staged.version.to_string();
        *self.staged.lock().unwrap() = Some(staged);
        Ok(UpdateState::Ready { version: shown })
    }

    async fn stage(&self, package: &Package) -> Result<Staged, String> {
        let dir = self.cache.join("update");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let archive = dir.join("app.tar.gz");
        download(&package.url, &archive).await?;
        let (file, signature) = (archive.clone(), package.signature.clone());
        crate::engine::rt::spawn_blocking(move || verify(&std::fs::read(file).map_err(|e| e.to_string())?, &signature, PUBLIC_KEY)).await.map_err(|e| e.to_string())??;
        let out = dir.join("app");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        run(Command::new("/usr/bin/tar").arg("-xzf").arg(&archive).arg("-C").arg(&out)).await?;
        let _ = std::fs::remove_file(&archive);
        let (version, app) = inspect(&out)?;
        Ok(Staged { version, app })
    }

    /// What was downloaded for the other channel is dropped: leaving beta never installs a beta.
    pub async fn switch_channel(&self) {
        {
            // A check in progress ends on the old channel first.
            let _wait = self.running.lock().await;
            self.staged.lock().unwrap().take();
        }
        self.check().await;
    }

    /// Puts the downloaded version in the app's place. False if there was none.
    fn install(&self) -> Result<bool, String> {
        let (Some(bundle), Some(staged)) = (&self.bundle, self.staged.lock().unwrap().take()) else { return Ok(false) };
        swap(&staged.app, bundle)?;
        let _ = std::fs::remove_dir_all(self.cache.join("update"));
        Ok(true)
    }

    pub fn restart_after(&self) {
        self.again.store(true, Ordering::Relaxed);
    }

    /// Last thing before the app is gone: the new version takes its place.
    pub fn finish(&self) {
        if let Err(e) = self.install() {
            eprintln!("update: {e}");
        }
        if self.again.load(Ordering::Relaxed) {
            self.reopen();
        }
    }

    /// Opens the app again once this process is gone.
    fn reopen(&self) {
        use std::os::unix::process::CommandExt;
        let Some(bundle) = &self.bundle else { return };
        let _ = std::process::Command::new("/bin/sh")
            .args(["-c", r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$2""#, "sh"])
            .arg(std::process::id().to_string())
            .arg(bundle)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
    }
}

/// Checks at launch, then every 6 hours.
pub async fn watch(updates: Arc<Updates>) {
    if !updates.enabled() {
        return;
    }
    tokio::time::sleep(FIRST_CHECK).await;
    loop {
        updates.check().await;
        tokio::time::sleep(EVERY).await;
    }
}

// ---------- the release ----------

#[cfg(target_arch = "aarch64")]
const PLATFORM: &str = "darwin-aarch64";
#[cfg(not(target_arch = "aarch64"))]
const PLATFORM: &str = "darwin-x86_64";

#[derive(Deserialize)]
struct Manifest {
    version: String,
    platforms: std::collections::HashMap<String, Package>,
}

#[derive(Deserialize)]
struct Package {
    signature: String,
    url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

async fn manifest_url(beta: bool) -> Result<String, String> {
    // Rehearsals read a manifest served locally. A package still has to carry our signature.
    #[cfg(feature = "driver")]
    if let Ok(url) = std::env::var("BH_UPDATE_URL") {
        return Ok(url);
    }
    if !beta {
        return Ok(LATEST.into());
    }
    // GitHub has no link to the newest pre-release: the highest version of the list is taken.
    newest_manifest(read_json(RELEASES).await?).ok_or_else(|| tr("No release found on GitHub.", "Aucune version trouvée sur GitHub.").into())
}

fn newest_manifest(releases: Vec<Release>) -> Option<String> {
    releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.trim_start_matches('v')).ok()?;
            let manifest = r.assets.into_iter().find(|a| a.name == "latest.json")?;
            Some((version, manifest.browser_download_url))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, url)| url)
}

/// The system's own curl: no TLS stack to carry around for one request every six hours.
fn curl(seconds: u32) -> Command {
    let mut c = Command::new("/usr/bin/curl");
    // `-q` first: the user's ~/.curlrc stays out of it.
    c.args(["-q", "-fsSL", "-A", "better-harness", "--connect-timeout", "20", "--max-time", &seconds.to_string()]);
    #[cfg(not(feature = "driver"))]
    c.args(["--proto", "=https"]);
    c
}

async fn read_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    let bytes = run(curl(30).arg("--").arg(url)).await?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

async fn download(url: &str, to: &Path) -> Result<(), String> {
    run(curl(600).arg("-o").arg(to).arg("--").arg(url)).await.map(drop)
}

async fn run(cmd: &mut Command) -> Result<Vec<u8>, String> {
    let out = cmd.stdin(Stdio::null()).kill_on_drop(true).output().await.map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if why.is_empty() { out.status.to_string() } else { why })
}

// ---------- the package ----------

/// Key and signature are minisign files in base64, as `tauri signer` writes them.
fn verify(bytes: &[u8], signature: &str, key: &str) -> Result<(), String> {
    let bad = || tr("The signature of the update is not valid: nothing was installed.", "La signature de la mise à jour n'est pas valide : rien n'a été installé.").to_string();
    let text = |b64: &str| base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok().and_then(|b| String::from_utf8(b).ok()).ok_or_else(bad);
    let key = minisign_verify::PublicKey::decode(&text(key)?).map_err(|_| bad())?;
    let signature = minisign_verify::Signature::decode(&text(signature)?).map_err(|_| bad())?;
    key.verify(bytes, &signature, true).map_err(|_| bad())
}

/// The one app of the unpacked archive, if it is ours and newer than this one.
fn inspect(dir: &Path) -> Result<(Version, PathBuf), String> {
    let app = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "app"));
    let app = app.ok_or(tr("The update holds no app.", "La mise à jour ne contient pas d'app."))?;
    let version = plist_value(&app, "CFBundleShortVersionString").and_then(|v| Version::parse(&v).ok());
    match version {
        Some(v) if v > current() && identifier(&app).as_deref() == Some(BUNDLE_ID) => Ok((v, app)),
        _ => Err(tr("The update is not a newer Better Harness.", "La mise à jour n'est pas une version plus récente de Better Harness.").into()),
    }
}

fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let app = exe.parent()?.parent()?.parent()?;
    app.extension().is_some_and(|e| e == "app").then(|| app.to_path_buf())
}

fn identifier(app: &Path) -> Option<String> {
    plist_value(app, "CFBundleIdentifier")
}

fn plist_value(app: &Path, key: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/plutil").args(["-extract", key, "raw", "-o", "-"]).arg(app.join("Contents/Info.plist")).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Said before a download that could not be installed.
fn replaceable(bundle: &Path) -> Result<(), String> {
    // Opened from the disk image or the Downloads folder, macOS runs a read-only copy.
    if bundle.starts_with("/Volumes") || bundle.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(tr("Move Better Harness to the Applications folder to receive updates.", "Déplace Better Harness dans le dossier Applications pour recevoir les mises à jour.").into());
    }
    let folder = bundle.parent().and_then(|p| std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).ok());
    // SAFETY: `folder` is a valid C string for the whole call.
    if folder.is_some_and(|f| unsafe { libc::access(f.as_ptr(), libc::W_OK) } == 0) {
        return Ok(());
    }
    Err(tr("This account can't replace the app: download the new version from GitHub.", "Ce compte ne peut pas remplacer l'app : télécharge la nouvelle version sur GitHub.").into())
}

/// The new app is copied next to the old one first, so that the exchange is two renames:
/// a failure at any point leaves an app that opens.
fn swap(new: &Path, bundle: &Path) -> Result<(), String> {
    let folder = bundle.parent().ok_or("no folder")?;
    let (incoming, outgoing) = (folder.join(".better-harness-new.app"), folder.join(".better-harness-old.app"));
    let clear = |p: &Path| if p.exists() { std::fs::remove_dir_all(p).map_err(|e| e.to_string()) } else { Ok(()) };
    clear(&incoming)?;
    clear(&outgoing)?;
    let copied = std::process::Command::new("/usr/bin/ditto").arg(new).arg(&incoming).status().map_err(|e| e.to_string())?;
    if !copied.success() {
        let _ = clear(&incoming);
        return Err(tr("The new version could not be copied.", "La nouvelle version n'a pas pu être copiée.").into());
    }
    std::fs::rename(bundle, &outgoing).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&incoming, bundle) {
        let _ = std::fs::rename(&outgoing, bundle);
        let _ = clear(&incoming);
        return Err(e.to_string());
    }
    let _ = clear(&outgoing);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool, manifest: bool) -> Release {
        let mut assets = vec![Asset { name: "Better-Harness.dmg".into(), browser_download_url: format!("{tag}/dmg") }];
        if manifest {
            assets.push(Asset { name: "latest.json".into(), browser_download_url: format!("{tag}/latest.json") });
        }
        Release { tag_name: tag.into(), draft, assets }
    }

    #[test]
    fn beta_takes_the_highest_version() {
        assert_eq!(newest_manifest(vec![release("v0.2.0-beta.2", false, true), release("v0.2.0", false, true), release("v0.1.0", false, true)]).as_deref(), Some("v0.2.0/latest.json"));
        assert_eq!(newest_manifest(vec![release("v0.3.0-beta.9", false, true), release("v0.3.0-beta.10", false, true)]).as_deref(), Some("v0.3.0-beta.10/latest.json"));
        // Drafts, releases without a manifest and odd tags are skipped.
        assert_eq!(newest_manifest(vec![release("v0.4.0", true, true), release("v0.3.0", false, false), release("nightly", false, true), release("v0.2.0", false, true)]).as_deref(), Some("v0.2.0/latest.json"));
        assert_eq!(newest_manifest(vec![]), None);
    }

    #[test]
    fn only_our_signature_opens_a_package() {
        // From the documentation of minisign: a key, and its signature of "test".
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        let key = b64("untrusted comment: k\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3");
        let signature = b64("untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1556193335\tfile:test\ny/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==");
        assert_eq!(verify(b"test", &signature, &key), Ok(()));
        assert!(verify(b"tesT", &signature, &key).is_err());
        assert!(verify(b"test", &signature, PUBLIC_KEY).is_err());
        assert!(verify(b"test", "garbage", &key).is_err());
    }

    fn app(dir: &Path, name: &str, id: &str, version: &str) -> PathBuf {
        let app = dir.join(name);
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), format!(r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"#)).unwrap();
        app
    }

    #[test]
    fn a_package_must_be_ours_and_newer() {
        let dir = std::env::temp_dir().join(format!("bh-update-{}", uuid::Uuid::new_v4()));
        let case = |name: &str, id: &str, version: &str| {
            app(&dir.join(name), "Better Harness.app", id, version);
            inspect(&dir.join(name)).is_ok()
        };
        assert!(case("newer", BUNDLE_ID, "99.0.0"));
        assert!(case("beta", BUNDLE_ID, "99.0.0-beta.1"));
        assert!(!case("same", BUNDLE_ID, env!("CARGO_PKG_VERSION")));
        assert!(!case("older", BUNDLE_ID, "0.0.1"));
        assert!(!case("other", "com.example.app", "99.0.0"));

        // The exchange leaves the new app alone in the folder.
        let home = dir.join("Applications");
        let here = app(&home, "Renamed.app", BUNDLE_ID, "0.1.0");
        swap(&dir.join("newer/Better Harness.app"), &here).unwrap();
        assert_eq!(plist_value(&here, "CFBundleShortVersionString").as_deref(), Some("99.0.0"));
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
