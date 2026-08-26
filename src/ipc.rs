use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock, OnceLock};
use std::time::Duration;

#[cfg(windows)]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
#[cfg(windows)]
use tokio_util::sync::CancellationToken;

use crate::service::MonitorData;

/// Pipe name; overridable via SYSMON_PIPE_NAME env var for testing
/// (lets a test service run alongside a real one).
pub fn pipe_name() -> &'static str {
    static PIPE: OnceLock<String> = OnceLock::new();
    PIPE.get_or_init(|| {
        std::env::var("SYSMON_PIPE_NAME").unwrap_or_else(|_| r"\\.\pipe\sysmon_ipc".to_string())
    })
}

/// Hard timeout for any single IPC round-trip. The UI thread must NEVER block.
pub const IPC_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Serialize, Deserialize)]
pub enum IpcRequest {
    GetSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcSnapshot {
    pub cpu_usage: Vec<f32>,
    pub cpu_brand: String,
    pub cpu_cores: u32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub gpu_usage: Option<f32>,
    pub gpu_memory_used: Option<u64>,
    pub gpu_memory_total: Option<u64>,
    pub network_sent: u64,
    pub network_received: u64,
    pub network_sent_rate: u64,
    pub network_recv_rate: u64,
    pub download_history: Vec<u64>,
    pub upload_history: Vec<u64>,
    pub daily_traffic: DailyTrafficDto,
    pub monthly_traffic: DailyTrafficDto,
    pub traffic_history_7d: Vec<DailyTrafficDto>,
    pub processes: Vec<ProcessInfoDto>,
    /// Live baselined usage (serde default keeps compat with older services).
    #[serde(default)]
    pub daily_usage: u64,
    #[serde(default)]
    pub daily_sent: u64,
    #[serde(default)]
    pub daily_recv: u64,
    #[serde(default)]
    pub monthly_usage: u64,
    #[serde(default)]
    pub monthly_sent: u64,
    #[serde(default)]
    pub monthly_recv: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyTrafficDto {
    pub date: String,
    pub total_sent: u64,
    pub total_received: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfoDto {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory: u64,
}

impl IpcSnapshot {
    pub fn from_monitor_data(d: &MonitorData) -> Self {
        IpcSnapshot {
            cpu_usage: d.cpu_usage.clone(),
            cpu_brand: d.cpu_brand.clone(),
            cpu_cores: d.cpu_cores,
            memory_used: d.memory_used,
            memory_total: d.memory_total,
            gpu_usage: d.gpu_usage,
            gpu_memory_used: d.gpu_memory_used,
            gpu_memory_total: d.gpu_memory_total,
            network_sent: d.network_sent,
            network_received: d.network_received,
            network_sent_rate: d.network_sent_rate,
            network_recv_rate: d.network_recv_rate,
            download_history: d.download_history.iter().copied().collect(),
            upload_history: d.upload_history.iter().copied().collect(),
            daily_traffic: DailyTrafficDto {
                date: d.daily_traffic.date.format("%Y-%m-%d").to_string(),
                total_sent: d.daily_traffic.total_sent,
                total_received: d.daily_traffic.total_received,
                total_bytes: d.daily_traffic.total_bytes,
            },
            monthly_traffic: DailyTrafficDto {
                date: d.monthly_traffic.date.format("%Y-%m-%d").to_string(),
                total_sent: d.monthly_traffic.total_sent,
                total_received: d.monthly_traffic.total_received,
                total_bytes: d.monthly_traffic.total_bytes,
            },
            traffic_history_7d: d.traffic_history_7d.iter().map(|t| DailyTrafficDto {
                date: t.date.format("%Y-%m-%d").to_string(),
                total_sent: t.total_sent,
                total_received: t.total_received,
                total_bytes: t.total_bytes,
            }).collect(),
            processes: d.processes.iter().map(|p| ProcessInfoDto {
                pid: p.pid,
                name: p.name.clone(),
                cpu_usage: p.cpu_usage,
                memory: p.memory,
            }).collect(),
            daily_usage: d.daily_usage,
            daily_sent: d.daily_sent,
            daily_recv: d.daily_recv,
            monthly_usage: d.monthly_usage,
            monthly_sent: d.monthly_sent,
            monthly_recv: d.monthly_recv,
        }
    }

    pub fn to_monitor_data(&self) -> MonitorData {
        let parse_date = |s: &str| {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .unwrap_or_else(|_| chrono::Utc::now().date_naive())
        };
        let mut download_history = std::collections::VecDeque::new();
        let mut upload_history = std::collections::VecDeque::new();
        for v in &self.download_history {
            download_history.push_back(*v);
        }
        for v in &self.upload_history {
            upload_history.push_back(*v);
        }
        MonitorData {
            cpu_usage: self.cpu_usage.clone(),
            cpu_brand: self.cpu_brand.clone(),
            cpu_cores: self.cpu_cores,
            memory_used: self.memory_used,
            memory_total: self.memory_total,
            gpu_usage: self.gpu_usage,
            gpu_memory_used: self.gpu_memory_used,
            gpu_memory_total: self.gpu_memory_total,
            network_sent: self.network_sent,
            network_received: self.network_received,
            network_sent_rate: self.network_sent_rate,
            network_recv_rate: self.network_recv_rate,
            download_history,
            upload_history,
            daily_traffic: crate::storage::DailyTraffic {
                date: parse_date(&self.daily_traffic.date),
                total_sent: self.daily_traffic.total_sent,
                total_received: self.daily_traffic.total_received,
                total_bytes: self.daily_traffic.total_bytes,
            },
            monthly_traffic: crate::storage::DailyTraffic {
                date: parse_date(&self.monthly_traffic.date),
                total_sent: self.monthly_traffic.total_sent,
                total_received: self.monthly_traffic.total_received,
                total_bytes: self.monthly_traffic.total_bytes,
            },
            traffic_history_7d: self.traffic_history_7d.iter().map(|t| crate::storage::DailyTraffic {
                date: parse_date(&t.date),
                total_sent: t.total_sent,
                total_received: t.total_received,
                total_bytes: t.total_bytes,
            }).collect(),
            processes: self.processes.iter().map(|p| crate::service::ProcessInfo {
                pid: p.pid,
                name: p.name.clone(),
                cpu_usage: p.cpu_usage,
                memory: p.memory,
            }).collect(),
            daily_usage: self.daily_usage,
            daily_sent: self.daily_sent,
            daily_recv: self.daily_recv,
            monthly_usage: self.monthly_usage,
            monthly_sent: self.monthly_sent,
            monthly_recv: self.monthly_recv,
        }
    }
}

/// Try to fetch a snapshot from a running SysMon service.
/// Hard-bounded by IPC_TIMEOUT — safe to call from any thread, but
/// callers on the UI thread should prefer the background probe pattern.
pub fn try_get_snapshot() -> Option<IpcSnapshot> {
    try_get_snapshot_timeout(IPC_TIMEOUT)
}

pub fn try_get_snapshot_timeout(timeout: Duration) -> Option<IpcSnapshot> {
    #[cfg(windows)]
    {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        let result = rt.block_on(async move {
            tokio::time::timeout(timeout, async {
                let mut client = ClientOptions::new().open(pipe_name()).ok()?;
                let req = serde_json::to_vec(&IpcRequest::GetSnapshot).ok()?;
                client.write_all(&req).await.ok()?;
                let mut buf = vec![0u8; 262_144];
                let n = client.read(&mut buf).await.ok()?;
                serde_json::from_slice(&buf[..n]).ok()
            })
            .await
            .ok()?
        });
        result
    }

    #[cfg(not(windows))]
    {
        let _ = timeout;
        None
    }
}

/// Check whether the SysMon service is reachable via IPC.
/// Intended to be called from a BACKGROUND thread only.
pub fn is_service_available() -> bool {
    try_get_snapshot().is_some()
}

/// Spawn the named-pipe server thread (used in service mode).
#[cfg(windows)]
pub fn start_ipc_server(
    data: Arc<RwLock<MonitorData>>,
    cancel: CancellationToken,
) -> Option<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("sysmon-ipc".to_string())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    tracing::error!("Failed to create IPC tokio runtime: {}", e);
                    return;
                }
            };

