use std::sync::Mutex;
use std::time::{Duration, Instant};

struct GpuCache {
    time: Instant,
    usage: Option<f32>,
    memory_used: Option<u64>,
    memory_total: Option<u64>,
}

static GPU_CACHE: Mutex<Option<GpuCache>> = Mutex::new(None);

pub fn get_gpu_info() -> (Option<f32>, Option<u64>, Option<u64>) {
    #[cfg(target_os = "windows")]
    {
        {
            let cache = GPU_CACHE.lock().unwrap();
            if let Some(ref c) = *cache {
                if c.time.elapsed() < Duration::from_secs(2) {
                    return (c.usage, c.memory_used, c.memory_total);
                }
            }
        }

        let result = get_gpu_info_inner();

        let mut cache = GPU_CACHE.lock().unwrap();
        *cache = Some(GpuCache {
            time: Instant::now(),
            usage: result.0,
            memory_used: result.1,
            memory_total: result.2,
        });

        result
    }

    #[cfg(not(target_os = "windows"))]
    {
        (None, None, None)
    }
}

#[cfg(target_os = "windows")]
fn get_gpu_info_inner() -> (Option<f32>, Option<u64>, Option<u64>) {
    use std::process::Command;
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let output = Command::new("nvidia-smi")
        .args(&["--query-gpu=utilization.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let parts: Vec<&str> = stdout.trim().split(", ").collect();
            if parts.len() >= 3 {
                let usage = parts[0].parse::<f32>().ok();
                let mem_used = parts[1].parse::<u64>().ok().map(|v| v * 1024 * 1024);
                let mem_total = parts[2].parse::<u64>().ok().map(|v| v * 1024 * 1024);
                return (usage, mem_used, mem_total);
            }
        }
    }

    (None, None, None)
}
