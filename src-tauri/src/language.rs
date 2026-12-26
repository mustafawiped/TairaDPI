//! The interface language. The web view keeps no storage of its own, so the choice is one word in
//! a file of the user's configuration folder; until there is a choice, Windows decides.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::{menu::MenuItem, tray::TrayIcon, AppHandle, Manager, Wry};

const FILE: &str = "language";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Tr,
}

/// Everything the application shows outside the web view.
pub struct Texts {
    pub open: &'static str,
    pub quit: &'static str,
    pub tooltip: &'static str,
    pub privilege_unknown: &'static str,
    pub elevated: &'static str,
    pub startup_failed: &'static str,
}

impl Language {
    /// Turkish on a Turkish Windows, English on any other.
    pub fn of_windows() -> Self {
        #[cfg(windows)]
        {
            const LANG_TURKISH: u16 = 0x1f;
            // SAFETY: the function takes nothing and cannot fail.
            let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
            // The low ten bits are the language, the rest is the region.
            if id & 0x3ff == LANG_TURKISH {
                return Self::Tr;
            }
        }
        Self::En
    }

    fn read(file: &Path) -> Option<Self> {
        match fs::read(file).ok()?.as_slice() {
            b"en" => Some(Self::En),
            b"tr" => Some(Self::Tr),
            _ => None,
        }
    }

    fn write(self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(
            file,
            match self {
                Self::En => "en",
                Self::Tr => "tr",
            },
        )
    }

    /// The user's choice, or else the language of Windows.
    pub fn load(app: &AppHandle) -> Self {
        path(app)
            .and_then(|file| Self::read(&file))
            .unwrap_or_else(Self::of_windows)
    }

    pub fn save(self, app: &AppHandle) -> Result<(), String> {
        path(app)
            .and_then(|file| self.write(&file).ok())
            .ok_or_else(|| "The language could not be saved.".into())
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Self::En => &ENGLISH,
            Self::Tr => &TURKISH,
        }
    }
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join(FILE))
}

/// The tray's parts that carry text.
pub struct Tray {
    pub icon: TrayIcon<Wry>,
    pub open: MenuItem<Wry>,
    pub quit: MenuItem<Wry>,
}

impl Tray {
    pub fn translate(&self, language: Language) -> tauri::Result<()> {
        let texts = language.texts();
        self.open.set_text(texts.open)?;
        self.quit.set_text(texts.quit)?;
        self.icon.set_tooltip(Some(texts.tooltip))
    }
}

static ENGLISH: Texts = Texts {
    open: "Open TairaDPI",
    quit: "Quit the interface (the engine keeps running)",
    tooltip: "TairaDPI — open to see the status",
    privilege_unknown: "TairaDPI could not check its own privileges. The interface was not started.",
    elevated: "Open the TairaDPI interface as a standard user, without 'Run as administrator'. Only the installation of the separate engine service needs administrator rights.",
    startup_failed: "The TairaDPI desktop app could not start. It requires Windows 10/11 x64 and WebView2 Runtime.",
};

static TURKISH: Texts = Texts {
    open: "TairaDPI'yi aç",
    quit: "Arayüzden çık (motor çalışmaya devam eder)",
    tooltip: "TairaDPI — durumu görmek için açın",
    privilege_unknown: "TairaDPI işlem yetkilerini doğrulayamadı. Arayüz başlatılmadı.",
    elevated: "TairaDPI arayüzünü normal kullanıcı olarak açın. 'Yönetici olarak çalıştır' seçeneğini kullanmayın. Yalnızca ayrı motor hizmetinin kurulumu yönetici izni gerektirir.",
    startup_failed: "TairaDPI masaüstü uygulaması başlatılamadı. Windows 10/11 x64 ve WebView2 Runtime gereklidir.",
};

#[cfg(test)]
mod tests {
    use super::Language;

    #[test]
    fn a_choice_is_kept_and_anything_else_is_ignored() {
        let folder =
            std::env::temp_dir().join(format!("tairadpi-language-test-{}", std::process::id()));
        let file = folder.join("nested").join("language");
        assert_eq!(Language::read(&file), None);
        for language in [Language::Tr, Language::En] {
            language.write(&file).unwrap();
            assert_eq!(Language::read(&file), Some(language));
        }
        std::fs::write(&file, "de").unwrap();
        assert_eq!(Language::read(&file), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_interface_can_send_only_the_two_languages() {
        assert_eq!(
            serde_json::from_str::<Language>("\"tr\"").unwrap(),
            Language::Tr
        );
        assert_eq!(serde_json::to_string(&Language::En).unwrap(), "\"en\"");
        assert!(serde_json::from_str::<Language>("\"../x\"").is_err());
    }
}
