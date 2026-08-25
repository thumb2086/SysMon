use std::ffi::OsString;
use std::time::Duration;

use windows_service::define_windows_service;
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
    ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_dispatcher;

use tokio_util::sync::CancellationToken;

define_windows_service!(ffi_service_main, service_main);

fn service_main(args: Vec<OsString>) {
    if let Err(e) = run_service(args) {
        tracing::error!("SysMon service error: {}", e);
    }
}

fn set_status(
    handle: &windows_service::service_control_handler::ServiceStatusHandle,
    state: ServiceState,
    controls: ServiceControlAccept,
    wait_hint: Duration,
) -> windows_service::Result<()> {
    handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: controls,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint,
        process_id: None,
    })
}

fn run_service(_args: Vec<OsString>) -> windows_service::Result<()> {
    let (shutdown_tx, shutdown_rx) = std::sync::mpsc::channel::<()>();
    let shutdown_tx = std::sync::Mutex::new(Some(shutdown_tx));

    let status_handle = service_control_handler::register("SysMon", move |event| match event {
        ServiceControl::Stop => {
            if let Ok(mut guard) = shutdown_tx.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;

    tracing::info!("SysMon service starting");
    set_status(
        &status_handle,
        ServiceState::StartPending,
        ServiceControlAccept::empty(),
        Duration::from_secs(10),
    )?;

    let config = crate::config::Config::load();
    let mut monitor = crate::service::MonitorService::new(config);

    let cancel = CancellationToken::new();
    #[cfg(windows)]
    let ipc_thread = crate::ipc::start_ipc_server(monitor.data.clone(), cancel.clone());
    #[cfg(not(windows))]
    let _ = cancel;

    set_status(
        &status_handle,
        ServiceState::Running,
        ServiceControlAccept::STOP,
        Duration::default(),
    )?;
    tracing::info!("SysMon service running");

    // Block until SCM asks us to stop.
    let _ = shutdown_rx.recv();

    tracing::info!("SysMon service stopping");
    set_status(
        &status_handle,
        ServiceState::StopPending,
        ServiceControlAccept::empty(),
        Duration::from_secs(5),
    )?;

    monitor.shutdown();
    cancel.cancel();
    if let Some(handle) = ipc_thread {
        let _ = handle.join();
    }

    set_status(
        &status_handle,
        ServiceState::Stopped,
        ServiceControlAccept::empty(),
        Duration::default(),
    )?;
    tracing::info!("SysMon service stopped");

    Ok(())
}

#[cfg(windows)]
pub fn start() -> windows_service::Result<()> {
    service_dispatcher::start("SysMon", ffi_service_main)
}
