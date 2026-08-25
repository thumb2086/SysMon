use crate::config::AlertConfig;

#[derive(Debug, Clone, PartialEq)]
pub enum AlertAction {
    None,
    Warning,
    CriticalWarning,
    Disconnect,
}

pub struct AlertManager {
    config: AlertConfig,
    daily_warning_sent: bool,
    daily_critical_sent: bool,
    monthly_warning_sent: bool,
    monthly_critical_sent: bool,
}

impl AlertManager {
    pub fn new(config: AlertConfig) -> Self {
        AlertManager {
            config,
            daily_warning_sent: false,
            daily_critical_sent: false,
            monthly_warning_sent: false,
            monthly_critical_sent: false,
        }
    }

    pub fn check_thresholds_with(
        &mut self,
        daily_usage: u64,
        daily_limit: u64,
        monthly_usage: u64,
        monthly_limit: u64,
        warning_pct: f64,
        critical_pct: f64,
    ) -> AlertAction {
        if !self.config.enabled {
            return AlertAction::None;
        }
        if daily_limit == 0 || monthly_limit == 0 {
            return AlertAction::None;
        }

        let daily_pct = daily_usage as f64 / daily_limit as f64;
        let monthly_pct = monthly_usage as f64 / monthly_limit as f64;

        // Check daily limits
        if daily_pct >= 1.0 && self.config.auto_disconnect_on_limit {
            self.send_notification("Daily traffic limit reached. Disconnecting...");
            return AlertAction::Disconnect;
        }

        if daily_pct >= critical_pct && !self.daily_critical_sent {
            self.send_notification("Daily traffic at critical level!");
            self.daily_critical_sent = true;
            return AlertAction::CriticalWarning;
        }

        if daily_pct >= warning_pct && !self.daily_warning_sent {
            self.send_notification("Daily traffic approaching limit");
            self.daily_warning_sent = true;
            return AlertAction::Warning;
        }

        // Check monthly limits
        if monthly_pct >= 1.0 && self.config.auto_disconnect_on_limit {
            self.send_notification("Monthly traffic limit reached. Disconnecting...");
            return AlertAction::Disconnect;
        }

        if monthly_pct >= critical_pct && !self.monthly_critical_sent {
            self.send_notification("Monthly traffic at critical level!");
            self.monthly_critical_sent = true;
            return AlertAction::CriticalWarning;
        }

        if monthly_pct >= warning_pct && !self.monthly_warning_sent {
            self.send_notification("Monthly traffic approaching limit");
            self.monthly_warning_sent = true;
            return AlertAction::Warning;
        }

        AlertAction::None
    }

    pub fn reset_daily_alerts(&mut self) {
        self.daily_warning_sent = false;
        self.daily_critical_sent = false;
    }

    pub fn reset_monthly_alerts(&mut self) {
        self.monthly_warning_sent = false;
        self.monthly_critical_sent = false;
    }

    fn send_notification(&self, message: &str) {
        if let Err(e) = notify_rust::Notification::new()
            .summary("SysMon")
            .body(message)
            .appname("SysMon")
            .show()
        {
            eprintln!("Failed to send notification: {}", e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> AlertManager {
        AlertManager::new(AlertConfig {
            enabled: true,
            notification_sound: false,
            auto_disconnect_on_limit: false,
        })
    }

    #[test]
    fn test_no_action_below_thresholds() {
        let mut m = manager();
        // 1GB of 5GB daily, 10GB of 100GB monthly
        let action = m.check_thresholds_with(
            1_073_741_824, 5 * 1_073_741_824,
            10_737_418_240, 100_000_000_000,
            0.8, 0.95,
        );
        assert_eq!(action, AlertAction::None);
    }

    #[test]
    fn test_warning_at_80_percent() {
        let mut m = manager();
        let action = m.check_thresholds_with(
            (4.0f64 * 1_073_741_824.0) as u64,
            (5.0f64 * 1_073_741_824.0) as u64,
            0, 100_000_000_000,
            0.8, 0.95,
        );
        assert_eq!(action, AlertAction::Warning);
        // Warning fires only once
        let again = m.check_thresholds_with(
            (4.0f64 * 1_073_741_824.0) as u64,
            (5.0f64 * 1_073_741_824.0) as u64,
            0, 100_000_000_000,
            0.8, 0.95,
        );
        assert_eq!(again, AlertAction::None);
    }

    #[test]
    fn test_critical_then_disconnect_disabled() {
        let mut m = manager();
        let daily = (5.0f64 * 1_073_741_824.0) as u64;
        let action = m.check_thresholds_with(daily, daily, 0, 100_000_000_000, 0.8, 0.95);
        assert_eq!(action, AlertAction::CriticalWarning);
    }

    #[test]
    fn test_monthly_critical() {
        let mut m = manager();
        let action = m.check_thresholds_with(
            0, 5 * 1_073_741_824,
            98_000_000_000u64, 100_000_000_000u64,
            0.8, 0.95,
        );
        assert_eq!(action, AlertAction::CriticalWarning);
    }

    #[test]
    fn test_disabled_alerts() {
        let mut m = AlertManager::new(AlertConfig {
            enabled: false,
            notification_sound: false,
            auto_disconnect_on_limit: false,
        });
        let action = m.check_thresholds_with(u64::MAX / 2, 1, u64::MAX / 2, 1, 0.8, 0.95);
        assert_eq!(action, AlertAction::None);
    }
}