            rt.block_on(async move {
                let mut server = match ServerOptions::new()
                    .first_pipe_instance(true)
                    .create(pipe_name())
                {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::error!("Failed to create IPC pipe: {}", e);
                        return;
                    }
                };

                loop {
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            tracing::info!("IPC server shutting down");
                            break;
                        }
                        connected = server.connect() => {
                            if let Err(e) = connected {
                                tracing::error!("IPC connect failed: {}", e);
                                break;
                            }
                            if let Err(e) = handle_client(server, &data).await {
                                tracing::warn!("IPC client error: {}", e);
                            }
                            if cancel.is_cancelled() {
                                break;
                            }
                            match ServerOptions::new().first_pipe_instance(false).create(pipe_name()) {
                                Ok(s) => server = s,
                                Err(e) => {
                                    tracing::error!("Failed to recreate IPC pipe: {}", e);
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        })
        .ok()
}

#[cfg(windows)]
async fn handle_client(
    mut server: tokio::net::windows::named_pipe::NamedPipeServer,
    data: &Arc<RwLock<MonitorData>>,
) -> std::io::Result<()> {
    let mut buf = vec![0u8; 4096];
    let n = server.read(&mut buf).await?;
    let req: IpcRequest = serde_json::from_slice(&buf[..n])?;

    let resp = match req {
        IpcRequest::GetSnapshot => {
            let d = data.read().unwrap();
            IpcSnapshot::from_monitor_data(&d)
        }
    };

    let bytes = serde_json::to_vec(&resp)?;
    server.write_all(&bytes).await?;
    server.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snapshot_roundtrip() {
        let md = MonitorData::default();
        let snap = IpcSnapshot::from_monitor_data(&md);
        let json = serde_json::to_string(&snap).unwrap();
        let parsed: IpcSnapshot = serde_json::from_str(&json).unwrap();
        let back = parsed.to_monitor_data();
        assert_eq!(back.network_sent, md.network_sent);
        assert_eq!(back.cpu_cores, md.cpu_cores);
        assert_eq!(back.download_history.len(), 60);
    }

    #[test]
    fn test_probe_no_service_returns_quickly() {
        // No service running in test env: must return None well under IPC_TIMEOUT.
        let start = std::time::Instant::now();
        let result = try_get_snapshot();
        assert!(result.is_none());
        assert!(start.elapsed() < Duration::from_secs(5), "probe took too long: {:?}", start.elapsed());
    }
}