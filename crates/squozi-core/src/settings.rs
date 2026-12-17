//! Pure-Rust `AppSettings` schema, `.portable` path resolution (including Velopack `current\`
//! parent-folder rule), and atomic `settings.json` persistence with `.bak` recovery.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backdrop::SurfaceStyle;
use crate::batch::{default_batch_workers, max_allowed_workers};
use crate::error::CoreError;
use crate::presets::{CompressionPreset, FormatFallbacks, MetadataMode, OutputFormat};
use crate::state::{DEFAULT_FILENAME_SUFFIX, DEFAULT_SUBFOLDER_NAME, OutputMode, OutputModeKind};
use crate::theme::{AccentColor, CanvasTone, ThemeMode};
use crate::workspace::QueueViewMode;

const SETTINGS_FILENAME: &str = "settings.json";
const SETTINGS_BACKUP_FILENAME: &str = "settings.json.bak";
const SETTINGS_TEMP_FILENAME: &str = "settings.json.tmp";
const PORTABLE_MARKER: &str = ".portable";

/// Storage mode resolved from the presence of a `.portable` marker file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsMode {
    Portable,
    Installed,
}

impl SettingsMode {
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Portable => "Portable (.portable)",
            Self::Installed => "Installed (%AppData%\\Squozi)",
        }
    }
}

/// Resolved filesystem paths for `settings.json` and `settings.json.bak`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPaths {
    pub mode: SettingsMode,
    pub settings_dir: PathBuf,
    pub settings_file: PathBuf,
    pub backup_file: PathBuf,
}

impl SettingsPaths {
    #[must_use]
    fn from_dir(mode: SettingsMode, settings_dir: PathBuf) -> Self {
        let settings_file = settings_dir.join(SETTINGS_FILENAME);
        let backup_file = settings_dir.join(SETTINGS_BACKUP_FILENAME);
        Self {
            mode,
            settings_dir,
            settings_file,
            backup_file,
        }
    }
}

/// Pure, unit-testable path resolver for `settings.json`.
///
/// Rules (`docs/ARCHITECTURE.md` Section 5):
/// 1. If `exe_dir/.portable` exists -> store `settings.json` in `exe_dir`.
/// 2. Velopack `current\` rule: if `exe_dir`'s folder name is `"current"` (case-insensitive)
///    and `exe_dir.parent()/.portable` exists -> store `settings.json` in `exe_dir.parent()`
///    so self-updates replacing `current\` never wipe portable user settings.
/// 3. Otherwise -> Installed mode in `app_data_dir/Squozi` (falling back to `exe_dir`).
#[must_use]
pub fn resolve_settings_paths_from(exe_dir: &Path, app_data_dir: Option<&Path>) -> SettingsPaths {
    if exe_dir.join(PORTABLE_MARKER).exists() {
        return SettingsPaths::from_dir(SettingsMode::Portable, exe_dir.to_path_buf());
    }

    let is_current_dir = exe_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("current"));
    if is_current_dir
        && let Some(parent) = exe_dir.parent()
        && parent.join(PORTABLE_MARKER).exists()
    {
        return SettingsPaths::from_dir(SettingsMode::Portable, parent.to_path_buf());
    }

    if let Some(app_data) = app_data_dir {
        SettingsPaths::from_dir(SettingsMode::Installed, app_data.join("Squozi"))
    } else {
        SettingsPaths::from_dir(SettingsMode::Installed, exe_dir.to_path_buf())
    }
}

/// Resolves `SettingsPaths` for the running executable using `current_exe()` and `%APPDATA%`.
#[must_use]
pub fn resolve_settings_paths() -> SettingsPaths {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let app_data = std::env::var_os("APPDATA").map(PathBuf::from);
    resolve_settings_paths_from(&exe_dir, app_data.as_deref())
}

fn default_true() -> bool {
    true
}

fn default_subfolder_string() -> String {
    DEFAULT_SUBFOLDER_NAME.to_string()
}

fn default_suffix_string() -> String {
    DEFAULT_FILENAME_SUFFIX.to_string()
}

fn default_workers_value() -> usize {
    default_batch_workers()
}

/// Behavior when a resolved destination path already exists on disk (applies to `Subfolder`,
/// `Suffix`, and `CustomFolder`; `Overwrite` mode uses its own explicit Recycle Bin flow).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExistingFilePolicy {
    /// Append ` (1)`, ` (2)`, etc. instead of overwriting.
    #[default]
    AutoRename,
    /// Leave the existing destination file untouched and skip writing.
    SkipExisting,
}

