use std::env;
use std::path::PathBuf;

fn env_path(name: &str) -> Option<PathBuf> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub fn home() -> PathBuf {
    #[cfg(windows)]
    {
        env_path("USERPROFILE").unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(not(windows))]
    {
        env_path("HOME")
            .or_else(|| env_path("USERPROFILE"))
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

pub fn data_dir() -> PathBuf {
    let path = env_path("AIPM_DATA_DIR").unwrap_or_else(|| {
        #[cfg(windows)]
        {
            let base = env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home().join("AppData").join("Local"));
            base.join("AIPlanMonitor")
        }
        #[cfg(target_os = "macos")]
        {
            home()
                .join("Library")
                .join("Application Support")
                .join("AIPlanMonitor")
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            home().join(".local").join("share").join("AIPlanMonitor")
        }
    });
    let _ = std::fs::create_dir_all(&path);
    path
}

pub fn db_path() -> PathBuf {
    data_dir().join("monitor.db")
}

pub fn secrets_path() -> PathBuf {
    data_dir().join("secrets.json")
}

pub fn codex_home() -> PathBuf {
    env_path("CODEX_HOME").unwrap_or_else(|| home().join(".codex"))
}

pub fn claude_home() -> PathBuf {
    env_path("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home().join(".claude"))
}

pub fn cursor_state_db() -> PathBuf {
    env_path("CURSOR_STATE_DB").unwrap_or_else(|| {
        #[cfg(windows)]
        {
            let appdata = env::var("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home().join("AppData").join("Roaming"));
            appdata
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb")
        }
        #[cfg(target_os = "macos")]
        {
            home()
                .join("Library")
                .join("Application Support")
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb")
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            home()
                .join(".config")
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb")
        }
    })
}
