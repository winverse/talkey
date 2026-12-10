use crate::audio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{Emitter, Manager};
use tauri_plugin_store::StoreExt;

/// Managed tray icon handle for dynamic menu/tooltip updates.
pub struct TrayHandle {
    pub tray: Mutex<tauri::tray::TrayIcon>,
}

struct TrayLabels {
    open_home: &'static str,
    history: &'static str,
    add_word: &'static str,
    settings: &'static str,
    microphone: &'static str,
    system_default: &'static str,
    mute_mic: &'static str,
    unmute_mic: &'static str,
    version: &'static str,
    quit: &'static str,
}

fn get_tray_labels(lang: &str) -> TrayLabels {
    match lang {
        "zh" => TrayLabels {
            open_home: "打开 Talkey 主页",
            history: "查看历史记录",
            add_word: "向词典添加单词",
            settings: "设置...",
            microphone: "选择麦克风",
            system_default: "系统默认",
            mute_mic: "关闭麦克风",
            unmute_mic: "打开麦克风",
            version: "版本",
            quit: "退出 Talkey",
        },
        "ja" => TrayLabels {
            open_home: "Talkey ホームを開く",
            history: "履歴を表示",
            add_word: "辞書に単語を追加",
            settings: "設定...",
            microphone: "マイクを選択",
            system_default: "システムのデフォルト",
            mute_mic: "マイクをオフ",
            unmute_mic: "マイクをオン",
            version: "バージョン",
            quit: "Talkey を終了",
        },
        "ko" => TrayLabels {
            open_home: "Talkey 홈 열기",
            history: "기록 보기",
            add_word: "사전에 단어 추가",
            settings: "설정...",
            microphone: "마이크 선택",
            system_default: "시스템 기본값",
            mute_mic: "마이크 끄기",
            unmute_mic: "마이크 켜기",
            version: "버전",
            quit: "Talkey 종료",
        },
        "fr" => TrayLabels {
            open_home: "Ouvrir l'accueil Talkey",
            history: "Voir l'historique",
            add_word: "Ajouter un mot au dictionnaire",
            settings: "Paramètres...",
            microphone: "Choisir le micro",
            system_default: "Par défaut du système",
            mute_mic: "Couper le micro",
            unmute_mic: "Activer le micro",
            version: "Version",
            quit: "Quitter Talkey",
        },
        "de" => TrayLabels {
            open_home: "Talkey-Startseite öffnen",
            history: "Verlauf anzeigen",
            add_word: "Wort zum Wörterbuch hinzufügen",
            settings: "Einstellungen...",
            microphone: "Mikrofon wählen",
            system_default: "Systemstandard",
            mute_mic: "Mikrofon stummschalten",
            unmute_mic: "Mikrofon einschalten",
            version: "Version",
            quit: "Talkey beenden",
        },
        "es" => TrayLabels {
            open_home: "Abrir inicio de Talkey",
            history: "Ver historial",
            add_word: "Añadir palabra al diccionario",
            settings: "Configuración...",
            microphone: "Elegir micrófono",
            system_default: "Predeterminado del sistema",
            mute_mic: "Silenciar micrófono",
            unmute_mic: "Activar micrófono",
            version: "Versión",
            quit: "Salir de Talkey",
        },
        "pt" => TrayLabels {
            open_home: "Abrir início do Talkey",
            history: "Ver histórico",
            add_word: "Adicionar palavra ao dicionário",
            settings: "Configurações...",
            microphone: "Escolher microfone",
            system_default: "Padrão do sistema",
            mute_mic: "Desligar microfone",
            unmute_mic: "Ligar microfone",
            version: "Versão",
            quit: "Sair do Talkey",
        },
        "ru" => TrayLabels {
            open_home: "Открыть главную Talkey",
            history: "Показать историю",
            add_word: "Добавить слово в словарь",
            settings: "Настройки...",
            microphone: "Выбрать микрофон",
            system_default: "Системный по умолчанию",
            mute_mic: "Выключить микрофон",
            unmute_mic: "Включить микрофон",
            version: "Версия",
            quit: "Выйти из Talkey",
        },
        "it" => TrayLabels {
            open_home: "Apri la home di Talkey",
            history: "Visualizza cronologia",
            add_word: "Aggiungi parola al dizionario",
            settings: "Impostazioni...",
            microphone: "Scegli microfono",
            system_default: "Predefinito di sistema",
            mute_mic: "Disattiva microfono",
            unmute_mic: "Attiva microfono",
            version: "Versione",
            quit: "Esci da Talkey",
        },
        _ => TrayLabels {
            open_home: "Open Talkey Home",
            history: "View History",
            add_word: "Add Word to Dictionary",
            settings: "Settings...",
            microphone: "Select Microphone",
            system_default: "System Default",
            mute_mic: "Mute Microphone",
            unmute_mic: "Unmute Microphone",
            version: "Version",
            quit: "Quit Talkey",
        },
    }
}