/// Persisted main window size, position, and maximize state in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

/// Persistent application settings (`settings.json`) with full `#[serde(default)]`
/// forward/backward compatibility.
///
/// Explicitly separates **Live-Applied** settings from **Option 1 New-Session Defaults**
/// (`docs/ARCHITECTURE.md` Section 3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // --- Live-Applied General ---
    #[serde(default = "default_true")]
    pub remember_window_bounds: bool,
    #[serde(default)]
    pub window_bounds: Option<SavedWindowBounds>,
    #[serde(default)]
    pub open_output_after_batch: bool,

    // --- Live-Applied Appearance ---
    pub theme_mode: ThemeMode,
    pub accent_color: AccentColor,
    pub surface_style: SurfaceStyle,
    #[serde(default = "default_true")]
    pub ambient_tint: bool,
    pub canvas_tone: CanvasTone,

    // --- Live-Applied Output & Safety ---
    pub fallbacks: FormatFallbacks,
    #[serde(default = "default_true")]
    pub preserve_folder_structure: bool,
    #[serde(default)]
    pub existing_file_policy: ExistingFilePolicy,

    // --- Live-Applied Performance ---
    #[serde(default = "default_workers_value")]
    pub batch_workers: usize,

    // --- Live-Applied Updates ---
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,

    // --- Option 1 New-Session Defaults (NEVER overwrite active Card 2 session edits) ---
    pub default_queue_view: QueueViewMode,
    pub default_output_format: OutputFormat,
    pub default_preset: CompressionPreset,
    pub default_metadata_mode: MetadataMode,
    pub default_output_mode_kind: OutputModeKind,
    #[serde(default = "default_subfolder_string")]
    pub default_subfolder_name: String,
    #[serde(default = "default_suffix_string")]
    pub default_suffix: String,
    pub default_custom_folder: Option<PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            remember_window_bounds: true,
            window_bounds: None,
            open_output_after_batch: false,
            theme_mode: ThemeMode::System,
            accent_color: AccentColor::Teal,
            surface_style: SurfaceStyle::Frosted,
            ambient_tint: true,
            canvas_tone: CanvasTone::DeepTinted,
            fallbacks: FormatFallbacks::default(),
            preserve_folder_structure: true,
            existing_file_policy: ExistingFilePolicy::AutoRename,
            batch_workers: default_batch_workers(),
            auto_check_updates: true,
            default_queue_view: QueueViewMode::Card,
            default_output_format: OutputFormat::KeepOriginal,
            default_preset: CompressionPreset::Balanced,
            default_metadata_mode: MetadataMode::StripGps,
            default_output_mode_kind: OutputModeKind::Subfolder,
            default_subfolder_name: DEFAULT_SUBFOLDER_NAME.to_string(),
            default_suffix: DEFAULT_FILENAME_SUFFIX.to_string(),
            default_custom_folder: None,
        }
    }
}

impl AppSettings {
    /// Clamps dynamic numeric fields (e.g., `batch_workers`) into valid hardware bounds.
    pub fn sanitize(&mut self) {
        self.batch_workers = self.batch_workers.clamp(1, max_allowed_workers());
        if self.default_subfolder_name.trim().is_empty() {
            self.default_subfolder_name = DEFAULT_SUBFOLDER_NAME.to_string();
        }
        if self.default_suffix.trim().is_empty() {
            self.default_suffix = DEFAULT_FILENAME_SUFFIX.to_string();
        }
    }

    /// Builds the initial [`OutputMode`] for a new workspace session from Option 1 defaults.
    #[must_use]
    pub fn initial_output_mode(&self) -> OutputMode {
        match self.default_output_mode_kind {
            OutputModeKind::Subfolder => OutputMode::Subfolder {
                name: self.default_subfolder_name.clone(),
            },
            OutputModeKind::Suffix => OutputMode::Suffix {
                suffix: self.default_suffix.clone(),
            },
            OutputModeKind::CustomFolder => OutputMode::CustomFolder {
                path: self.default_custom_folder.clone(),
                preserve_structure: self.preserve_folder_structure,
            },
            OutputModeKind::Overwrite => OutputMode::Overwrite,
        }
    }
}

