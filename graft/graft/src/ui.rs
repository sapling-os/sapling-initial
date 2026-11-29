use std::env;
use std::io::{self, IsTerminal, Write};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

const RESET: &str = "\x1b[0m";

// not all of these are used, but I figured better to provide them all and not need them:
pub const STEP_STYLE: &str = "\x1b[1;36m";
pub const ARROW_STYLE: &str = "\x1b[36m";
pub const SUCCESS_STYLE: &str = "\x1b[1;32m";
pub const WARN_STYLE: &str = "\x1b[1;33m";
pub const ERROR_STYLE: &str = "\x1b[1;31m";
pub const DETAIL_STYLE: &str = "\x1b[2m";

pub const HEADER_STYLE: &str = "\x1b[1;4m";
pub const SUBHEADER_STYLE: &str = "\x1b[1;37m";
pub const MUTED_STYLE: &str = "\x1b[90m";

pub const PATH_STYLE: &str = "\x1b[4;34m";
pub const CODE_STYLE: &str = "\x1b[35m";
pub const HIGHLIGHT_STYLE: &str = "\x1b[1;35m";

pub const PROMPT_STYLE: &str = "\x1b[1;34m";
pub const HINT_STYLE: &str = "\x1b[3;36m";
pub const DEBUG_STYLE: &str = "\x1b[2;35m";
pub const SKIPPED_STYLE: &str = "\x1b[9;90m";

pub const ERROR_BADGE: &str = "\x1b[1;37;41m";
pub const WARN_BADGE: &str = "\x1b[1;30;43m";
pub const INFO_BADGE: &str = "\x1b[1;30;46m";


#[derive(Clone, Copy)]
struct UiConfig {
    verbose: bool,
    quiet: bool,
    color: bool,
    live: bool,
}

static CONFIG: OnceLock<UiConfig> = OnceLock::new();

pub fn init(verbose: bool, quiet: bool) {
    let color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none();
    let live = io::stdout().is_terminal() && !verbose;
    let _ = CONFIG.set(UiConfig {
        verbose,
        quiet,
        color,
        live,
    });
}

fn config() -> UiConfig {
    CONFIG.get().copied().unwrap_or(UiConfig {
        verbose: false,
        quiet: false,
        color: false,
        live: false,
    })
}

pub fn verbose() -> bool {
    config().verbose
}

pub fn color_enabled() -> bool {
    config().color
}

pub fn live_progress_enabled() -> bool {
    config().live
}

pub fn paint(style: &str, text: &str) -> String {
    if config().color {
        format!("{style}{text}{RESET}")
    } else {
        text.to_string()
    }
}

pub fn step(message: impl AsRef<str>) {
    println!("{} {}", paint(STEP_STYLE, "==>"), message.as_ref());
}

pub fn substep(message: impl AsRef<str>) {
    println!("  {} {}", paint(ARROW_STYLE, "->"), message.as_ref());
}

pub fn success(message: impl AsRef<str>) {
    println!("  {} {}", paint(SUCCESS_STYLE, "ok"), message.as_ref());
}

pub fn detail(message: impl AsRef<str>) {
    if verbose() {
        println!("  {}", paint(DETAIL_STYLE, message.as_ref()));
    }
}

pub fn warn(message: impl AsRef<str>) {
    if config().quiet && !config().verbose {
        return;
    }

    eprintln!("{} {}", paint(WARN_STYLE, "warning:"), message.as_ref());
}

pub fn error(message: impl AsRef<str>) {
    eprintln!("{} {}", paint(ERROR_STYLE, "error:"), message.as_ref());
}

pub fn flush() {
    let _ = io::stdout().flush();
}

pub fn fmt_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;

    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn fmt_duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64();

    if seconds < 1.0 {
        format!("{}ms", duration.as_millis())
    } else if seconds < 60.0 {
        format!("{seconds:.1}s")
    } else {
        let minutes = duration.as_secs() / 60;
        let remainder = duration.as_secs() % 60;
        format!("{minutes}m{remainder:02}s")
    }
}

pub fn fmt_rate(bytes: u64, duration: Duration) -> String {
    let seconds = duration.as_secs_f64();

    if seconds <= 0.0 {
        return format!("{}/s", fmt_bytes(bytes));
    }

    format!("{}/s", fmt_bytes((bytes as f64 / seconds) as u64))
}

pub struct Progress {
    label: String,
    total: Option<u64>,
    started: Instant,
    last_render: Instant,
    live: bool,
    rendered: bool,
}

impl Progress {
    pub fn new(label: impl Into<String>, total: Option<u64>) -> Self {
        let live = live_progress_enabled();
        let label = label.into();

        if !live {
            substep(format!("{label}..."));
        }

        Self {
            label,
            total,
            started: Instant::now(),
            last_render: Instant::now(),
            live,
            rendered: false,
        }
    }

