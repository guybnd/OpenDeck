//! fork: Windows page data. Top-level app windows in Z order (most recently used first), with
//! small live thumbnails (PrintWindow, ~1 fps, only while the page shows). Tool windows,
//! cloaked windows (other virtual desktops, suspended UWP) and hidden ones (minimised to the
//! tray) are skipped. Minimised windows show their app icon.

use std::sync::Mutex;

/// Keys on the page.
pub const SLOTS: usize = 6;
/// Thumbnail size (pixels). The SVG scales it up; the key is ~64 px on the deck.
pub const THUMB_W: usize = 96;
pub const THUMB_H: usize = 68;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
	pub hwnd: isize,
	pub app: String,
	pub title: String,
	/// `data:image/bmp;base64,…`, THUMB_W × THUMB_H.
	pub thumb: Option<String>,
	/// Shows the app icon (minimised), not a live picture.
	pub icon_only: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
	/// The windows on the keys now (up to SLOTS).
	pub shown: Vec<Win>,
	/// Framed key, if the big knob moved the selection.
	pub selected: Option<usize>,
}

struct State {
	wins: Vec<Win>,
	/// Selected window (kept by handle so reordering doesn't move it).
	selected: Option<isize>,
}

static STATE: Mutex<State> = Mutex::new(State {
	wins: Vec::new(),
	selected: None,
});

/// Window title -> app name fallback, and exe -> display name.
pub fn app_label(exe: &str, title: &str) -> String {
	let stem = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
	let stem = stem
		.strip_suffix(".exe")
		.or_else(|| stem.strip_suffix(".EXE"))
		.unwrap_or(stem);
	let known = match stem.to_lowercase().as_str() {
		"msedge" => Some("Edge"),
		"chrome" => Some("Chrome"),
		"firefox" => Some("Firefox"),
		"code" => Some("VS Code"),
		"explorer" => Some("Explorer"),
		"windowsterminal" => Some("Terminal"),
		"claude" => Some("Claude"),
		"opendeck" => Some("AI Dock"),
		"devenv" => Some("Visual Studio"),
		"steamwebhelper" | "steam" => Some("Steam"),
		"discord" => Some("Discord"),
		"spotify" => Some("Spotify"),
		"taskmgr" => Some("Task Mgr"),
		"applicationframehost" => None,
		"" => None,
		// Launcher stubs (Battle.net runs as Temp_55378fa2…): the title reads better.
		other if other.contains('_') || other.chars().filter(char::is_ascii_digit).count() > 4 => {
			None
		}
		_ => {
			let mut c = stem.chars();
			return c
				.next()
				.map(|f| f.to_uppercase().chain(c).collect())
				.unwrap_or_default();
		}
	};
	match known {
		Some(k) => k.to_owned(),
		// UWP apps all run in ApplicationFrameHost: the title is the app name.
		None => title
			.rsplit(" - ")
			.next()
			.unwrap_or(title)
			.trim()
			.to_owned(),
	}
}

/// The selection window: which slice of `total` windows shows, given the selected index.
pub fn page_of(selected: Option<usize>, total: usize) -> (usize, usize) {
	let pages = total.div_ceil(SLOTS).max(1);
	let page = selected.map_or(0, |s| s / SLOTS).min(pages - 1);
	(page, pages)
}

/// Move the selection by `ticks`, wrapping. None (nothing framed) starts at the first window.
pub fn step(selected: Option<usize>, ticks: i64, total: usize) -> Option<usize> {
	if total == 0 {
		return None;
	}
	Some(match selected {
		None if ticks >= 0 => (ticks.max(1) - 1) as usize % total,
		None => (total as i64 + ticks).rem_euclid(total as i64) as usize,
		Some(s) => (s as i64 + ticks).rem_euclid(total as i64) as usize,
	})
}

pub fn snapshot() -> Snapshot {
	let s = STATE.lock().unwrap();
	let sel = s
		.selected
		.and_then(|h| s.wins.iter().position(|w| w.hwnd == h));
	let (page, _) = page_of(sel, s.wins.len());
	let start = page * SLOTS;
	Snapshot {
		shown: s.wins.iter().skip(start).take(SLOTS).cloned().collect(),
		selected: sel
			.filter(|i| *i >= start && *i < start + SLOTS)
			.map(|i| i - start),
	}
}