/// Outcome of loading `settings.json` (never panics on missing or corrupt files).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsLoadResult {
    pub settings: AppSettings,
    pub recovered_from_backup: bool,
    pub warning: Option<String>,
}

/// Loads `AppSettings` from `settings.json`, falling back to `settings.json.bak` on corrupt
/// JSON, and finally to `AppSettings::default()` if neither is readable.
#[must_use]
pub fn load_settings(paths: &SettingsPaths) -> SettingsLoadResult {
    if !paths.settings_file.exists() {
        let mut settings = AppSettings::default();
        settings.sanitize();
        return SettingsLoadResult {
            settings,
            recovered_from_backup: false,
            warning: None,
        };
    }

    match read_and_parse(&paths.settings_file) {
        Ok(mut settings) => {
            settings.sanitize();
            SettingsLoadResult {
                settings,
                recovered_from_backup: false,
                warning: None,
            }
        }
        Err(primary_err) => {
            // Try recovering from `.bak` before resetting to defaults.
            if paths.backup_file.exists()
                && let Ok(mut recovered) = read_and_parse(&paths.backup_file)
            {
                recovered.sanitize();
                return SettingsLoadResult {
                    settings: recovered,
                    recovered_from_backup: true,
                    warning: Some(format!(
                        "settings.json was corrupt ({primary_err}); recovered from settings.json.bak"
                    )),
                };
            }
            // Back up the corrupt primary file if no valid backup existed, then reset cleanly.
            let _ = fs::copy(&paths.settings_file, &paths.backup_file);
            let mut defaults = AppSettings::default();
            defaults.sanitize();
            SettingsLoadResult {
                settings: defaults,
                recovered_from_backup: false,
                warning: Some(format!(
                    "settings.json was corrupt ({primary_err}); reset to defaults"
                )),
            }
        }
    }
}

fn read_and_parse(path: &Path) -> Result<AppSettings, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str::<AppSettings>(&raw).map_err(|e| e.to_string())
}

