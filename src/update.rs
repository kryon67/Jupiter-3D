//! Looks for a newer release on GitHub and hands its download to the phone's browser.
use crate::theme::*;
use egui::*;
use std::sync::Mutex;

const LATEST: &str = "https://api.github.com/repos/kryon67/Jupiter-3D/releases/latest";

#[derive(Clone)]
enum State { Closed, Checking, Latest, New(String, String), Failed(String) }
static STATE: Mutex<State> = Mutex::new(State::Closed);

fn numbers(v: &str) -> Vec<u32> { v.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect() }

fn ask() -> Result<State, String> {
    let agent = ureq::AgentBuilder::new().user_agent("Jupiter3D").timeout(std::time::Duration::from_secs(20)).build();
    let text = match agent.get(LATEST).call() {
        Ok(r) => r.into_string().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(404, _)) => return Err("No public release found yet".into()),
        Err(_) => return Err("Couldn't reach GitHub. Check the internet connection".into()),
    };
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("GitHub sent no version")?;
    if numbers(tag) <= numbers(env!("CARGO_PKG_VERSION")) { return Ok(State::Latest); }
    let apk = if cfg!(target_os = "android") { v["assets"].as_array().and_then(|l| l.iter().find(|a| a["name"].as_str().is_some_and(|n| n == "Jupiter-3D.apk"))).and_then(|a| a["browser_download_url"].as_str()) } else { None };
    let url = if cfg!(target_os = "android") { apk.ok_or("The Android APK is not published yet")? } else { v["html_url"].as_str().ok_or("The release has no download")? };
    Ok(State::New(tag.to_string(), url.to_string()))
}

pub(crate) fn check(ctx: &Context) {
    *STATE.lock().unwrap() = State::Checking;
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let found = ask().unwrap_or_else(State::Failed);
        let mut s = STATE.lock().unwrap();
        // Closed while still looking: stay closed.
        if !matches!(*s, State::Closed) { *s = found; }
        drop(s);
        ctx.request_repaint();
    });
}

pub(crate) fn window(ctx: &Context) {
    let state = STATE.lock().unwrap().clone();
    if matches!(state, State::Closed) { return; }
    let mut open = true;
    Window::new(RichText::new("Update").font(bold(16.0))).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open).show(ctx, |ui| {
        ui.set_width(300.0);
        ui.label(format!("You have version {}", env!("CARGO_PKG_VERSION")));
        match &state {
            State::Checking => { ui.label(RichText::new("Checking...").color(DIM)); }
            State::Latest => { ui.label(RichText::new("That is the latest one.").color(DIM)); }
            State::Failed(e) => { ui.label(RichText::new(e).color(DIM)); }
            State::New(tag, url) => {
                ui.label(format!("{tag} is ready."));
                if primary(ui, "Download update").clicked() {
                    #[cfg(target_os = "android")]
                    crate::mobile::ask(format!("update:{url}"));
                    #[cfg(not(target_os = "android"))]
                    ctx.open_url(OpenUrl { url: url.clone(), new_tab: true });
                }
                ui.label(RichText::new(if cfg!(target_os = "android") { "Save your work first. Confirm installation when Android asks." } else { "Open the release to install the update." }).color(DIM));
            }
            State::Closed => {}
        }
    });
    if !open { *STATE.lock().unwrap() = State::Closed; }
}
