use rusqlite::{Connection, params};
use chrono::{NaiveDate, NaiveDateTime, Utc};

pub struct Database {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct TrafficRecord {
    pub timestamp: NaiveDateTime,
    pub interface_name: String,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DailyTraffic {
    pub date: NaiveDate,
    pub total_sent: u64,
    pub total_received: u64,
    pub total_bytes: u64,
}

impl Default for DailyTraffic {
    fn default() -> Self {
        DailyTraffic {
            date: Utc::now().date_naive(),
            total_sent: 0,
            total_received: 0,
            total_bytes: 0,
        }
    }
}

impl Database {
    pub fn new() -> Result<Self, rusqlite::Error> {
        let path = crate::config::app_dir().join("data");
        std::fs::create_dir_all(&path).ok();

        let conn = Connection::open(path.join("sysmon.db"))?;
        let db = Database { conn };
        db.init_tables();
        Ok(db)
    }

    fn init_tables(&self) {
        if let Err(e) = self.conn.execute_batch("
            CREATE TABLE IF NOT EXISTS traffic (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp DATETIME NOT NULL,
                interface_name TEXT,
                bytes_sent INTEGER,
                bytes_received INTEGER,
                total_bytes INTEGER
            );

            CREATE INDEX IF NOT EXISTS idx_traffic_timestamp
            ON traffic(timestamp);

            CREATE TABLE IF NOT EXISTS daily_stats (
                date DATE PRIMARY KEY,
                total_sent INTEGER,
                total_received INTEGER,
                total_bytes INTEGER
            );
        ") {
            tracing::error!("Failed to init DB tables: {}", e);
        }
    }

    pub fn insert_traffic(&self, record: &TrafficRecord) {
        if let Err(e) = self.conn.execute(
            "INSERT INTO traffic (timestamp, interface_name, bytes_sent, bytes_received, total_bytes)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                record.timestamp.to_string(),
                record.interface_name,
                record.bytes_sent,
                record.bytes_received,
                record.total_bytes
            ],
        ) {
            tracing::error!("Failed to insert traffic record: {}", e);
        }
    }

    pub fn get_daily_traffic(&self, date: NaiveDate) -> DailyTraffic {
        let mut stmt = match self.conn.prepare(
            "SELECT COALESCE(SUM(bytes_sent), 0), COALESCE(SUM(bytes_received), 0), COALESCE(SUM(total_bytes), 0)
             FROM traffic WHERE DATE(timestamp) = ?1"
        ) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("Failed to prepare daily traffic query: {}", e);
                return DailyTraffic { date, ..Default::default() };
            }
        };

        let date_str = date.format("%Y-%m-%d").to_string();
        let result = stmt.query_row(params![date_str], |row| {
            Ok((
                row.get::<_, u64>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, u64>(2)?
            ))
        }).unwrap_or((0, 0, 0));

        DailyTraffic {
            date,
            total_sent: result.0,
            total_received: result.1,
            total_bytes: result.2,
        }
    }

    pub fn get_monthly_traffic(&self, year: i32, month: u32) -> DailyTraffic {
        let date = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(|| Utc::now().date_naive());

        let mut stmt = match self.conn.prepare(
            "SELECT COALESCE(SUM(bytes_sent), 0), COALESCE(SUM(bytes_received), 0), COALESCE(SUM(total_bytes), 0)
             FROM traffic WHERE strftime('%Y', timestamp) = ?1 AND strftime('%m', timestamp) = ?2"
        ) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("Failed to prepare monthly traffic query: {}", e);
                return DailyTraffic { date, ..Default::default() };
            }
        };

        let month_str = format!("{:02}", month);
        let result = stmt.query_row(params![year.to_string(), month_str], |row| {
            Ok((
                row.get::<_, u64>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, u64>(2)?
            ))
        }).unwrap_or((0, 0, 0));

        DailyTraffic {
            date,
            total_sent: result.0,
            total_received: result.1,
            total_bytes: result.2,
        }
    }

    pub fn get_traffic_history(&self, days: u32) -> Vec<DailyTraffic> {
        let today = Utc::now().date_naive();
        let mut history = Vec::new();

        for i in 0..days {
            let date = today - chrono::Duration::days(i as i64);
            history.push(self.get_daily_traffic(date));
        }

        history.reverse();
        history
    }

    pub fn cleanup_old_data(&self, retention_days: u32) {
        let cutoff = Utc::now().date_naive() - chrono::Duration::days(retention_days as i64);
        let cutoff_str = cutoff.format("%Y-%m-%d").to_string();
        if let Err(e) = self.conn.execute(
            "DELETE FROM traffic WHERE DATE(timestamp) < ?1",
            params![cutoff_str],
        ) {
            tracing::error!("Failed to cleanup old data: {}", e);
        }
    }

    /// Clear ALL recorded traffic. Works even while another process
    /// (the service) has the DB open — SQLite serializes the write.
    pub fn reset_all(&self) {
        if let Err(e) = self.conn.execute_batch("DELETE FROM traffic; DELETE FROM daily_stats;") {
            tracing::error!("Failed to reset database: {}", e);
        } else {
            tracing::info!("Traffic database reset");
        }
    }
}
