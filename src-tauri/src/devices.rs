//! Watches the audio devices while someone cares: the device lists on screen stay current, and a
//! listening session moves to another device when its own disappears (and back when it returns).

use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::{
    audio::capture::{self, AudioDevices},
    overlay::{ONBOARDING_LABEL, SETTINGS_LABEL},
    session,
};

pub const EVT_DEVICES: &str = "audio://devices";
const INTERVAL: Duration = Duration::from_secs(2);

pub fn watch(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("audio-devices".into()).spawn(move || {
        let mut last = AudioDevices::default();
        loop {
            std::thread::sleep(INTERVAL);
            let listening = session::is_listening(&app);
            let shown = [SETTINGS_LABEL, ONBOARDING_LABEL].iter().any(|l| app.get_webview_window(l).is_some());
            if !listening && !shown {
                continue;
            }
            let devices = match capture::list_devices() {
                Ok(d) => d,
                Err(e) => {
                    log::debug!("audio devices: {e}");
                    continue;
                }
            };
            if devices != last {
                // The first list is the one the windows have just read themselves.
                if last != AudioDevices::default() {
                    let _ = app.emit(EVT_DEVICES, &devices);
                }
                last = devices.clone();
            }
            if listening {
                session::follow_devices(&app, &devices);
            }
        }
    });
    if let Err(e) = spawned {
        log::error!("cannot watch audio devices: {e}");
    }
}
