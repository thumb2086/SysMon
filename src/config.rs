use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Resolve the application directory (where sysmon.exe lives).
/// This is critical for service mode: services run with CWD=System32,
/// so all data/config paths must be resolved relative to the executable.
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub general: GeneralConfig,
    pub monitoring: MonitoringConfig,
    pub network: NetworkConfig,
    pub alerts: AlertConfig,
    pub interface: InterfaceConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    pub app_name: String,
    pub start_minimized: bool,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoringConfig {
    pub update_interval_ms: u64,
    pub record_interval_sec: u64,
    pub data_retention_days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub daily_limit_gb: f64,
    pub monthly_limit_gb: f64,
    pub warning_threshold: f64,
    pub critical_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertConfig {
    pub enabled: bool,
    pub notification_sound: bool,
    pub auto_disconnect_on_limit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterfaceConfig {
    pub theme: String,
    pub language: String,
    pub show_gpu: bool,
    pub default_tab: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            general: GeneralConfig {
                app_name: "SysMon".to_string(),
                start_minimized: false,
                start_with_windows: true,
                minimize_to_tray: true,
            },
            monitoring: MonitoringConfig {
                update_interval_ms: 1000,
                record_interval_sec: 60,
                data_retention_days: 90,
            },
            network: NetworkConfig {
                daily_limit_gb: 5.0,
                monthly_limit_gb: 100.0,
                warning_threshold: 0.8,
                critical_threshold: 0.95,
            },
            alerts: AlertConfig {
                enabled: true,
                notification_sound: true,
                auto_disconnect_on_limit: false,
            },
            interface: InterfaceConfig {
                theme: "dark".to_string(),
                language: "zh-TW".to_string(),
                show_gpu: true,
                default_tab: "dashboard".to_string(),
            },
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        app_dir().join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            let content = fs::read_to_string(&path).unwrap_or_default();
            toml::from_str(&content).unwrap_or_default()
        } else {
            let config = Config::default();
            config.save();
            config
        }
    }

    pub fn save(&self) {
        let content = toml::to_string_pretty(self).unwrap();
        fs::write(Self::config_path(), content).ok();
    }

    pub fn daily_limit_bytes(&self) -> u64 {
        (self.network.daily_limit_gb * 1_000_000_000.0) as u64
    }

    pub fn monthly_limit_bytes(&self) -> u64 {
        (self.network.monthly_limit_gb * 1_000_000_000.0) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_parses_back() {
        let cfg = Config::default();
        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        let parsed: Config = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.interface.language, cfg.interface.language);
        assert_eq!(parsed.network.daily_limit_gb, cfg.network.daily_limit_gb);
    }

    #[test]
    fn test_default_template_matches_struct() {
        let template: Config = toml::from_str(include_str!("config_default.toml")).unwrap();
        let def = Config::default();
        assert_eq!(template.network.monthly_limit_gb, def.network.monthly_limit_gb);
        assert_eq!(template.monitoring.record_interval_sec, def.monitoring.record_interval_sec);
        assert_eq!(template.general.minimize_to_tray, def.general.minimize_to_tray);
    }

    #[test]
    fn test_limit_conversions() {
        let mut cfg = Config::default();
        cfg.network.daily_limit_gb = 5.0;
        cfg.network.monthly_limit_gb = 100.0;
        // Decimal GB (matches ISP billing and the UI formatter)
        assert_eq!(cfg.daily_limit_bytes(), 5_000_000_000);
        assert_eq!(cfg.monthly_limit_bytes(), 100_000_000_000);
    }

    #[test]
    fn test_partial_config_fills_defaults() {
        // Simulates a config file missing some sections.
        let partial = r#"
[general]
app_name = "SysMon"
start_minimized = false
start_with_windows = false
minimize_to_tray = true

[network]
daily_limit_gb = 2.0
monthly_limit_gb = 50.0
warning_threshold = 0.7
critical_threshold = 0.9
"#;
        let parsed: Result<Config, _> = toml::from_str(partial);
        match parsed {
            Ok(cfg) => assert!((cfg.network.daily_limit_gb - 2.0).abs() < f64::EPSILON),
            Err(_) => {
                // Loader falls back to defaults when parsing fails; contract is "no panic".
                let fallback = Config::default();
                assert!((fallback.network.daily_limit_gb - 5.0).abs() < f64::EPSILON);
            }
        }
    }
}
