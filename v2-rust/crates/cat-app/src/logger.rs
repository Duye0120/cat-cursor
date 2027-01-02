//! Lightweight thread-safe rolling local logger + global panic hook for `catcursor-v2.exe`.
//! - Writes to `<exe_dir>/catcursor-v2.log` with millisecond local timestamps.
//! - Rolls automatically at `1 MB` -> `catcursor-v2.log.1` (total <= 2 MB).
//! - Zero external dependencies; designed strictly for edge-triggered state logs (never per-frame!).

use std::backtrace::Backtrace;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const MAX_LOG_BYTES: u64 = 1024 * 1024; // 1 MB

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

extern "system" {
    fn GetLocalTime(lp_system_time: *mut SystemTime);
}

fn timestamp_now() -> String {
    let mut st = SystemTime::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.year, st.month, st.day, st.hour, st.minute, st.second, st.milliseconds
    )
}

pub struct RollingLogger {
    path: PathBuf,
    backup_path: PathBuf,
    max_bytes: u64,
    inner: Mutex<LogState>,
}

struct LogState {
    file: Option<File>,
    cur_bytes: u64,
}

impl RollingLogger {
    pub fn open_at(path: PathBuf, max_bytes: u64) -> Self {
        let backup_path = PathBuf::from(format!("{}.1", path.display()));
        let cur_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        Self {
            path,
            backup_path,
            max_bytes: max_bytes.max(1024),
            inner: Mutex::new(LogState { file, cur_bytes }),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn log_line(&self, tag: &str, msg: &str) {
        self.write_raw(&format!("[{}] [{}] {}\r\n", timestamp_now(), tag, msg), false);
    }

    pub fn log_fatal(&self, tag: &str, msg: &str) {
        self.write_raw(&format!("[{}] [{}] {}\r\n", timestamp_now(), tag, msg), true);
    }

    fn write_raw(&self, line: &str, force_flush: bool) {
        let bytes = line.as_bytes();
        let Ok(mut st) = self.inner.lock() else {
            return;
        };
        if st.cur_bytes + bytes.len() as u64 > self.max_bytes {
            st.file.take();
            let _ = fs::remove_file(&self.backup_path);
            let _ = fs::rename(&self.path, &self.backup_path);
            st.file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&self.path)
                .ok();
            st.cur_bytes = 0;
        }
        if st.file.is_none() {
            st.file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .ok();
        }
        let mut wrote = false;
        if let Some(f) = st.file.as_mut() {
            if f.write_all(bytes).is_ok() {
                wrote = true;
                let _ = f.flush();
                if force_flush {
                    let _ = f.sync_data();
                }
            }
        }
        if wrote {
            st.cur_bytes += bytes.len() as u64;
        }
    }
}

static GLOBAL_LOGGER: OnceLock<RollingLogger> = OnceLock::new();

/// Computes default log path `<exe_dir>/catcursor-v2.log`.
pub fn default_log_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("catcursor-v2.log");
        }
    }
    PathBuf::from("catcursor-v2.log")
}

/// Initializes the global rolling logger once and installs the global panic hook.
pub fn init_global_logger() -> &'static RollingLogger {
    GLOBAL_LOGGER.get_or_init(|| {
        let logger = RollingLogger::open_at(default_log_path(), MAX_LOG_BYTES);
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            let bt = Backtrace::force_capture();
            if let Some(gl) = GLOBAL_LOGGER.get() {
                gl.log_fatal(
                    "PANIC",
                    &format!("location={loc} message={payload}\r\nbacktrace:\r\n{bt}"),
                );
            }
            prev_hook(info);
        }));
        logger
    })
}

pub fn log_event(tag: &str, msg: &str) {
    if let Some(gl) = GLOBAL_LOGGER.get() {
        gl.log_line(tag, msg);
    }
}

pub fn log_path() -> PathBuf {
    GLOBAL_LOGGER
        .get()
        .map(|l| l.path().to_path_buf())
        .unwrap_or_else(default_log_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_logger_writes_and_rotates_past_limit() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "catcursor_log_test_{}_{}",
            std::process::id(),
            timestamp_now().replace([' ', ':', '.'], "_")
        ));
        let _ = fs::create_dir_all(&tmp_dir);
        let log_file = tmp_dir.join("catcursor-v2.log");
        let backup = tmp_dir.join("catcursor-v2.log.1");

        // Use a small 2KB limit to verify rollover deterministically (same code path as 1MB).
        let logger = RollingLogger::open_at(log_file.clone(), 2048);
        let payload = "x".repeat(300);
        for i in 0..12 {
            logger.log_line("TEST", &format!("entry={i} data={payload}"));
        }

        let main_len = fs::metadata(&log_file).map(|m| m.len()).unwrap_or(0);
        let bak_len = fs::metadata(&backup).map(|m| m.len()).unwrap_or(0);
        assert!(main_len > 0 && main_len <= 2048, "main_len={main_len}");
        assert!(bak_len > 0 && bak_len <= 2048, "bak_len={bak_len}");

        let content = fs::read_to_string(&log_file).expect("read active log");
        assert!(content.contains("[TEST] entry=11"));

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