fn app_config_value(app: &tauri::AppHandle) -> Option<serde_json::Value> {
    app.store("settings.json")
        .ok()
        .and_then(|store| store.get("app_config"))
}

fn tray_language(app: &tauri::AppHandle) -> String {
    app_config_value(app)
        .and_then(|config| {
            config
                .get("ui_language")
                .and_then(|value| value.as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| "en".to_string())
}

fn tray_input_device(app: &tauri::AppHandle) -> String {
    app_config_value(app)
        .and_then(|config| {
            config
                .get("input_device")
                .and_then(|value| value.as_str())
                .map(String::from)
        })
        .unwrap_or_default()
}

/// Input devices shown in the microphone submenu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct MicrophoneSnapshot {
    devices: Vec<String>,
    system_default: Option<String>,
}

impl MicrophoneSnapshot {
    fn read() -> Self {
        Self {
            devices: audio::capture::input_device_names(),
            system_default: audio::capture::system_default_input_device_name(),
        }
    }
}

/// Last device list, so menu rebuilds on pipeline state changes do not
/// enumerate audio devices on the recording path.
static MICROPHONES: Mutex<Option<MicrophoneSnapshot>> = Mutex::new(None);

fn cached_microphones() -> MicrophoneSnapshot {
    let mut cached = MICROPHONES.lock().unwrap_or_else(|e| e.into_inner());
    cached.get_or_insert_with(MicrophoneSnapshot::read).clone()
}

/// Watches for microphones being plugged in or removed and rebuilds the tray
/// menu when the list changes.
pub fn spawn_microphone_watcher(app: tauri::AppHandle) {
    std::thread::Builder::new()
        .name("tray-microphones".to_string())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let next = MicrophoneSnapshot::read();
            let changed = {
                let mut cached = MICROPHONES.lock().unwrap_or_else(|e| e.into_inner());
                let changed = cached.as_ref() != Some(&next);
                *cached = Some(next);
                changed
            };
            if changed {
                // A microphone plugged in while muted starts muted too, and
                // one unplugged while muted gets its volume back once it
                // returns after unmuting.
                if mic_muted() {
                    audio::mic_mute::set_muted(true);
                } else {
                    let restored = audio::mic_mute::restore_reconnected();
                    if restored > 0 {
                        tracing::info!(
                            "Microphone volume restored on {restored} reconnected device(s)"
                        );
                    }
                }
                refresh_tray(&app);
            }
        })
        .map(|_| ())
        .unwrap_or_else(|e| tracing::warn!("Failed to start the microphone watcher: {}", e));
}

/// Whether Talkey's own toggle muted the microphones. While set, a microphone
/// that is plugged in or reconnects is muted too.
static MIC_MUTED: AtomicBool = AtomicBool::new(false);
/// Whether the default microphone is muted or silent right now, whoever did
/// it: Talkey, a Stream Deck button, or another app. The tray icon, the menu
/// label and the capsule show this.
static SYSTEM_MUTED: AtomicBool = AtomicBool::new(false);

/// Menu id for muting or unmuting the microphone system-wide.
pub const MIC_MUTE_ID: &str = "toggle_mic_mute";
/// Event sent to the windows with the new state when `SYSTEM_MUTED` changes.
pub const MIC_MUTED_EVENT: &str = "mic:muted";
/// How often the mute watcher reads the system state.
const MIC_MUTE_POLL: std::time::Duration = std::time::Duration::from_secs(1);

