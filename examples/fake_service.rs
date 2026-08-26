//! Simulates the background service: monitor + IPC server, without SCM.
//! Usage: cargo run --example fake_service
use sysmon::ipc;
use sysmon::service::MonitorService;

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    tracing::info!("fake service starting");
    let config = sysmon::config::Config::load();
    let mut monitor = MonitorService::new(config);

    let cancel = tokio_util::sync::CancellationToken::new();
    tracing::info!("fake service pipe: {}", sysmon::ipc::pipe_name());
    let handle = ipc::start_ipc_server(monitor.data.clone(), cancel.clone());
    tracing::info!("fake service IPC server up");

    if let Some(h) = handle {
        let _ = h.join();
    }
    monitor.shutdown();
}