pub fn poll() {
	let list = imp::windows();
	// Thumbnails only for what shows.
	let (start, keep) = {
		let s = STATE.lock().unwrap();
		let sel = s
			.selected
			.and_then(|h| list.iter().position(|(w, _, _)| *w == h));
		(page_of(sel, list.len()).0 * SLOTS, s.selected)
	};
	let wins: Vec<Win> = list
		.iter()
		.enumerate()
		.map(|(i, (hwnd, app, title))| {
			let (thumb, icon_only) = if i >= start && i < start + SLOTS {
				imp::thumbnail(*hwnd)
			} else {
				(None, false)
			};
			Win {
				hwnd: *hwnd,
				app: app.clone(),
				title: title.clone(),
				thumb,
				icon_only,
			}
		})
		.collect();
	let mut s = STATE.lock().unwrap();
	s.selected = keep.filter(|h| wins.iter().any(|w| w.hwnd == *h));
	s.wins = wins;
}

pub fn move_selection(ticks: i64) {
	let mut s = STATE.lock().unwrap();
	let sel = s
		.selected
		.and_then(|h| s.wins.iter().position(|w| w.hwnd == h));
	let next = step(sel, ticks, s.wins.len());
	s.selected = next.and_then(|i| s.wins.get(i)).map(|w| w.hwnd);
}

/// Key index (0..SLOTS) of the framed window.
pub fn selected_slot() -> Option<usize> {
	snapshot().selected
}

/// Bring the window on key `slot` to the front.
pub fn activate_slot(slot: usize) -> anyhow::Result<()> {
	let hwnd = snapshot()
		.shown
		.get(slot)
		.map(|w| w.hwnd)
		.ok_or_else(|| anyhow::anyhow!("no window on that key"))?;
	STATE.lock().unwrap().selected = None;
	imp::activate(hwnd)
}

pub fn process_exe(pid: u32) -> Option<String> {
	imp::process_exe(pid)
}

#[cfg(windows)]
mod imp {
	use super::{THUMB_H, THUMB_W};
	use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
	use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
	use windows::Win32::Graphics::Gdi::{
		BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
		CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HALFTONE, HGDIOBJ,
		ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
	};
	use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
	use windows::Win32::System::Threading::{
		AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
		PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
	};
	use windows::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
	use windows::Win32::UI::WindowsAndMessaging::{
		BringWindowToTop, DI_NORMAL, DrawIconEx, EnumWindows, GCLP_HICON, GW_OWNER, GWL_EXSTYLE,
		GetClassLongPtrW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
		GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG, IsHungAppWindow,
		IsIconic, IsWindowVisible, SMTO_ABORTIFHUNG, SW_RESTORE, SendMessageTimeoutW,
		SetForegroundWindow, ShowWindow, WM_GETICON, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
	};
	use windows::core::{BOOL, PWSTR};

	pub fn process_exe(pid: u32) -> Option<String> {
		unsafe {
			let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
			let mut buf = [0u16; 1024];
			let mut len = buf.len() as u32;
			let ok = QueryFullProcessImageNameW(
				handle,
				PROCESS_NAME_WIN32,
				PWSTR(buf.as_mut_ptr()),
				&mut len,
			)
			.is_ok();
			let _ = CloseHandle(handle);
			ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
		}
	}

	fn text(hwnd: HWND) -> String {
		let mut buf = [0u16; 256];
		let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
		String::from_utf16_lossy(&buf[..n.max(0) as usize])
	}

	fn class(hwnd: HWND) -> String {
		let mut buf = [0u16; 128];
		let n = unsafe { GetClassNameW(hwnd, &mut buf) };
		String::from_utf16_lossy(&buf[..n.max(0) as usize])
	}

	unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
		unsafe {
			let out = &mut *(lparam.0 as *mut Vec<(isize, String, String)>);
			if !IsWindowVisible(hwnd).as_bool() {
				return true.into();
			}
			if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
				return true.into();
			}
			let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
			if ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 {
				return true.into();
			}
			let mut cloaked = 0u32;
			if DwmGetWindowAttribute(
				hwnd,
				DWMWA_CLOAKED,
				&mut cloaked as *mut u32 as *mut _,
				std::mem::size_of::<u32>() as u32,
			)
			.is_ok()
				&& cloaked != 0
			{
				return true.into();
			}
			let title = text(hwnd);
			if title.trim().is_empty() {
				return true.into();
			}
			if matches!(
				class(hwnd).as_str(),
				"Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
			) {
				return true.into();
			}
			let mut r = RECT::default();
			let _ = GetWindowRect(hwnd, &mut r);
			if !IsIconic(hwnd).as_bool() && (r.right - r.left < 120 || r.bottom - r.top < 80) {
				return true.into();
			}
			let mut pid = 0u32;
			GetWindowThreadProcessId(hwnd, Some(&mut pid));
			let exe = process_exe(pid).unwrap_or_default();
			out.push((hwnd.0 as isize, super::app_label(&exe, &title), title));
			true.into()
		}
	}

	/// Top-level app windows, front to back.
	pub fn windows() -> Vec<(isize, String, String)> {
		let mut out = Vec::new();
		unsafe {
			let _ = EnumWindows(Some(collect), LPARAM(&mut out as *mut _ as isize));
		}
		out
	}

	/// A THUMB_W × THUMB_H picture of the window (BMP data URL), or its icon when minimised.
	pub fn thumbnail(hwnd: isize) -> (Option<String>, bool) {
		let hwnd = HWND(hwnd as *mut _);
		unsafe {
			if IsHungAppWindow(hwnd).as_bool() {
				return (None, false);
			}
			let iconic = IsIconic(hwnd).as_bool();
			let mut r = RECT::default();
			let _ = GetWindowRect(hwnd, &mut r);
			let (w, h) = (r.right - r.left, r.bottom - r.top);
			let screen = GetDC(None);
			let small = CreateCompatibleDC(Some(screen));
			let info = BITMAPINFO {
				bmiHeader: BITMAPINFOHEADER {
					biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
					biWidth: THUMB_W as i32,
					biHeight: -(THUMB_H as i32),
					biPlanes: 1,
					biBitCount: 32,
					biCompression: BI_RGB.0,
					..Default::default()
				},
				..Default::default()
			};
			let mut bits = std::ptr::null_mut();
			let Ok(dib) = CreateDIBSection(Some(small), &info, DIB_RGB_COLORS, &mut bits, None, 0)
			else {
				let _ = DeleteDC(small);
				ReleaseDC(None, screen);
				return (None, false);
			};
			let old_small = SelectObject(small, HGDIOBJ(dib.0));
			let mut ok = false;
			if iconic || w <= 0 || h <= 0 {
				// Minimised: the app icon, centred on black.
				let mut icon = HICON(
					SendMessageTimeoutW(
						hwnd,
						WM_GETICON,
						windows::Win32::Foundation::WPARAM(ICON_BIG as usize),
						LPARAM(0),
						SMTO_ABORTIFHUNG,
						100,
						None,
					)
					.0 as *mut _,
				);
				if icon.is_invalid() {
					icon = HICON(GetClassLongPtrW(hwnd, GCLP_HICON) as *mut _);
				}
				if !icon.is_invalid() {
					let s = 44;
					ok = DrawIconEx(
						small,
						(THUMB_W as i32 - s) / 2,
						(THUMB_H as i32 - s) / 2,
						icon,
						s,
						s,
						0,
						None,
						DI_NORMAL,
					)
					.is_ok();
				}
			} else {
				let big = CreateCompatibleDC(Some(screen));
				let bmp = CreateCompatibleBitmap(screen, w, h);
				let old_big = SelectObject(big, HGDIOBJ(bmp.0));
				// PW_RENDERFULLCONTENT (2): DirectX / Chromium windows draw too.
				if PrintWindow(hwnd, big, PRINT_WINDOW_FLAGS(2)).as_bool() {
					// Fit the window into the thumbnail, keeping its shape (letterboxed).
					let scale = (THUMB_W as f32 / w as f32).min(THUMB_H as f32 / h as f32);
					let (tw, th) = ((w as f32 * scale) as i32, (h as f32 * scale) as i32);
					SetStretchBltMode(small, HALFTONE);
					ok = StretchBlt(
						small,
						(THUMB_W as i32 - tw) / 2,
						(THUMB_H as i32 - th) / 2,
						tw.max(1),
						th.max(1),
						Some(big),
						0,
						0,
						w,
						h,
						SRCCOPY,
					)
					.as_bool();
				}
				SelectObject(big, old_big);
				let _ = DeleteObject(HGDIOBJ(bmp.0));
				let _ = DeleteDC(big);
			}
			let picture = ok.then(|| {
				let px = std::slice::from_raw_parts(bits as *const u8, THUMB_W * THUMB_H * 4);
				let bmp = super::super::bmp(THUMB_W, THUMB_H, px);
				format!("data:image/bmp;base64,{}", super::super::base64(&bmp))
			});
			SelectObject(small, old_small);
			let _ = DeleteObject(HGDIOBJ(dib.0));
			let _ = DeleteDC(small);
			ReleaseDC(None, screen);
			(picture, iconic)
		}
	}

	/// Bring a window to the front (restore it if minimised).
	pub fn activate(hwnd: isize) -> anyhow::Result<()> {
		let hwnd = HWND(hwnd as *mut _);
		unsafe {
			if IsIconic(hwnd).as_bool() {
				let _ = ShowWindow(hwnd, SW_RESTORE);
			}
			let fg = GetForegroundWindow();
			let fg_thread = GetWindowThreadProcessId(fg, None);
			let me = GetCurrentThreadId();
			let attached = fg_thread != 0
				&& fg_thread != me
				&& AttachThreadInput(me, fg_thread, true).as_bool();
			let _ = BringWindowToTop(hwnd);
			let _ = SetForegroundWindow(hwnd);
			if attached {
				let _ = AttachThreadInput(me, fg_thread, false);
			}
			if GetForegroundWindow() != hwnd {
				keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
				let _ = SetForegroundWindow(hwnd);
				keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
			}
		}
		Ok(())
	}
}

