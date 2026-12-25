//! One-touch updates from Solara's own releases (`arpeggi5150/Solara-Releases`).
//!
//! The menu bar carries an Update button on the right, beside the mode toggle. At start (desktop
//! app only) and on a click it asks GitHub which release is the newest, without the API: the
//! `releases/latest` redirect names the tag. When that release is newer than this copy:
//!
//! - and it carries the delta update from this exact version (`delta.json`, checked against its
//!   published `delta.json.sha256`, for this app and platform), one click downloads only what
//!   changed and hands over to `solara-updater.exe` ([`crate::delta_update`]);
//! - otherwise (versions skipped, or a copy the delta does not fit) one click opens the release
//!   page with the full installer.
//!
//! A check runs on a worker thread, never on the UI thread; its answer arrives through a channel.
//! The craft-update machinery in [`crate::updates_ui`] stays as it was, off: it reads the upstream
//! suite's releases, not Solara's.

use crate::SoundApp;

/// Solara's public download repository: releases are only ever read from here.
pub const RELEASES_REPO: &str = "arpeggi5150/Solara-Releases";

/// This copy's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the newest release offers this copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The newer version, without the leading `v`.
    pub version: String,
    /// The release page (the full installer is there).
    pub page: String,
    /// The delta from this exact version: `delta.json`'s URL and its published SHA-256.
    pub delta: Option<(String, String)>,
}

/// Where the check stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Not checked yet.
    #[default]
    Idle,
    Checking,
    /// This copy is the newest release (or newer).
    UpToDate,
    Available(Found),
    Failed(String),
}

/// The check itself, swappable in tests. Runs on a worker thread.
pub type Source = std::sync::Arc<dyn Fn() -> State + Send + Sync>;

#[derive(Default)]
pub(crate) struct Runtime {
    state: State,
    rx: Option<std::sync::mpsc::Receiver<State>>,
    /// The desktop app checks once at start; tests and the web build leave it off.
    check_at_start: bool,
    started: bool,
    /// The last update attempt's error, shown under the button until the next click.
    note: Option<String>,
    source: Option<Source>,
}

impl SoundApp {
    /// Whether the app asks Solara-Releases for a newer version once at start.
    pub fn set_release_check_at_start(&mut self, on: bool) {
        self.feed_rt.check_at_start = on;
    }

    /// Use `source` instead of asking GitHub (tests).
    #[cfg(test)]
    pub(crate) fn set_release_source(&mut self, source: Source) {
        self.feed_rt.source = Some(source);
    }
}

/// Where the check stands now (control channel, tests).
pub(crate) fn state(app: &SoundApp) -> &State {
    &app.feed_rt.state
}

/// `app.release_check.status`: where the check stands, for the control channel.
pub(crate) fn status(app: &SoundApp) -> serde_json::Value {
    use serde_json::json;
    let mut v = match state(app) {
        State::Idle => json!({"state": "idle"}),
        State::Checking => json!({"state": "checking"}),
        State::UpToDate => json!({"state": "up_to_date"}),
        State::Available(f) => {
            json!({"state": "available", "to_version": f.version, "page": f.page, "delta": f.delta.as_ref().map(|(m, s)| json!({"manifest": m, "sha256": s}))})
        }
        State::Failed(e) => json!({"state": "failed", "error": e}),
    };
    v["version"] = json!(VERSION);
    v["source"] = json!(RELEASES_REPO);
    v["button"] = json!(label(state(app)).0);
    if let Some(n) = &app.feed_rt.note {
        v["note"] = json!(n);
    }
    v
}

/// `major.minor.patch` (a pre-release or build suffix is ignored), or `None`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

/// Whether `candidate` is a newer version than `current`. An unreadable version is never newer.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The version a `releases/latest` redirect names (`…/releases/tag/v0.1.2` → `0.1.2`), only for
/// [`RELEASES_REPO`].
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn version_from_location(location: &str) -> Option<String> {
    let prefix = format!("https://github.com/{RELEASES_REPO}/releases/tag/");
    let tag = location.strip_prefix(&prefix)?;
    let version = tag.strip_prefix('v')?;
    parse_version(version)?;
    if tag.contains(['/', '?', '#', '%']) {
        return None;
    }
    Some(version.to_string())
}

/// Start a check, unless one is running.
pub(crate) fn check(app: &mut SoundApp) {
    let rt = &mut app.feed_rt;
    if rt.rx.is_some() {
        return;
    }
    rt.started = true;
    rt.note = None;
    rt.state = State::Checking;
    let source = rt.source.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("release-check".into()).spawn(move || {
        let answer = match source {
            Some(s) => s(),
            None => ask_github(),
        };
        let _ = tx.send(answer);
    });
    match spawned {
        Ok(_) => rt.rx = Some(rx),
        Err(e) => rt.state = State::Failed(format!("couldn't start the check ({e})")),
    }
}

