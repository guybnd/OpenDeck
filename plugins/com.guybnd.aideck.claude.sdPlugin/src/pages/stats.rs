//! fork: PC stats page data. GPU from `nvidia-smi` in loop mode (one child process, a line per
//! second, only while the page shows), CPU and RAM from Win32 (GetSystemTimes,
//! GlobalMemoryStatusEx). History for the sparklines is kept for an hour.

use std::collections::VecDeque;
use std::io::BufRead;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// One nvidia-smi line.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gpu {
	pub temp_c: f32,
	pub load_pct: f32,
	pub vram_used_mib: f32,
	pub vram_total_mib: f32,
	pub power_w: Option<f32>,
	pub power_limit_w: Option<f32>,
}

/// What the page shows.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
	pub gpu: Option<Gpu>,
	/// nvidia-smi isn't there (or failed): GPU keys say so.
	pub no_gpu: bool,
	pub cpu_pct: Option<f32>,
	/// (used, total) bytes.
	pub ram: Option<(u64, u64)>,
	/// (age from now, value) samples inside the sparkline window, oldest first.
	pub gpu_history: Vec<(Duration, f32)>,
	pub cpu_history: Vec<(Duration, f32)>,
	pub window: Duration,
}

/// Sparkline windows (big knob turn).
pub const WINDOWS: [Duration; 3] = [
	Duration::from_secs(60),
	Duration::from_secs(600),
	Duration::from_secs(3600),
];

pub fn window_label(window: Duration) -> &'static str {
	match window.as_secs() {
		0..=60 => "1m",
		61..=600 => "10m",
		_ => "1h",
	}
}

