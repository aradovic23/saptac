use crate::{db, jobs, models};
use serde::Serialize;
use std::ffi::{c_char, CStr, CString};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();
static ACTIVE_JOB: Mutex<Option<Arc<jobs::JobControl>>> = Mutex::new(None);

extern "C" {
    fn saptac_native_show();
    fn saptac_native_receive(event: *const c_char, json: *const c_char);
}

pub fn open(app: &AppHandle) -> Result<(), String> {
    db::connect(app)?;
    APP.set(app.clone())
        .map_err(|_| "Saptac is already running.")?;
    show();
    Ok(())
}

pub fn show() {
    // Tauri calls setup and the macOS Reopen handler on the main thread.
    unsafe { saptac_native_show() };
}

pub fn send(event: &str, payload: impl Serialize) {
    if let (Ok(event), Ok(json)) = (CString::new(event), serde_json::to_vec(&payload)) {
        if let Ok(json) = CString::new(json) {
            // The Objective-C function copies both strings before dispatching.
            unsafe { saptac_native_receive(event.as_ptr(), json.as_ptr()) };
        }
    }
}

#[no_mangle]
extern "C" fn saptac_native_request(command: *const c_char, json: *const c_char) {
    let Some(app) = APP.get().cloned() else {
        return;
    };
    if command.is_null() || json.is_null() {
        return;
    }
    // The native controller supplies NUL-terminated strings for this call.
    let (command, json) = unsafe {
        (
            CStr::from_ptr(command).to_string_lossy().into_owned(),
            CStr::from_ptr(json).to_bytes().to_vec(),
        )
    };
    if command == "cancel" {
        if let Some(control) = ACTIVE_JOB.lock().unwrap().as_ref() {
            if !control.cancel() && !control.is_cancelled() {
                send("finishing", ());
            }
        }
        return;
    }
    if command == "create" {
        let mut active = ACTIVE_JOB.lock().unwrap();
        if active.is_some() {
            return;
        }
        let control = Arc::new(jobs::JobControl::default());
        *active = Some(Arc::clone(&control));
        tauri::async_runtime::spawn_blocking(move || {
            let result = serde_json::from_slice::<jobs::JobOptions>(&json)
                .map_err(|err| format!("Invalid subtitle settings: {err}"))
                .and_then(|options| {
                    control.check()?;
                    if models::whisper_model_path(&app, &options.model).is_err() {
                        models::install_engine(&app, Some(options.model.clone()), &control)?;
                    }
                    jobs::start_transcode(&app, options, &control)
                });
            let mut active = ACTIVE_JOB.lock().unwrap();
            *active = None;
            match result {
                Ok(job) => send("complete", job),
                Err(_) if control.is_cancelled() => send("cancelled", ()),
                Err(error) => send("error", error),
            }
        });
        return;
    }
    tauri::async_runtime::spawn_blocking(move || match command.as_str() {
        "history" => match jobs::list_jobs(&app) {
            Ok(jobs) => send("history", jobs),
            Err(error) => send("history_error", error),
        },
        "preview" => {
            let result = serde_json::from_slice::<i64>(&json)
                .map_err(|err| format!("Invalid job ID: {err}"))
                .and_then(|id| jobs::preview_job(&app, id));
            match result {
                Ok(preview) => send("preview", preview),
                Err(error) => send("preview_error", error),
            }
        }
        _ => {}
    });
}
