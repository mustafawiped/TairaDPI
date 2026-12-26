use language::{Language, Tray};
use taira_protocol::{Command, Settings, Snapshot};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::NewWindowResponse,
    Manager, Url, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_autostart::ManagerExt;

mod language;
#[cfg(windows)]
mod privilege;

fn allowed_navigation(url: &Url, development: bool) -> bool {
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || !matches!(url.path(), "/" | "/index.html")
    {
        return false;
    }
    let packaged =
        url.scheme() == "http" && url.host_str() == Some("tauri.localhost") && url.port().is_none();
    let development_server = development
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port() == Some(1420);
    packaged || development_server
}

fn authorize(window: &WebviewWindow) -> Result<(), String> {
    let trusted = window.label() == "main"
        && window
            .url()
            .is_ok_and(|url| allowed_navigation(&url, cfg!(dev)));
    if trusted {
        Ok(())
    } else {
        Err("This window may not use the TairaDPI commands.".into())
    }
}

async fn request(command: Command) -> Result<Snapshot, String> {
    #[cfg(windows)]
    {
        let response = taira_protocol::call(command).await?;
        if let Some(error) = response.error {
            return Err(error);
        }
        Ok(response.snapshot)
    }
    #[cfg(not(windows))]
    {
        let _ = command;
        Err("The DPI engine requires Windows 10/11 x64.".into())
    }
}

#[tauri::command]
async fn get_snapshot(window: WebviewWindow) -> Result<Snapshot, String> {
    authorize(&window)?;
    request(Command::Status).await
}
#[tauri::command]
async fn start_engine(window: WebviewWindow) -> Result<Snapshot, String> {
    authorize(&window)?;
    request(Command::Start).await
}
#[tauri::command]
async fn stop_engine(window: WebviewWindow) -> Result<Snapshot, String> {
    authorize(&window)?;
    request(Command::Stop).await
}
#[tauri::command]
async fn tune_engine(window: WebviewWindow) -> Result<Snapshot, String> {
    authorize(&window)?;
    request(Command::Tune).await
}
#[tauri::command]
async fn save_settings(window: WebviewWindow, settings: Settings) -> Result<Snapshot, String> {
    authorize(&window)?;
    request(Command::Configure(settings)).await
}
#[tauri::command]
async fn get_launch_at_login(app: tauri::AppHandle, window: WebviewWindow) -> Result<bool, String> {
    authorize(&window)?;
    app.autolaunch()
        .is_enabled()
        .map_err(|_| "The sign-in setting could not be read.".into())
}
#[tauri::command]
async fn set_launch_at_login(
    app: tauri::AppHandle,
    window: WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    authorize(&window)?;
    let manager = app.autolaunch();
    if enabled {
        manager.enable()
    } else {
        manager.disable()
    }
    .map_err(|_| "The sign-in setting could not be saved.")?;
    manager
        .is_enabled()
        .map_err(|_| "The sign-in setting could not be verified.".into())
}

#[tauri::command]
async fn get_language(app: tauri::AppHandle, window: WebviewWindow) -> Result<Language, String> {
    authorize(&window)?;
    Ok(Language::load(&app))
}
/// Renames the tray menu too, even when the choice cannot be stored.
#[tauri::command]
async fn set_language(
    app: tauri::AppHandle,
    window: WebviewWindow,
    language: Language,
) -> Result<(), String> {
    authorize(&window)?;
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.translate(language);
    }
    language.save(&app)
}

pub fn run() {
    // The WebView is deliberately never hosted in an administrator process.
    // Only the separately installed packet service needs elevated privileges.
    #[cfg(windows)]
    if let Err(message) = privilege::require_standard_user() {
        privilege::show_startup_error(message(Language::of_windows().texts()));
        return;
    }

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show(app);
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--background"])
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            start_engine,
            stop_engine,
            tune_engine,
            save_settings,
            get_launch_at_login,
            set_launch_at_login,
            get_language,
            set_language
        ])
        .setup(|app| {
            let background = std::env::args().any(|argument| argument == "--background");
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .ok_or("The main window is not configured")?;
            WebviewWindowBuilder::from_config(app, config)?
                .visible(!background)
                .incognito(true)
                .general_autofill_enabled(false)
                .devtools(cfg!(dev))
                .on_navigation(|url| allowed_navigation(url, cfg!(dev)))
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .on_download(|_, _| false)
                .build()?;
            let texts = Language::load(app.handle()).texts();
            let open = MenuItem::with_id(app, "open", texts.open, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", texts.quit, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let icon = app
                .default_window_icon()
                .ok_or("The application icon is missing")?
                .clone();
            let icon = TrayIconBuilder::new()
                .icon(icon)
                .tooltip(texts.tooltip)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;
            app.manage(Tray { icon, open, quit });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.hide().is_ok() {
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!());
    if let Err(error) = result {
        let message = format!(
            "{}\n\n{error}",
            Language::of_windows().texts().startup_failed
        );
        #[cfg(windows)]
        privilege::show_startup_error(&message);
        #[cfg(not(windows))]
        eprintln!("{message}");
    }
}

fn show(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::allowed_navigation;
    use tauri::Url;

    #[test]
    fn packaged_navigation_only_accepts_local_entrypoint() {
        for url in [
            "http://tauri.localhost/",
            "http://tauri.localhost/index.html",
            "http://tauri.localhost/#settings",
        ] {
            assert!(
                allowed_navigation(&Url::parse(url).unwrap(), false),
                "{url}"
            );
        }
        for url in [
            "https://example.com/",
            "http://tauri.localhost.evil.example/",
            "http://tauri.localhost:1420/",
            "http://user@tauri.localhost/",
            "http://tauri.localhost/other.html",
            "http://tauri.localhost/?redirect=https://example.com/",
            "http://127.0.0.1:1420/",
            "file:///C:/Windows/index.html",
            "data:text/html,hello",
            "javascript:alert(1)",
            "about:blank",
        ] {
            assert!(
                !allowed_navigation(&Url::parse(url).unwrap(), false),
                "{url}"
            );
        }
    }

    #[test]
    fn development_navigation_only_accepts_exact_vite_origin() {
        assert!(allowed_navigation(
            &Url::parse("http://127.0.0.1:1420/").unwrap(),
            true
        ));
        for url in [
            "http://127.0.0.1:1421/",
            "http://localhost:1420/",
            "http://127.0.0.1:1420/other.html",
            "https://127.0.0.1:1420/",
        ] {
            assert!(
                !allowed_navigation(&Url::parse(url).unwrap(), true),
                "{url}"
            );
        }
    }
}
