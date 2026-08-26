//! One-off helper: reset a SysMon traffic database by path.
//! Usage: reset_db.exe <path-to-sysmon.db>
fn main() {
    let path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("usage: reset_db <path-to-sysmon.db>");
            std::process::exit(1);
        }
    };
    let conn = match rusqlite::Connection::open(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cannot open {}: {}", path, e);
            std::process::exit(1);
        }
    };
    match conn.execute_batch("DELETE FROM traffic; DELETE FROM daily_stats;") {
        Ok(_) => println!("RESET OK: {}", path),
        Err(e) => {
            eprintln!("reset failed: {}", e);
            std::process::exit(1);
        }
    }
}
