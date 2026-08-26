use std::sync::{Arc, RwLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use std::collections::VecDeque;
use crate::config::Config;
use crate::alerts::{AlertManager, AlertAction};
use crate::monitor::gpu;
use crate::monitor::memory;
use crate::monitor::network;
use crate::storage::{Database, TrafficRecord, DailyTraffic};
use chrono::Datelike;

const DB_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct MonitorData {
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
    pub download_history: VecDeque<u64>,
    pub upload_history: VecDeque<u64>,
    pub daily_traffic: DailyTraffic,
    pub monthly_traffic: DailyTraffic,
    pub traffic_history_7d: Vec<DailyTraffic>,
    pub processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory: u64,
}

impl Default for MonitorData {
    fn default() -> Self {
        let mut download_history = VecDeque::new();
        let mut upload_history = VecDeque::new();
        for _ in 0..60 {
            download_history.push_back(0);
            upload_history.push_back(0);
        }
        MonitorData {
            cpu_usage: Vec::new(),
            cpu_brand: String::new(),
            cpu_cores: 0,
            memory_used: 0,
            memory_total: 0,
            gpu_usage: None,
            gpu_memory_used: None,
            gpu_memory_total: None,
            network_sent: 0,
            network_received: 0,
            network_sent_rate: 0,
            network_recv_rate: 0,
            download_history,
            upload_history,
            daily_traffic: DailyTraffic::default(),
            monthly_traffic: DailyTraffic::default(),
            traffic_history_7d: Vec::new(),
            processes: Vec::new(),
        }
    }
}

pub enum DbRequest {
    InsertTraffic(TrafficRecord),
    GetDailyTraffic {
        date: chrono::NaiveDate,
        reply: mpsc::Sender<DailyTraffic>,
    },
    GetMonthlyTraffic {
        year: i32,
        month: u32,
        reply: mpsc::Sender<DailyTraffic>,
    },
    GetTrafficHistory {
        days: u32,
        reply: mpsc::Sender<Vec<DailyTraffic>>,
    },
    CleanupOldData {
        retention_days: u32,
    },
}

/// Query daily traffic with a timeout. Never blocks forever.
fn query_daily(db_tx: &mpsc::Sender<DbRequest>, date: chrono::NaiveDate) -> Option<DailyTraffic> {
    let (reply_tx, reply_rx) = mpsc::channel();
    db_tx.send(DbRequest::GetDailyTraffic { date, reply: reply_tx }).ok()?;
    reply_rx.recv_timeout(DB_TIMEOUT).ok()
}

fn query_monthly(db_tx: &mpsc::Sender<DbRequest>, year: i32, month: u32) -> Option<DailyTraffic> {
    let (reply_tx, reply_rx) = mpsc::channel();
    db_tx.send(DbRequest::GetMonthlyTraffic { year, month, reply: reply_tx }).ok()?;
    reply_rx.recv_timeout(DB_TIMEOUT).ok()
}

fn query_history(db_tx: &mpsc::Sender<DbRequest>, days: u32) -> Option<Vec<DailyTraffic>> {
    let (reply_tx, reply_rx) = mpsc::channel();
    db_tx.send(DbRequest::GetTrafficHistory { days, reply: reply_tx }).ok()?;
    reply_rx.recv_timeout(DB_TIMEOUT).ok()
}

pub struct MonitorService {
    pub data: Arc<RwLock<MonitorData>>,
    shutdown_tx: Option<mpsc::Sender<()>>,
    _monitor_thread: Option<thread::JoinHandle<()>>,
    _db_thread: Option<thread::JoinHandle<()>>,
}

impl MonitorService {
    pub fn new(config: Config) -> Self {
        let data = Arc::new(RwLock::new(MonitorData::default()));

        let (db_tx, db_rx) = mpsc::channel::<DbRequest>();

        let db_thread = thread::Builder::new()
            .name("sysmon-db".to_string())
            .spawn(move || {
                Self::db_thread_loop(db_rx);
            })
            .expect("failed to spawn DB thread");

        let data_clone = data.clone();
        let config_clone = Arc::new(RwLock::new(config));
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();

        let monitor_thread = thread::Builder::new()
            .name("sysmon-monitor".to_string())
            .spawn(move || {
                Self::monitor_loop(data_clone, config_clone, db_tx, shutdown_rx);
            })
            .expect("failed to spawn monitor thread");

        MonitorService {
            data,
            shutdown_tx: Some(shutdown_tx),
            _monitor_thread: Some(monitor_thread),
            _db_thread: Some(db_thread),
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }

    fn monitor_loop(
        data: Arc<RwLock<MonitorData>>,
        config: Arc<RwLock<Config>>,
        db_tx: mpsc::Sender<DbRequest>,
        shutdown_rx: mpsc::Receiver<()>,
    ) {
        let mut sys = sysinfo::System::new_all();
        let mut networks = sysinfo::Networks::new_with_refreshed_list();

        sys.refresh_cpu_all();
        // sysinfo needs two samples separated by an interval to compute usage
        thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        sys.refresh_cpu_all();

        let mut last_network_sent = 0u64;
        let mut last_network_recv = 0u64;
        let mut total_sent = 0u64;
        let mut total_recv = 0u64;
        let mut last_record_time = Instant::now();
        let mut last_cleanup = Instant::now();
        let mut tick_count: u64 = 0;

        let now = chrono::Utc::now();
        let today = now.date_naive();

        // Seed from DB with timeout — never blocks forever
        let seed_daily = query_daily(&db_tx, today)
            .map(|t| t.total_bytes)
            .unwrap_or(0);
        let mut seed_monthly = query_monthly(&db_tx, now.year(), now.month())
            .map(|t| t.total_bytes)
            .unwrap_or(0);
        let mut last_date = today;

        let (alert_cfg, thresholds) = {
            let cfg = config.read().unwrap();
            (
                cfg.alerts.clone(),
                (cfg.network.warning_threshold, cfg.network.critical_threshold),
            )
        };
        let mut alert_manager = AlertManager::new(alert_cfg);
        let mut last_alert_check = Instant::now();

        loop {
            if shutdown_rx.try_recv().is_ok() {
                tracing::info!("Monitor thread shutting down");
                break;
            }

            tick_count += 1;

            sys.refresh_cpu_all();
            let cpu_usage: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
            let cpu_brand = sys.cpus().first().map(|c| c.brand().to_string()).unwrap_or_default();
            let cpu_cores = sys.cpus().len() as u32;

            sys.refresh_memory();
            let (mem_used, mem_total) = memory::get_memory_info(&sys);

            let gpu_info = gpu::get_gpu_info();

            networks.refresh();
            let (net_sent, net_recv) = network::get_network_traffic(&networks);

            let sent_rate = net_sent.saturating_sub(last_network_sent);
            let recv_rate = net_recv.saturating_sub(last_network_recv);
            last_network_sent = net_sent;
            last_network_recv = net_recv;
            total_sent += sent_rate;
            total_recv += recv_rate;

            let now_date = chrono::Utc::now().date_naive();
            let date_changed = now_date != last_date;
            if date_changed {
                alert_manager.reset_daily_alerts();
                if (now_date.year(), now_date.month()) != (last_date.year(), last_date.month()) {
                    alert_manager.reset_monthly_alerts();
                    seed_monthly = query_monthly(&db_tx, now_date.year(), now_date.month())
                        .map(|t| t.total_bytes)
                        .unwrap_or(0);
                }
                last_date = now_date;
            }

            // ---- Update shared snapshot (single short-lived write lock, NO blocking calls inside) ----
            {
                let mut d = data.write().unwrap();
                d.cpu_usage = cpu_usage;
                d.cpu_brand = cpu_brand;
                d.cpu_cores = cpu_cores;
                d.memory_used = mem_used;
                d.memory_total = mem_total;
                d.gpu_usage = gpu_info.0;
                d.gpu_memory_used = gpu_info.1;
                d.gpu_memory_total = gpu_info.2;
                d.network_sent = total_sent;
                d.network_received = total_recv;
                d.network_sent_rate = sent_rate;
                d.network_recv_rate = recv_rate;

                d.download_history.push_back(recv_rate);
                d.upload_history.push_back(sent_rate);
                if d.download_history.len() > 60 { d.download_history.pop_front(); }
                if d.upload_history.len() > 60 { d.upload_history.pop_front(); }

                if tick_count.is_multiple_of(5) {
                    let mut procs: Vec<_> = sys.processes().iter().map(|(pid, p)| {
                        ProcessInfo {
                            pid: pid.as_u32(),
                            name: p.name().to_string_lossy().to_string(),
                            cpu_usage: p.cpu_usage(),
                            memory: p.memory(),
                        }
                    }).collect();
                    procs.sort_by(|a, b| b.cpu_usage.partial_cmp(&a.cpu_usage).unwrap_or(std::cmp::Ordering::Equal));
                    procs.truncate(50);
                    d.processes = procs;
                }
            } // ---- write lock released here ----

            // ---- Alert checks: outside the lock ----
            if last_alert_check.elapsed() >= Duration::from_secs(5) {
                last_alert_check = Instant::now();

                let live_daily = seed_daily + total_sent + total_recv;
                let live_monthly = seed_monthly + total_sent + total_recv;

                let (warn_pct, crit_pct) = thresholds;
                let action = alert_manager.check_thresholds_with(
                    live_daily,
                    config.read().unwrap().daily_limit_bytes(),
                    live_monthly,
                    config.read().unwrap().monthly_limit_bytes(),
                    warn_pct,
                    crit_pct,
                );

                if action == AlertAction::Disconnect {
                    if let Some(iface) = network::get_active_interface(&networks) {
                        tracing::warn!("Traffic limit reached, disconnecting interface: {}", iface);
                        let _ = network::disconnect_network(&iface);
                    }
                }
            }

            // ---- Periodic DB refresh: fire query with timeout, THEN take lock briefly ----
            if tick_count.is_multiple_of(5) {
                if let Some(traffic) = query_daily(&db_tx, now_date) {
                    data.write().unwrap().daily_traffic = traffic;
                }
                if let Some(history) = query_history(&db_tx, 7) {
                    data.write().unwrap().traffic_history_7d = history;
                }
            }

            if last_record_time.elapsed() >= Duration::from_secs(60) {
                let record = TrafficRecord {
                    timestamp: chrono::Utc::now().naive_utc(),
                    interface_name: "primary".to_string(),
                    bytes_sent: sent_rate,
                    bytes_received: recv_rate,
                    total_bytes: sent_rate + recv_rate,
                };
                let _ = db_tx.send(DbRequest::InsertTraffic(record));
                last_record_time = Instant::now();
                // Update seeds so live counters stay accurate after recording
                if let Some(t) = query_daily(&db_tx, now_date) {
                    data.write().unwrap().daily_traffic = t.clone();
                }
                if let Some(m) = query_monthly(&db_tx, now_date.year(), now_date.month()) {
                    seed_monthly = m.total_bytes;
                    data.write().unwrap().monthly_traffic = m;
                }
            }

            if last_cleanup.elapsed() >= Duration::from_secs(3600) {
                let cfg = config.read().unwrap();
                let _ = db_tx.send(DbRequest::CleanupOldData { retention_days: cfg.monitoring.data_retention_days });
                last_cleanup = Instant::now();
            }

            thread::sleep(Duration::from_secs(1));
        }
    }

    fn db_thread_loop(rx: mpsc::Receiver<DbRequest>) {
        let db = match Database::new() {
            Ok(db) => Some(db),
            Err(e) => {
                tracing::error!("Failed to open database: {}", e);
                None
            }
        };

        // CRITICAL: keep draining the channel even if DB failed to open,
        // otherwise senders block forever waiting for replies.
        while let Ok(request) = rx.recv() {
            match (&db, request) {
                (Some(db), DbRequest::InsertTraffic(record)) => {
                    db.insert_traffic(&record);
                }
                (Some(db), DbRequest::GetDailyTraffic { date, reply }) => {
                    let _ = reply.send(db.get_daily_traffic(date));
                }
                (Some(db), DbRequest::GetMonthlyTraffic { year, month, reply }) => {
                    let _ = reply.send(db.get_monthly_traffic(year, month));
                }
                (Some(db), DbRequest::GetTrafficHistory { days, reply }) => {
                    let _ = reply.send(db.get_traffic_history(days));
                }
                (Some(db), DbRequest::CleanupOldData { retention_days }) => {
                    db.cleanup_old_data(retention_days);
                }
                // DB unavailable: reply with empty defaults so callers never hang
                (None, DbRequest::InsertTraffic(_)) => {}
                (None, DbRequest::GetDailyTraffic { reply, .. }) => {
                    let _ = reply.send(DailyTraffic::default());
                }
                (None, DbRequest::GetMonthlyTraffic { reply, .. }) => {
                    let _ = reply.send(DailyTraffic::default());
                }
                (None, DbRequest::GetTrafficHistory { reply, .. }) => {
                    let _ = reply.send(Vec::new());
                }
                (None, DbRequest::CleanupOldData { .. }) => {}
            }
        }
        tracing::info!("DB thread shutting down");
    }
}