fn mic_muted() -> bool {
    MIC_MUTED.load(Ordering::SeqCst)
}

/// Whether the default microphone is muted or silent, as last read.
pub fn system_muted() -> bool {
    SYSTEM_MUTED.load(Ordering::SeqCst)
}

/// Reads the current system mute state and shows it in the tray icon.
pub fn init_mic_mute(app: &tauri::AppHandle) {
    if !audio::mic_mute::SUPPORTED {
        return;
    }
    let muted = audio::mic_mute::is_muted();
    MIC_MUTED.store(muted, Ordering::SeqCst);
    SYSTEM_MUTED.store(muted, Ordering::SeqCst);
    update_tray_icon(app);
    refresh_tray(app);
}

/// Mutes or unmutes every input device, like the Mic Drop menu bar app.
pub fn toggle_mic_mute(app: &tauri::AppHandle) {
    if !audio::mic_mute::SUPPORTED {
        return;
    }
    let muted = !system_muted();
    let changed = audio::mic_mute::set_muted(muted);
    tracing::info!(
        "Microphone {} on {changed} input device(s)",
        if muted { "muted" } else { "unmuted" }
    );
    let now = audio::mic_mute::is_muted();
    MIC_MUTED.store(muted && now, Ordering::SeqCst);
    apply_system_muted(app, now);
}

/// Records a new system mute state and updates the tray and the windows.
/// Returns whether the state changed.
fn apply_system_muted(app: &tauri::AppHandle, muted: bool) -> bool {
    if SYSTEM_MUTED.swap(muted, Ordering::SeqCst) == muted {
        return false;
    }
    if !muted {
        // Unmuted from somewhere else: stop muting reconnected microphones.
        MIC_MUTED.store(false, Ordering::SeqCst);
    }
    update_tray_icon(app);
    refresh_tray(app);
    if let Err(e) = app.emit(MIC_MUTED_EVENT, muted) {
        tracing::warn!("Failed to send the microphone mute state: {}", e);
    }
    true
}

/// Follows mute changes made outside Talkey, such as a Stream Deck button.
pub fn spawn_mic_mute_watcher(app: tauri::AppHandle) {
    if !audio::mic_mute::SUPPORTED {
        return;
    }
    std::thread::Builder::new()
        .name("tray-mic-mute".to_string())
        .spawn(move || loop {
            std::thread::sleep(MIC_MUTE_POLL);
            let muted = audio::mic_mute::is_muted();
            if apply_system_muted(&app, muted) {
                tracing::info!(
                    "Microphone {} outside Talkey",
                    if muted { "muted" } else { "unmuted" }
                );
            }
        })
        .map(|_| ())
        .unwrap_or_else(|e| tracing::warn!("Failed to start the mute watcher: {}", e));
}