/// Temperature colour: green below 75 °C, amber below 83 °C, red above.
pub fn temp_level(temp_c: f32) -> Level {
	if temp_c < 75.0 {
		Level::Ok
	} else if temp_c < 83.0 {
		Level::Warm
	} else {
		Level::Hot
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
	Ok,
	Warm,
	Hot,
}

/// Columns asked of nvidia-smi, in order.
pub const QUERY: &str =
	"temperature.gpu,utilization.gpu,memory.used,memory.total,power.draw,power.limit";

fn num(field: &str) -> Option<f32> {
	let f = field.trim().trim_end_matches(['W', '%']).trim();
	f.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Parse one `--format=csv,noheader,nounits` line. Fields may be `[N/A]` (power on some cards).
pub fn parse_smi_line(line: &str) -> Option<Gpu> {
	let fields: Vec<&str> = line.split(',').collect();
	if fields.len() < 4 {
		return None;
	}
	Some(Gpu {
		temp_c: num(fields[0])?,
		load_pct: num(fields[1])?,
		vram_used_mib: num(fields[2])?,
		vram_total_mib: num(fields[3])?,
		power_w: fields.get(4).and_then(|f| num(f)),
		power_limit_w: fields.get(5).and_then(|f| num(f)),
	})
}

/// Whole GB for a total ("24", "64"); totals read a little under their marketing size.
pub fn total_gb(bytes_or_gib: f64) -> String {
	format!("{}", bytes_or_gib.round() as u64)
}

/// History buffer: (when, value), at most an hour.
#[derive(Default)]
struct Series(VecDeque<(Instant, f32)>);

impl Series {
	fn push(&mut self, at: Instant, v: f32) {
		self.0.push_back((at, v));
		while self
			.0
			.front()
			.is_some_and(|(t, _)| at.saturating_duration_since(*t) > WINDOWS[2])
		{
			self.0.pop_front();
		}
	}
	fn within(&self, now: Instant, window: Duration) -> Vec<(Duration, f32)> {
		self.0
			.iter()
			.map(|(t, v)| (now.saturating_duration_since(*t), *v))
			.filter(|(age, _)| *age <= window)
			.collect()
	}
}

/// Average `samples` (age, value) into `buckets` columns across `window`, oldest first.
/// Empty columns are None (the page wasn't showing then).
pub fn buckets(samples: &[(Duration, f32)], window: Duration, buckets: usize) -> Vec<Option<f32>> {
	let mut sum = vec![0f32; buckets];
	let mut count = vec![0u32; buckets];
	let w = window.as_secs_f32().max(1.0);
	for (age, v) in samples {
		let pos = 1.0 - age.as_secs_f32() / w;
		let i = ((pos * buckets as f32) as usize).min(buckets - 1);
		sum[i] += v;
		count[i] += 1;
	}
	sum.iter()
		.zip(count)
		.map(|(s, c)| (c > 0).then(|| s / c as f32))
		.collect()
}

struct State {
	gpu: Option<Gpu>,
	gpu_at: Option<Instant>,
	no_gpu: bool,
	cpu: Option<f32>,
	ram: Option<(u64, u64)>,
	gpu_hist: Series,
	cpu_hist: Series,
	/// Last (idle, kernel, user) times.
	cpu_prev: Option<(u64, u64, u64)>,
}

static STATE: Mutex<State> = Mutex::new(State {
	gpu: None,
	gpu_at: None,
	no_gpu: false,
	cpu: None,
	ram: None,
	gpu_hist: Series(VecDeque::new()),
	cpu_hist: Series(VecDeque::new()),
	cpu_prev: None,
});
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static CHILD: Mutex<Option<std::process::Child>> = Mutex::new(None);

pub fn cycle_window(ticks: i64) {
	let n = WINDOWS.len() as i64;
	let at = WINDOW.load(Ordering::Relaxed) as i64;
	WINDOW.store(
		(at + ticks.signum()).rem_euclid(n) as usize,
		Ordering::Relaxed,
	);
}

pub fn snapshot() -> Snapshot {
	let now = Instant::now();
	let window = WINDOWS[WINDOW.load(Ordering::Relaxed) % WINDOWS.len()];
	let s = STATE.lock().unwrap();
	// A GPU line older than 5 s is stale (nvidia-smi died).
	let gpu = s.gpu.clone().filter(|_| {
		s.gpu_at
			.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(5))
	});
	Snapshot {
		gpu,
		no_gpu: s.no_gpu,
		cpu_pct: s.cpu,
		ram: s.ram,
		gpu_history: s.gpu_hist.within(now, window),
		cpu_history: s.cpu_hist.within(now, window),
		window,
	}
}

/// Called about once a second while the page shows.
pub fn poll() {
	ensure_smi();
	let now = Instant::now();
	let cpu_times = imp::cpu_times();
	let ram = imp::ram();
	let mut s = STATE.lock().unwrap();
	if let (Some(cur), Some(prev)) = (cpu_times, s.cpu_prev) {
		let idle = cur.0.saturating_sub(prev.0);
		// Kernel time includes idle time.
		let total = cur.1.saturating_sub(prev.1) + cur.2.saturating_sub(prev.2);
		if total > 0 {
			let pct = 100.0 * (1.0 - idle as f32 / total as f32);
			let pct = pct.clamp(0.0, 100.0);
			s.cpu = Some(pct);
			s.cpu_hist.push(now, pct);
		}
	}
	if cpu_times.is_some() {
		s.cpu_prev = cpu_times;
	}
	s.ram = ram;
}

/// Start `nvidia-smi -lms 1000` if it isn't running.
fn ensure_smi() {
	let mut child = CHILD.lock().unwrap();
	if let Some(c) = child.as_mut() {
		if matches!(c.try_wait(), Ok(None)) {
			return;
		}
		*child = None;
	}
	if STATE.lock().unwrap().no_gpu {
		return;
	}
	let mut cmd = std::process::Command::new(smi_path());
	cmd.args([
		&format!("--query-gpu={QUERY}"),
		"--format=csv,noheader,nounits",
		"-lms",
		"1000",
	])
	.stdout(std::process::Stdio::piped())
	.stderr(std::process::Stdio::null())
	.stdin(std::process::Stdio::null());
	#[cfg(windows)]
	{
		use std::os::windows::process::CommandExt;
		const CREATE_NO_WINDOW: u32 = 0x0800_0000;
		cmd.creation_flags(CREATE_NO_WINDOW);
	}
	match cmd.spawn() {
		Ok(mut c) => {
			let Some(out) = c.stdout.take() else {
				return;
			};
			std::thread::spawn(move || {
				for line in std::io::BufReader::new(out).lines() {
					let Ok(line) = line else { break };
					// Several GPUs: the first line of each round is GPU 0; good enough here.
					if let Some(gpu) = parse_smi_line(&line) {
						let now = Instant::now();
						let mut s = STATE.lock().unwrap();
						s.gpu_hist.push(now, gpu.load_pct);
						s.gpu = Some(gpu);
						s.gpu_at = Some(now);
					}
				}
			});
			*child = Some(c);
		}
		Err(error) => {
			log::info!("pages: nvidia-smi not available: {error}");
			STATE.lock().unwrap().no_gpu = true;
		}
	}
}

fn smi_path() -> std::path::PathBuf {
	#[cfg(windows)]
	{
		let sys = std::env::var_os("SystemRoot")
			.map(std::path::PathBuf::from)
			.unwrap_or_else(|| "C:\\Windows".into())
			.join("System32\\nvidia-smi.exe");
		if sys.is_file() {
			return sys;
		}
	}
	"nvidia-smi".into()
}

/// The page went away: stop nvidia-smi.
pub fn stop() {
	if let Some(mut c) = CHILD.lock().unwrap().take() {
		let _ = c.kill();
		let _ = c.wait();
	}
}

pub fn open_task_manager() -> anyhow::Result<()> {
	imp::open_task_manager()
}

#[cfg(windows)]
mod imp {
	use windows::Win32::Foundation::FILETIME;
	use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
	use windows::Win32::System::Threading::GetSystemTimes;
	use windows::Win32::UI::Shell::ShellExecuteW;
	use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
	use windows::core::w;

	fn ft(f: FILETIME) -> u64 {
		(f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
	}

	pub fn cpu_times() -> Option<(u64, u64, u64)> {
		let (mut idle, mut kernel, mut user) = Default::default();
		unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
		Some((ft(idle), ft(kernel), ft(user)))
	}

	pub fn ram() -> Option<(u64, u64)> {
		let mut m = MEMORYSTATUSEX {
			dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
			..Default::default()
		};
		unsafe { GlobalMemoryStatusEx(&mut m).ok()? };
		Some((m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys))
	}

	/// Task Manager asks for elevation; ShellExecute handles that (CreateProcess would fail).
	pub fn open_task_manager() -> anyhow::Result<()> {
		let r = unsafe {
			ShellExecuteW(
				None,
				w!("open"),
				w!("taskmgr.exe"),
				None,
				None,
				SW_SHOWNORMAL,
			)
		};
		if r.0 as isize <= 32 {
			anyhow::bail!("couldn't open Task Manager ({})", r.0 as isize);
		}
		Ok(())
	}
}

#[cfg(not(windows))]
mod imp {
	pub fn cpu_times() -> Option<(u64, u64, u64)> {
		None
	}
	pub fn ram() -> Option<(u64, u64)> {
		None
	}
	pub fn open_task_manager() -> anyhow::Result<()> {
		anyhow::bail!("Task Manager is Windows only")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_nvidia_smi_lines() {
		let g = parse_smi_line("62, 87, 18841, 24576, 312.45, 350.00").unwrap();
		assert_eq!(g.temp_c, 62.0);
		assert_eq!(g.load_pct, 87.0);
		assert_eq!(format!("{:.1}", g.vram_used_mib / 1024.0), "18.4");
		assert_eq!(total_gb((g.vram_total_mib / 1024.0) as f64), "24");
		assert_eq!(g.power_w, Some(312.45));
		assert_eq!(g.power_limit_w, Some(350.0));
	}

	#[test]
	fn power_can_be_missing() {
		let g = parse_smi_line("45, 3, 512, 8192, [N/A], [N/A]").unwrap();
		assert_eq!(g.power_w, None);
		assert_eq!(g.power_limit_w, None);
		assert!(parse_smi_line("45, 3, 512").is_none());
		assert!(parse_smi_line("NVIDIA-SMI has failed because it couldn't communicate").is_none());
		assert!(parse_smi_line("[N/A], 3, 512, 8192").is_none());
	}

	#[test]
	fn temperature_thresholds() {
		assert_eq!(temp_level(40.0), Level::Ok);
		assert_eq!(temp_level(74.9), Level::Ok);
		assert_eq!(temp_level(75.0), Level::Warm);
		assert_eq!(temp_level(82.9), Level::Warm);
		assert_eq!(temp_level(83.0), Level::Hot);
	}

	#[test]
	fn sparkline_buckets_by_age() {
		let window = Duration::from_secs(60);
		let samples = [
			(Duration::from_secs(59), 10.0),
			(Duration::from_secs(58), 20.0),
			(Duration::from_secs(1), 90.0),
		];
		let b = buckets(&samples, window, 6);
		assert_eq!(b[0], Some(15.0), "oldest first, averaged");
		assert_eq!(b[5], Some(90.0));
		assert!(b[1..5].iter().all(Option::is_none), "gaps stay gaps");
	}

	#[test]
	fn window_cycles_and_labels() {
		WINDOW.store(0, Ordering::Relaxed);
		cycle_window(1);
		assert_eq!(window_label(snapshot().window), "10m");
		cycle_window(5);
		assert_eq!(window_label(snapshot().window), "1h");
		cycle_window(1);
		assert_eq!(window_label(snapshot().window), "1m", "wraps");
		cycle_window(-1);
		assert_eq!(window_label(snapshot().window), "1h");
		WINDOW.store(0, Ordering::Relaxed);
	}

	#[test]
	fn history_keeps_an_hour() {
		let mut s = Series::default();
		let t = Instant::now();
		s.push(t, 1.0);
		s.push(t + Duration::from_secs(3601), 2.0);
		assert_eq!(s.0.len(), 1);
	}
}