/// Atomically persists `settings` to `paths.settings_file`:
/// write `settings.json.tmp` -> `flush()` + `sync_data()` -> copy existing to `settings.json.bak`
/// -> replace `settings.json`.
pub fn save_settings(paths: &SettingsPaths, settings: &AppSettings) -> Result<(), CoreError> {
    fs::create_dir_all(&paths.settings_dir).map_err(|err| {
        CoreError::Io(format!(
            "failed to create settings directory {}: {err}",
            paths.settings_dir.display()
        ))
    })?;

    let json = serde_json::to_string_pretty(settings)
        .map_err(|err| CoreError::Io(format!("failed to serialize settings: {err}")))?;

    let tmp_path = paths.settings_dir.join(SETTINGS_TEMP_FILENAME);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp_path)
        .map_err(|err| CoreError::Io(format!("failed to open {}: {err}", tmp_path.display())))?;
    if let Err(err) = file
        .write_all(json.as_bytes())
        .and_then(|()| file.flush())
        .and_then(|()| file.sync_data())
    {
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(CoreError::Io(format!(
            "failed to write settings temp: {err}"
        )));
    }
    drop(file);

    // Best-effort backup of previous valid settings.json before replacing.
    if paths.settings_file.exists() {
        let _ = fs::copy(&paths.settings_file, &paths.backup_file);
    }

    // On Windows, `fs::rename` over an existing file can fail with AlreadyExists; handle safely.
    if let Err(first_err) = fs::rename(&tmp_path, &paths.settings_file) {
        if paths.settings_file.exists() {
            let _ = fs::remove_file(&paths.settings_file);
            if let Err(second_err) = fs::rename(&tmp_path, &paths.settings_file) {
                let _ = fs::remove_file(&tmp_path);
                return Err(CoreError::Io(format!(
                    "failed to replace {}: {second_err} (initial: {first_err})",
                    paths.settings_file.display()
                )));
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(CoreError::Io(format!(
                "failed to rename {}: {first_err}",
                tmp_path.display()
            )));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("squozi_settings_{name}_{stamp}_{seq}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn resolve_settings_paths_handles_installed_portable_and_velopack_current() {
        let root = temp_dir("paths");
        let app_data = root.join("AppData");
        let exe_installed = root.join("ProgramFiles").join("Squozi");
        fs::create_dir_all(&exe_installed).expect("mkdir installed");

        // 1. Standard Installed mode
        let installed = resolve_settings_paths_from(&exe_installed, Some(&app_data));
        assert_eq!(installed.mode, SettingsMode::Installed);
        assert_eq!(installed.settings_dir, app_data.join("Squozi"));
        assert_eq!(
            installed.settings_file,
            app_data.join("Squozi").join("settings.json")
        );

        // 2. Direct .portable in exe_dir
        let portable_dir = root.join("PortableDirect");
        fs::create_dir_all(&portable_dir).expect("mkdir portable");
        fs::write(portable_dir.join(".portable"), b"").expect("write .portable");
        let direct = resolve_settings_paths_from(&portable_dir, Some(&app_data));
        assert_eq!(direct.mode, SettingsMode::Portable);
        assert_eq!(direct.settings_dir, portable_dir);

        // 3. Velopack Portable layout: .portable in parent of `current\` -> settings stored in parent
        let velo_root = root.join("VeloPortable");
        let velo_current = velo_root.join("current");
        fs::create_dir_all(&velo_current).expect("mkdir current");
        fs::write(velo_root.join(".portable"), b"").expect("write parent .portable");
        let velo = resolve_settings_paths_from(&velo_current, Some(&app_data));
        assert_eq!(velo.mode, SettingsMode::Portable);
        assert_eq!(velo.settings_dir, velo_root);
        assert_eq!(velo.settings_file, velo_root.join("settings.json"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn atomic_save_backup_and_corrupt_json_recovery() {
        let dir = temp_dir("atomic");
        let paths = SettingsPaths::from_dir(SettingsMode::Portable, dir.clone());

        // Missing file -> defaults cleanly
        let initial = load_settings(&paths);
        assert!(!initial.recovered_from_backup);
        assert!(initial.warning.is_none());
        assert_eq!(initial.settings.accent_color, AccentColor::Teal);

        // Save custom settings twice so .bak is created
        let mut custom = AppSettings {
            theme_mode: ThemeMode::Dark,
            accent_color: AccentColor::Coral,
            surface_style: SurfaceStyle::Transparent,
            default_output_format: OutputFormat::Webp,
            ..AppSettings::default()
        };
        save_settings(&paths, &custom).expect("first save");
        custom.accent_color = AccentColor::Indigo;
        save_settings(&paths, &custom).expect("second save");
        assert!(paths.settings_file.exists());
        assert!(paths.backup_file.exists());
        assert!(!dir.join(SETTINGS_TEMP_FILENAME).exists());

        // Corrupt primary settings.json -> recovers from .bak (Coral)
        fs::write(&paths.settings_file, b"{ not valid json !!!").expect("corrupt primary");
        let recovered = load_settings(&paths);
        assert!(recovered.recovered_from_backup);
        assert!(recovered.warning.is_some());
        assert_eq!(recovered.settings.accent_color, AccentColor::Coral);
        assert_eq!(recovered.settings.theme_mode, ThemeMode::Dark);

        // Partial JSON missing newer fields -> #[serde(default)] fills missing values cleanly
        fs::write(&paths.settings_file, r#"{ "theme_mode": "Light" }"#).expect("write partial");
        let partial = load_settings(&paths);
        assert!(!partial.recovered_from_backup);
        assert_eq!(partial.settings.theme_mode, ThemeMode::Light);
        assert_eq!(partial.settings.accent_color, AccentColor::Teal);
        assert!(partial.settings.ambient_tint);
        assert!(partial.settings.auto_check_updates);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_settings_json_without_auto_check_updates_defaults_to_true() {
        let legacy_json = r#"{
            "theme_mode": "Dark",
            "accent_color": "Indigo",
            "surface_style": "Frosted",
            "ambient_tint": true,
            "canvas_tone": "DeepTinted",
            "preserve_folder_structure": true,
            "batch_workers": 2
        }"#;
        let parsed: AppSettings =
            serde_json::from_str(legacy_json).expect("deserialize legacy settings json");
        assert!(parsed.auto_check_updates);
        assert!(parsed.remember_window_bounds);
        assert_eq!(parsed.window_bounds, None);
        assert!(!parsed.open_output_after_batch);
        assert_eq!(parsed.existing_file_policy, ExistingFilePolicy::AutoRename);
        assert_eq!(parsed.theme_mode, ThemeMode::Dark);
        assert_eq!(parsed.accent_color, AccentColor::Indigo);
    }
}
