mod db;
mod jobs;
mod models;
#[cfg(target_os = "macos")]
mod native;
mod paths;
mod progress;
mod safetensors;
mod srt;
mod transcriber;

#[cfg(target_os = "macos")]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            native::open(app.handle()).map_err(std::io::Error::other)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Saptac")
        .run(|_, event| {
            if let tauri::RunEvent::Reopen { .. } = event {
                native::show();
            }
        });
}

#[cfg(not(target_os = "macos"))]
pub fn run() {
    panic!("Saptac requires macOS");
}