/// Shows a "no" sign in the menu bar while the microphone is muted.
fn update_tray_icon(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let muted = system_muted();
        let icon = if muted {
            tauri::include_image!("icons/tray-muted-template.png")
        } else {
            tauri::include_image!("icons/tray-template.png")
        };
        let tooltip = if muted {
            format!(
                "Talkey — {}",
                get_tray_labels(&tray_language(app)).unmute_mic
            )
        } else {
            "Talkey".to_string()
        };
        if let Some(tray_handle) = app.try_state::<TrayHandle>() {
            if let Ok(tray) = tray_handle.tray.lock() {
                let _ = tray.set_icon(Some(icon));
                let _ = tray.set_icon_as_template(true);
                let _ = tray.set_tooltip(Some(tooltip));
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Menu id prefix for a microphone; the rest of the id is the device name.
pub const MICROPHONE_ID_PREFIX: &str = "microphone:";
/// Menu id for recording from the system default microphone.
pub const MICROPHONE_DEFAULT_ID: &str = "microphone-default";

fn microphone_items(
    app: &tauri::AppHandle,
    labels: &TrayLabels,
    microphones: &MicrophoneSnapshot,
    selected: &str,
) -> Result<Vec<CheckMenuItem<tauri::Wry>>, Box<dyn std::error::Error>> {
    let selected_connected = microphones.devices.iter().any(|name| name == selected);
    let default_label = match &microphones.system_default {
        Some(name) => format!("{} ({})", labels.system_default, name),
        None => labels.system_default.to_string(),
    };
    let mut items = vec![CheckMenuItem::with_id(
        app,
        MICROPHONE_DEFAULT_ID,
        default_label,
        true,
        !selected_connected,
        None::<&str>,
    )?];
    for name in &microphones.devices {
        items.push(CheckMenuItem::with_id(
            app,
            format!("{MICROPHONE_ID_PREFIX}{name}"),
            name,
            true,
            selected_connected && name == selected,
            None::<&str>,
        )?);
    }
    Ok(items)
}

/// Build (or rebuild) the system tray menu.
pub fn build_tray_menu(
    app: &tauri::AppHandle,
) -> Result<Menu<tauri::Wry>, Box<dyn std::error::Error>> {
    let labels = get_tray_labels(&tray_language(app));

    let open_home = MenuItem::with_id(app, "open_home", labels.open_home, true, None::<&str>)?;
    let history = MenuItem::with_id(app, "history", labels.history, true, None::<&str>)?;
    let add_word = MenuItem::with_id(app, "add_word", labels.add_word, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let settings = MenuItem::with_id(app, "settings", labels.settings, true, Some("CmdOrCtrl+,"))?;

    let microphone_entries =
        microphone_items(app, &labels, &cached_microphones(), &tray_input_device(app))?;
    let mic_sep = PredefinedMenuItem::separator(app)?;
    let mut microphone_refs: Vec<&dyn IsMenuItem<tauri::Wry>> = Vec::new();
    for (index, item) in microphone_entries.iter().enumerate() {
        microphone_refs.push(item);
        if index == 0 && microphone_entries.len() > 1 {
            microphone_refs.push(&mic_sep);
        }
    }
    let microphone =
        Submenu::with_id_and_items(app, "microphone", labels.microphone, true, &microphone_refs)?;

    let mic_mute = MenuItem::with_id(
        app,
        MIC_MUTE_ID,
        if system_muted() {
            labels.unmute_mic
        } else {
            labels.mute_mic
        },
        true,
        None::<&str>,
    )?;

    let sep2 = PredefinedMenuItem::separator(app)?;
    let version = MenuItem::with_id(
        app,
        "version",
        format!("{} {}", labels.version, app.package_info().version),
        false,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", labels.quit, true, Some("CmdOrCtrl+Q"))?;

    let mut items: Vec<&dyn IsMenuItem<tauri::Wry>> = vec![
        &open_home,
        &history,
        &add_word,
        &sep1,
        &settings,
        &microphone,
    ];
    if audio::mic_mute::SUPPORTED {
        items.push(&mic_mute);
    }
    items.extend([&sep2 as &dyn IsMenuItem<tauri::Wry>, &version, &quit]);
    let menu = Menu::with_items(app, &items)?;
    Ok(menu)
}

/// Rebuild the tray menu, e.g. after the language or microphone changes.
pub fn refresh_tray(app: &tauri::AppHandle) {
    if let Some(tray_handle) = app.try_state::<TrayHandle>() {
        if let Ok(tray) = tray_handle.tray.lock() {
            if let Ok(menu) = build_tray_menu(app) {
                let _ = tray.set_menu(Some(menu));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_labels_match_the_typeless_style_menu() {
        let labels = get_tray_labels("ko");

        assert_eq!(labels.open_home, "Talkey 홈 열기");
        assert_eq!(labels.add_word, "사전에 단어 추가");
        assert_eq!(labels.settings, "설정...");
        assert_eq!(labels.quit, "Talkey 종료");
        assert_eq!(labels.mute_mic, "마이크 끄기");
        assert_eq!(labels.unmute_mic, "마이크 켜기");
    }

    #[test]
    fn unknown_language_falls_back_to_english_labels() {
        let labels = get_tray_labels("xx");

        assert_eq!(labels.microphone, "Select Microphone");
        assert_eq!(labels.quit, "Quit Talkey");
    }
}
