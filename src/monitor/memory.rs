use sysinfo::System;

pub fn get_memory_info(sys: &System) -> (u64, u64) {
    let used = sys.used_memory();
    let total = sys.total_memory();
    (used, total)
}
