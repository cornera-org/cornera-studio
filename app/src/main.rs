//! The window around the service. Anything that is more than passing things on
//! belongs into `studio-service`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;
use studio_service::{Error, Reply, Service};
use tauri::ipc::Response;
use tauri::{Emitter, Manager, State};

/// Another data folder than the usual one, to try things out.
const DATA: &str = "CORNERA_STUDIO_DATA";

/// Requests may take a while, and several run at the same time.
#[tauri::command]
async fn call(service: State<'_, Arc<Service>>, request: String) -> Result<Response, Error> {
    let service = Arc::clone(&service);
    let work = move || service.call(&request);
    let reply = tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|it| Error::Request(it.to_string()))??;
    Ok(match reply {
        Reply::Json(text) => Response::new(text),
        Reply::Bytes(bytes) => Response::new(bytes),
    })
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let folder = match std::env::var_os(DATA) {
                Some(folder) => PathBuf::from(folder),
                None => app.path().app_data_dir()?,
            };
            let window = app.handle().clone();
            let service = Service::open(folder, move |event| {
                // Nobody listens while the window closes.
                let _ = window.emit("studio", event);
            })?;
            app.manage(service);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("a window");
}