#[cfg(not(windows))]
mod imp {
	pub fn process_exe(_: u32) -> Option<String> {
		None
	}
	pub fn windows() -> Vec<(isize, String, String)> {
		Vec::new()
	}
	pub fn thumbnail(_: isize) -> (Option<String>, bool) {
		(None, false)
	}
	pub fn activate(_: isize) -> anyhow::Result<()> {
		anyhow::bail!("window switching is Windows only")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn app_labels() {
		assert_eq!(app_label("C:\\x\\msedge.exe", "Docs - Edge"), "Edge");
		assert_eq!(app_label("C:\\x\\Code.exe", "main.rs - aideck"), "VS Code");
		assert_eq!(app_label("C:\\x\\obs64.exe", "OBS"), "Obs64");
		assert_eq!(
			app_label(
				"C:\\Windows\\System32\\ApplicationFrameHost.exe",
				"Settings"
			),
			"Settings"
		);
		assert_eq!(app_label("", "Calculator"), "Calculator");
		assert_eq!(
			app_label(
				"C:/x/Temp_55378fa22eff4403dae46bf6f2453db5.exe",
				"Battle.net"
			),
			"Battle.net"
		);
	}

	#[test]
	fn selection_wraps_and_pages_past_six() {
		assert_eq!(
			step(None, 1, 9),
			Some(0),
			"first turn frames the first window"
		);
		assert_eq!(step(None, -1, 9), Some(8));
		assert_eq!(step(Some(5), 1, 9), Some(6));
		assert_eq!(step(Some(8), 1, 9), Some(0));
		assert_eq!(step(Some(0), 1, 0), None);
		assert_eq!(page_of(Some(6), 9), (1, 2));
		assert_eq!(page_of(Some(5), 9), (0, 2));
		assert_eq!(page_of(None, 3), (0, 1));
		assert_eq!(page_of(Some(20), 9), (1, 2), "clamped");
	}
}
