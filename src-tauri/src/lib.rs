use taira_protocol::{Command, Settings, Snapshot};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::NewWindowResponse,
    Manager, Url, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_autostart::ManagerExt;

#[cfg(windows)]
mod privilege;
#[cfg(target_os = "linux")]
#[path = "privilege_linux.rs"]
mod privilege;

fn allowed_navigation(url: &Url, development: bool) -> bool {
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        // tauri://localhost has an empty path; http URLs always have at least "/".
        || !matches!(url.path(), "" | "/" | "/index.html")
    {
        return false;
    }
    // WebView2 serves the bundled page from http://tauri.localhost, WebKitGTK from tauri://localhost.
    let packaged = if cfg!(windows) {
        url.scheme() == "http" && url.host_str() == Some("tauri.localhost")
    } else {
        url.scheme() == "tauri" && url.host_str() == Some("localhost")
    } && url.port().is_none();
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
        Err("Bu pencerenin TairaDPI komutlarına erişim izni yok.".into())
    }
}

async fn request(command: Command) -> Result<Snapshot, String> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let response = taira_protocol::call(command).await?;
        if let Some(error) = response.error {
            return Err(error);
        }
        Ok(response.snapshot)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = command;
        Err("DPI motoru Windows 10/11 x64 ya da Linux gerektirir.".into())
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
async fn save_settings(window: WebviewWindow, settings: Settings) -> Result<Snapshot, String> {
    authorize(&window)?;
    request(Command::Configure(settings)).await
}
#[tauri::command]
async fn get_launch_at_login(app: tauri::AppHandle, window: WebviewWindow) -> Result<bool, String> {
    authorize(&window)?;
    app.autolaunch()
        .is_enabled()
        .map_err(|_| "Oturum başlangıcı ayarı okunamadı.".into())
}
#[tauri::command]
async fn set_launch_at_login(
    app: tauri::AppHandle,
    window: WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    authorize(&window)?;
    // On Linux the autostart entry goes to ~/.config/autostart, and the plugin only creates
    // the last directory of that path.
    #[cfg(target_os = "linux")]
    if enabled {
        if let Ok(home) = app.path().home_dir() {
            let _ = std::fs::create_dir_all(home.join(".config").join("autostart"));
        }
    }
    let manager = app.autolaunch();
    if enabled {
        manager.enable()
    } else {
        manager.disable()
    }
    .map_err(|_| "Oturum başlangıcı ayarı kaydedilemedi.")?;
    manager
        .is_enabled()
        .map_err(|_| "Oturum başlangıcı ayarı doğrulanamadı.".into())
}

pub fn run() {
    // The WebView is deliberately never hosted in an administrator (or root) process.
    // Only the separately installed packet service needs elevated privileges.
    #[cfg(any(windows, target_os = "linux"))]
    if let Err(message) = privilege::require_standard_user() {
        privilege::show_startup_error(message);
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
            save_settings,
            get_launch_at_login,
            set_launch_at_login
        ])
        .setup(|app| {
            let background = std::env::args().any(|argument| argument == "--background");
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .ok_or("Ana pencere yapılandırması eksik")?;
            WebviewWindowBuilder::from_config(app, config)?
                .visible(!background)
                .incognito(true)
                .general_autofill_enabled(false)
                .devtools(cfg!(dev))
                .on_navigation(|url| allowed_navigation(url, cfg!(dev)))
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .on_download(|_, _| false)
                .build()?;
            let open = MenuItem::with_id(app, "open", "TairaDPI'yi aç", true, None::<&str>)?;
            let quit = MenuItem::with_id(
                app,
                "quit",
                "Arayüzden çık (motor çalışmaya devam eder)",
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let icon = app
                .default_window_icon()
                .ok_or("Uygulama simgesi eksik")?
                .clone();
            TrayIconBuilder::new()
                .icon(icon)
                .tooltip("TairaDPI — durumu görmek için açın")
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
        let requirement = if cfg!(windows) {
            "Windows 10/11 x64 ve WebView2 Runtime gereklidir."
        } else {
            "Linux'ta WebKitGTK 4.1 gereklidir."
        };
        let message =
            format!("TairaDPI masaüstü uygulaması başlatılamadı. {requirement}\n\n{error}");
        #[cfg(any(windows, target_os = "linux"))]
        privilege::show_startup_error(&message);
        #[cfg(not(any(windows, target_os = "linux")))]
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
        // Each WebView serves the bundled page from its own origin; the other is refused.
        let (origin, foreign) = if cfg!(windows) {
            ("http://tauri.localhost", "tauri://localhost")
        } else {
            ("tauri://localhost", "http://tauri.localhost")
        };
        for path in ["", "/", "/index.html", "/#settings"] {
            let url = format!("{origin}{path}");
            assert!(
                allowed_navigation(&Url::parse(&url).unwrap(), false),
                "{url}"
            );
        }
        let refused = [
            format!("{origin}:1420/"),
            format!("{origin}/other.html"),
            format!("{origin}/?redirect=https://example.com/"),
            format!("{foreign}/"),
            origin.replace("localhost", "localhost.evil.example") + "/",
            origin.replacen("://", "://user@", 1) + "/",
        ];
        for url in refused.iter().map(String::as_str).chain([
            "https://example.com/",
            "http://127.0.0.1:1420/",
            "file:///C:/Windows/index.html",
            "file:///usr/share/tairadpi/index.html",
            "data:text/html,hello",
            "javascript:alert(1)",
            "about:blank",
        ]) {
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