/// Each frame: the check at start, and a finished check's answer.
pub(crate) fn tick(app: &mut SoundApp, ctx: &egui::Context) {
    if app.feed_rt.check_at_start && !app.feed_rt.started {
        check(app);
    }
    let rt = &mut app.feed_rt;
    if let Some(rx) = &rt.rx {
        match rx.try_recv() {
            Ok(state) => {
                rt.state = state;
                rt.rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(250)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                rt.state = State::Failed("the check stopped without an answer".into());
                rt.rx = None;
            }
        }
    }
}

/// What a click on the Update button does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Click {
    Check,
    Delta { manifest: String, sha256: String },
    OpenPage(String),
    Nothing,
}

/// What a click does in this state. Pure.
pub(crate) fn click_action(state: &State) -> Click {
    match state {
        State::Checking => Click::Nothing,
        State::Available(f) => match &f.delta {
            Some((manifest, sha256)) => Click::Delta { manifest: manifest.clone(), sha256: sha256.clone() },
            None => Click::OpenPage(f.page.clone()),
        },
        State::Idle | State::UpToDate | State::Failed(_) => Click::Check,
    }
}

/// Do what a click on the Update button does.
pub(crate) fn click(app: &mut SoundApp, ctx: &egui::Context) {
    match click_action(&app.feed_rt.state) {
        Click::Check => check(app),
        Click::Delta { manifest, sha256 } => {
            if let Err(e) = app.run("app.delta_update", serde_json::json!({"manifest": manifest, "sha256": sha256})) {
                // The delta can't run here (unsaved work, or a copy without the updater): say why, and
                // offer the full installer on the next click.
                app.feed_rt.note = Some(e);
                if let State::Available(f) = &mut app.feed_rt.state {
                    f.delta = None;
                }
            }
        }
        Click::OpenPage(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
        Click::Nothing => {}
    }
}

/// The button's label and tooltip in this state. Pure.
pub(crate) fn label(state: &State) -> (String, String) {
    match state {
        State::Idle => ("Check for updates".into(), format!("Solara {VERSION}. Click to look for a newer version.")),
        State::Checking => ("Checking…".into(), "Looking for a newer version of Solara.".into()),
        State::UpToDate => ("Up to date".into(), format!("Solara {VERSION} is the newest version. Click to check again.")),
        State::Available(f) if f.delta.is_some() => {
            (format!("Update to {}", f.version), format!("Solara {} is out. One click downloads only what changed, then Solara restarts.", f.version))
        }
        State::Available(f) => (format!("Get {}", f.version), format!("Solara {} is out. Click to open its download page.", f.version)),
        State::Failed(e) => ("Check for updates".into(), format!("The last check failed: {e}. Click to try again.")),
    }
}

/// The Update button, on the right of the menu bar.
pub(crate) fn menu_button(app: &mut SoundApp, ui: &mut egui::Ui) {
    let t = crate::theme::Tokens::current();
    let (text, tip) = label(&app.feed_rt.state);
    let tip = match &app.feed_rt.note {
        Some(n) => format!("{tip}\n\n{n}"),
        None => tip,
    };
    let available = matches!(app.feed_rt.state, State::Available(_));
    let rich = egui::RichText::new(text).size(12.0).color(if available { t.text } else { t.text_dim });
    let button = if available { egui::Button::new(rich.strong()).fill(t.accent) } else { egui::Button::new(rich).frame(false) };
    let enabled = !matches!(app.feed_rt.state, State::Checking);
    let resp = ui.add_enabled(enabled, button).on_hover_text(tip);
    if resp.clicked() {
        let ctx = ui.ctx().clone();
        click(app, &ctx);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn ask_github() -> State {
    match ask_github_inner() {
        Ok(s) => s,
        Err(e) => State::Failed(e),
    }
}

#[cfg(target_arch = "wasm32")]
fn ask_github() -> State {
    State::Failed("updates are not checked in the web browser".into())
}

#[cfg(not(target_arch = "wasm32"))]
fn ask_github_inner() -> Result<State, String> {
    let http = craft_update::Http::new(&format!("Solara/{VERSION}"))?;
    let location = http
        .redirect_target(&format!("https://github.com/{RELEASES_REPO}/releases/latest"))?
        .ok_or_else(|| "Solara has no releases yet".to_string())?;
    let version = version_from_location(&location).ok_or_else(|| format!("unexpected answer from GitHub ({location})"))?;
    if !is_newer(&version, VERSION) {
        return Ok(State::UpToDate);
    }
    let page = format!("https://github.com/{RELEASES_REPO}/releases/tag/v{version}");
    let base = format!("https://github.com/{RELEASES_REPO}/releases/download/v{version}/");
    let delta = delta_for(&http, &base, &version).unwrap_or_else(|e| {
        log::info!("release check: no delta for {VERSION} -> {version} ({e}); offering the installer");
        None
    });
    Ok(State::Available(Found { version, page, delta }))
}

/// The release's delta, when it starts from this exact version on this platform.
#[cfg(not(target_arch = "wasm32"))]
fn delta_for(http: &craft_update::Http, base: &str, version: &str) -> Result<Option<(String, String)>, String> {
    let Some(sum) = http.get_bytes(&format!("{base}delta.json.sha256"), 1024)? else { return Ok(None) };
    let sha256 = String::from_utf8_lossy(&sum).split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    let url = format!("{base}{}", soundcraft_delta::MANIFEST_NAME);
    let Some(bytes) = http.get_bytes(&url, 1 << 20)? else { return Ok(None) };
    let m = soundcraft_delta::Manifest::parse_verified(&bytes, &sha256)?;
    let fits = m.app == "solara" && m.from_version == VERSION && m.to_version == version && m.platform == soundcraft_delta::current_platform();
    Ok(fits.then_some((url, sha256)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use std::sync::Arc;

    #[test]
    fn versions_compare_by_number_and_ignore_suffixes() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("garbage", "0.1.0"));
        assert!(!is_newer("0.2", "0.1.0"));
        assert_eq!(parse_version("v0.2.3-rc.1"), Some((0, 2, 3)));
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn only_solara_release_tags_are_read_from_the_redirect() {
        let base = format!("https://github.com/{RELEASES_REPO}/releases/tag/");
        assert_eq!(version_from_location(&format!("{base}v0.1.2")).as_deref(), Some("0.1.2"));
        assert_eq!(version_from_location(&format!("{base}0.1.2")), None);
        assert_eq!(version_from_location(&format!("{base}v0.1.2/x")), None);
        assert_eq!(version_from_location("https://github.com/storytold/soundcraft/releases/tag/v9.0.0"), None);
    }

    #[test]
    fn a_click_checks_installs_the_delta_or_opens_the_page() {
        assert_eq!(click_action(&State::Idle), Click::Check);
        assert_eq!(click_action(&State::UpToDate), Click::Check);
        assert_eq!(click_action(&State::Failed("offline".into())), Click::Check);
        assert_eq!(click_action(&State::Checking), Click::Nothing);
        let with = Found { version: "9.0.0".into(), page: "p".into(), delta: Some(("m".into(), "s".into())) };
        assert_eq!(click_action(&State::Available(with)), Click::Delta { manifest: "m".into(), sha256: "s".into() });
        let without = Found { version: "9.0.0".into(), page: "p".into(), delta: None };
        assert_eq!(click_action(&State::Available(without.clone())), Click::OpenPage("p".into()));
        assert_eq!(label(&State::Available(without)).0, "Get 9.0.0");
    }

    #[test]
    fn the_check_at_start_runs_once_off_the_ui_thread_and_reports() {
        let mut app = SoundApp::new(soundcraft_engine::Engine::default(), None, Services::default());
        let found = Found { version: "9.0.0".into(), page: "p".into(), delta: None };
        let answer = State::Available(found.clone());
        app.set_release_source(Arc::new(move || answer.clone()));
        app.set_release_check_at_start(true);
        let ctx = egui::Context::default();
        tick(&mut app, &ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while matches!(state(&app), State::Checking) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            tick(&mut app, &ctx);
        }
        assert_eq!(state(&app), &State::Available(found));
        // Once only: later frames don't start another check.
        tick(&mut app, &ctx);
        assert!(app.feed_rt.rx.is_none());
        assert_eq!(label(state(&app)).0, "Get 9.0.0");
    }

    #[test]
    fn a_delta_that_cannot_run_falls_back_to_the_installer_page() {
        let mut app = SoundApp::new(soundcraft_engine::Engine::default(), None, Services::default());
        // No update folder in a test app, so app.delta_update refuses.
        app.feed_rt.state = State::Available(Found { version: "9.0.0".into(), page: "p".into(), delta: Some(("m".into(), "s".into())) });
        let ctx = egui::Context::default();
        click(&mut app, &ctx);
        assert!(app.feed_rt.note.is_some());
        assert_eq!(click_action(state(&app)), Click::OpenPage("p".into()));
    }
}
