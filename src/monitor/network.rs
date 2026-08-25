use sysinfo::Networks;

pub fn get_network_traffic(networks: &Networks) -> (u64, u64) {
    let mut sent = 0u64;
    let mut received = 0u64;

    for (_name, data) in networks.iter() {
        sent += data.total_transmitted();
        received += data.total_received();
    }

    (sent, received)
}

fn is_loopback_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("loopback") || lower == "lo" || lower.contains("bluetooth")
}

/// Find the first non-loopback interface that has carried traffic this tick.
pub fn get_active_interface(networks: &Networks) -> Option<String> {
    networks
        .iter()
        .filter(|(name, _)| !is_loopback_name(name))
        .find(|(_, data)| data.received() > 0 || data.transmitted() > 0)
        .map(|(name, _)| name.clone())
}

pub fn disconnect_network(interface: &str) -> bool {
    use std::process::Command;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        Command::new("netsh")
            .args(&["interface", "set", "interface", &format!("name={}", interface), "admin=disabled"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[cfg(not(target_os = "windows"))]
    {
        Command::new("ip")
            .args(&["link", "set", interface, "down"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

pub fn reconnect_network(interface: &str) -> bool {
    use std::process::Command;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        Command::new("netsh")
            .args(&["interface", "set", "interface", &format!("name={}", interface), "admin=enabled"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[cfg(not(target_os = "windows"))]
    {
        Command::new("ip")
            .args(&["link", "set", interface, "up"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}