    pub fn update(&mut self, bytes: u64) {
        if !self.live {
            return;
        }

        if self.last_render.elapsed() < Duration::from_millis(100) {
            return;
        }

        self.last_render = Instant::now();
        self.rendered = true;

        let elapsed = self.started.elapsed();
        let rate = fmt_rate(bytes, elapsed);

        let line = match self.total {
            Some(total) if total > 0 => {
                let fraction = (bytes as f64 / total as f64).clamp(0.0, 1.0);
                let filled = (fraction * 24.0).round() as usize;
                let bar = format!(
                    "{}{}",
                    "#".repeat(filled.min(24)),
                    "-".repeat(24usize.saturating_sub(filled))
                );
                format!(
                    "{} [{}] {} / {} ({:.0}%, {})",
                    self.label,
                    bar,
                    fmt_bytes(bytes),
                    fmt_bytes(total),
                    fraction * 100.0,
                    rate
                )
            }
            _ => format!(
                "{} {} ({}, {})",
                self.label,
                fmt_bytes(bytes),
                rate,
                fmt_duration(elapsed)
            ),
        };

        print!("\r\x1b[2K  {} {}", paint(ARROW_STYLE, "->"), line);
        let _ = io::stdout().flush();
    }

    pub fn finish(mut self, bytes: u64) {
        let elapsed = self.started.elapsed();

        if self.live {
            if self.rendered {
                print!("\r\x1b[2K");
                let _ = io::stdout().flush();
            }
            self.rendered = false;
        }

        success(format!(
            "{} ({} in {}, {})",
            self.label,
            fmt_bytes(bytes),
            fmt_duration(elapsed),
            fmt_rate(bytes, elapsed)
        ));
    }

    pub fn abort(mut self) {
        if self.live && self.rendered {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
        self.rendered = false;
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        if self.live && self.rendered {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
    }
}

pub struct Spinner {
    label: String,
    started: Instant,
    last_render: Instant,
    frame: usize,
    live: bool,
    rendered: bool,
}

impl Spinner {
    pub fn new(label: impl Into<String>) -> Self {
        let live = live_progress_enabled();
        let label = label.into();

        if !live {
            substep(format!("{label}..."));
        }

        Self {
            label,
            started: Instant::now(),
            last_render: Instant::now() - Duration::from_millis(250),
            frame: 0,
            live,
            rendered: false,
        }
    }

    pub fn tick(&mut self) {
        if !self.live {
            return;
        }

        if self.last_render.elapsed() < Duration::from_millis(100) {
            return;
        }

        const FRAMES: [&str; 4] = ["|", "/", "-", "\\"];

        self.last_render = Instant::now();
        self.rendered = true;

        let frame = FRAMES[self.frame % FRAMES.len()];
        self.frame = self.frame.wrapping_add(1);

        print!(
            "\r\x1b[2K  {} {} {} ({})",
            paint(ARROW_STYLE, "->"),
            frame,
            self.label,
            fmt_duration(self.started.elapsed())
        );
        let _ = io::stdout().flush();
    }

    pub fn finish(mut self) {
        if self.live && self.rendered {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
        self.rendered = false;
    }

    pub fn abort(mut self) {
        if self.live && self.rendered {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
        self.rendered = false;
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        if self.live && self.rendered {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
    }
}

pub fn with_spinner<T, E>(
    label: impl Into<String>,
    f: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    if !live_progress_enabled() {
        return f();
    }

    let label = label.into();
    let done = Arc::new(AtomicBool::new(false));
    let failed = Arc::new(AtomicBool::new(false));

    let thread_done = Arc::clone(&done);
    let thread_failed = Arc::clone(&failed);

    let handle = thread::spawn(move || {
        let mut spinner = Spinner::new(label);

        while !thread_done.load(Ordering::Relaxed) {
            spinner.tick();
            thread::sleep(Duration::from_millis(100));
        }

        if thread_failed.load(Ordering::Relaxed) {
            spinner.abort();
        } else {
            spinner.finish();
        }
    });

    let result = f();

    if result.is_err() {
        failed.store(true, Ordering::Relaxed);
    }
    done.store(true, Ordering::Relaxed);

    let _ = handle.join();

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes() {
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1024), "1.0 KiB");
        assert_eq!(fmt_bytes(1024 * 1024), "1.0 MiB");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(fmt_duration(Duration::from_millis(250)), "250ms");
        assert_eq!(fmt_duration(Duration::from_millis(1500)), "1.5s");
        assert_eq!(fmt_duration(Duration::from_secs(65)), "1m05s");
    }
}


