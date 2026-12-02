//! OS glue: bring the Claude desktop app forward, speaker/mic volume. Windows only for now;
//! other platforms log and do nothing.

/// Claude desktop app keyboard shortcuts (documented in the desktop docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
	/// Esc: stop the current response.
	Stop,
	/// Ctrl+N: new session.
	New,
	/// Ctrl+Shift+M: permission mode menu.
	Mode,
	/// Ctrl+Shift+I: model menu.
	Model,
	/// Ctrl+Shift+E: effort menu.
	Effort,
	/// fork: F6: put the cursor in the prompt box (the app's `focus_composer` shortcut).
	FocusPrompt,
}

impl Shortcut {
	/// (ctrl, shift, key) where key is a Windows virtual-key code.
	#[cfg_attr(not(windows), allow(dead_code))]
	pub fn chord(self) -> (bool, bool, u16) {
		match self {
			Shortcut::Stop => (false, false, 0x1B),
			Shortcut::New => (true, false, b'N' as u16),
			Shortcut::Mode => (true, true, b'M' as u16),
			Shortcut::Model => (true, true, b'I' as u16),
			Shortcut::Effort => (true, true, b'E' as u16),
			Shortcut::FocusPrompt => (false, false, 0x75),
		}
	}
}

/// F6: one step of typing text into the Claude composer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
	/// A UTF-16 unit, sent as a unicode key press.
	Unit(u16),
	/// Shift+Enter: a new line in the composer (plain Enter would send).
	NewLine,
	/// Enter: send the message.
	Send,
}

#[cfg_attr(not(windows), allow(dead_code))]
/// What to press for `text`. Newlines become Shift+Enter; `send` adds Enter at the end.
pub fn strokes(text: &str, send: bool) -> Vec<Stroke> {
	let text = text.replace("\r\n", "\n").replace('\r', "\n");
	let text = text.trim_end_matches('\n');
	let mut out = Vec::new();
	for (i, line) in text.split('\n').enumerate() {
		if i > 0 {
			out.push(Stroke::NewLine);
		}
		out.extend(line.encode_utf16().map(Stroke::Unit));
	}
	if send {
		out.push(Stroke::Send);
	}
	out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
	Speakers,
	Microphone,
}

#[cfg_attr(not(windows), allow(dead_code))]
/// New volume after `ticks` knob steps of `step` (0..1), clamped.
pub fn step_volume(current: f32, ticks: i16, step: f32) -> f32 {
	(current + ticks as f32 * step).clamp(0.0, 1.0)
}

#[cfg_attr(not(windows), allow(dead_code))]
#[path = "../../../plugins-shared/paste.rs"]
mod paste;

#[cfg(windows)]
mod imp {
	use super::Endpoint;
	use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
	use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
	use windows::Win32::Media::Audio::{
		IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender,
	};
	use windows::Win32::System::Com::{
		CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
	};
	use windows::Win32::System::Threading::{
		AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
		PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
	};
	use windows::Win32::UI::Input::KeyboardAndMouse::{
		INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
		VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT, keybd_event,
	};
	use windows::Win32::UI::WindowsAndMessaging::{
		BringWindowToTop, EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowRect,
		GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
		SetForegroundWindow, ShowWindow,
	};
	use windows::core::{BOOL, PWSTR};

	fn process_exe(pid: u32) -> Option<String> {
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

	unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
		unsafe {
			let found = &mut *(lparam.0 as *mut Vec<(HWND, i64)>);
			if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
				return true.into();
			}
			if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
				return true.into();
			}
			let mut pid = 0u32;
			GetWindowThreadProcessId(hwnd, Some(&mut pid));
			let is_claude = process_exe(pid).is_some_and(|p| {
				p.rsplit('\\')
					.next()
					.is_some_and(|exe| exe.eq_ignore_ascii_case("claude.exe"))
			});
			if is_claude {
				let mut r = RECT::default();
				let _ = GetWindowRect(hwnd, &mut r);
				found.push((hwnd, (r.right - r.left) as i64 * (r.bottom - r.top) as i64));
			}
			true.into()
		}
	}

	pub fn focus_claude() -> anyhow::Result<()> {
		unsafe {
			let mut found: Vec<(HWND, i64)> = Vec::new();
			let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut _ as isize));
			// Main window = the biggest one (skips quick-entry popups).
			let Some((hwnd, _)) = found.into_iter().max_by_key(|(_, area)| *area) else {
				anyhow::bail!("Claude desktop app window not found; is it running?");
			};
			if IsIconic(hwnd).as_bool() {
				let _ = ShowWindow(hwnd, SW_RESTORE);
			}
			// Windows only lets the foreground process hand focus over. Borrow its input queue,
			// and fall back to the Alt-tap trick if that wasn't enough.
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
			Ok(())
		}
	}

	/// Bring the Claude app forward and press a shortcut in it.
	pub fn send_shortcut(shortcut: super::Shortcut) -> anyhow::Result<()> {
		focus_claude()?;
		std::thread::sleep(std::time::Duration::from_millis(120));
		let (ctrl, shift, vk) = shortcut.chord();
		let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
			r#type: INPUT_KEYBOARD,
			Anonymous: INPUT_0 {
				ki: KEYBDINPUT {
					wVk: vk,
					wScan: 0,
					dwFlags: if up {
						KEYEVENTF_KEYUP
					} else {
						KEYBD_EVENT_FLAGS(0)
					},
					time: 0,
					dwExtraInfo: 0,
				},
			},
		};
		let mut mods = Vec::new();
		if ctrl {
			mods.push(VK_CONTROL);
		}
		if shift {
			mods.push(VK_SHIFT);
		}
		let mut inputs: Vec<INPUT> = mods.iter().map(|m| key(*m, false)).collect();
		inputs.push(key(VIRTUAL_KEY(vk), false));
		inputs.push(key(VIRTUAL_KEY(vk), true));
		inputs.extend(mods.iter().rev().map(|m| key(*m, true)));
		let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
		if sent as usize != inputs.len() {
			anyhow::bail!("Windows blocked the key press");
		}
		Ok(())
	}

	/// F6: put `text` into the focused window (the Claude composer), then Enter if `send`.
	/// fork: long text is pasted, not typed: typing ~600 chars into the Claude app took about a
	/// minute. Short text is typed (clipboard untouched); paste falls back to typing on error.
	pub fn type_text(text: &str, send: bool) -> anyhow::Result<()> {
		if !super::paste::should_paste(text.trim()) {
			return type_keys(text, send);
		}
		match super::paste::paste(text.trim_end_matches(['\r', '\n']), send) {
			Ok(()) => Ok(()),
			Err(error) => {
				log::warn!("paste failed, typing instead: {error:#}");
				type_keys(text, send)
			}
		}
	}

	fn type_keys(text: &str, send: bool) -> anyhow::Result<()> {
		use super::Stroke;
		use windows::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_UNICODE, VK_RETURN};
		let key = |vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS| INPUT {
			r#type: INPUT_KEYBOARD,
			Anonymous: INPUT_0 {
				ki: KEYBDINPUT {
					wVk: vk,
					wScan: scan,
					dwFlags: flags,
					time: 0,
					dwExtraInfo: 0,
				},
			},
		};
		let none = KEYBD_EVENT_FLAGS(0);
		let mut inputs = Vec::new();
		for stroke in super::strokes(text, send) {
			match stroke {
				Stroke::Unit(u) => {
					inputs.push(key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE));
					inputs.push(key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
				}
				Stroke::NewLine => {
					inputs.push(key(VK_SHIFT, 0, none));
					inputs.push(key(VK_RETURN, 0, none));
					inputs.push(key(VK_RETURN, 0, KEYEVENTF_KEYUP));
					inputs.push(key(VK_SHIFT, 0, KEYEVENTF_KEYUP));
				}
				Stroke::Send => {
					inputs.push(key(VK_RETURN, 0, none));
					inputs.push(key(VK_RETURN, 0, KEYEVENTF_KEYUP));
				}
			}
		}
		// Small batches: Electron apps can drop input when flooded.
		for chunk in inputs.chunks(64) {
			let sent = unsafe { SendInput(chunk, std::mem::size_of::<INPUT>() as i32) };
			if sent as usize != chunk.len() {
				anyhow::bail!("Windows blocked the typed text");
			}
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		Ok(())
	}

	fn endpoint(which: Endpoint) -> anyhow::Result<IAudioEndpointVolume> {
		unsafe {
			let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
			let enumerator: IMMDeviceEnumerator =
				CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
			let flow = match which {
				Endpoint::Speakers => eRender,
				Endpoint::Microphone => eCapture,
			};
			let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole)?;
			Ok(device.Activate(CLSCTX_ALL, None)?)
		}
	}

	pub fn change_volume(which: Endpoint, ticks: i16, step: f32) -> anyhow::Result<f32> {
		unsafe {
			let ep = endpoint(which)?;
			let next = super::step_volume(ep.GetMasterVolumeLevelScalar()?, ticks, step);
			ep.SetMasterVolumeLevelScalar(next, std::ptr::null())?;
			if next > 0.0 && ep.GetMute()?.as_bool() && which == Endpoint::Speakers {
				ep.SetMute(false, std::ptr::null())?;
			}
			Ok(next)
		}
	}

	/// Toggle mute; returns the new muted state.
	pub fn toggle_mute(which: Endpoint) -> anyhow::Result<bool> {
		unsafe {
			let ep = endpoint(which)?;
			let muted = !ep.GetMute()?.as_bool();
			ep.SetMute(muted, std::ptr::null())?;
			Ok(muted)
		}
	}

	pub fn is_muted(which: Endpoint) -> anyhow::Result<bool> {
		unsafe { Ok(endpoint(which)?.GetMute()?.as_bool()) }
	}

	/// fork: is the microphone called `name` (as push-to-talk reports it, e.g. "Microphone
	/// (Maono Fairy)") muted in Windows? No match = the default microphone.
	pub fn mic_muted(name: &str) -> anyhow::Result<bool> {
		use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
		use windows::Win32::Media::Audio::DEVICE_STATE_ACTIVE;
		use windows::Win32::System::Com::STGM_READ;
		unsafe {
			let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
			let enumerator: IMMDeviceEnumerator =
				CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
			let all = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
			for i in 0..all.GetCount()? {
				let Ok(device) = all.Item(i) else { continue };
				let friendly = device
					.OpenPropertyStore(STGM_READ)
					.and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
					.map(|v| v.to_string())
					.unwrap_or_default();
				if !name.is_empty() && friendly == name {
					let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
					return Ok(volume.GetMute()?.as_bool());
				}
			}
		}
		is_muted(Endpoint::Microphone)
	}

	#[link(name = "winmm")]
	unsafe extern "system" {
		fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
	}

	/// Play a notification sound. Blocks until it finishes (call it on its own thread).
	pub fn play(choice: crate::sound::Play) {
		const SND_SYNC: u32 = 0x0;
		const SND_NODEFAULT: u32 = 0x2;
		const SND_MEMORY: u32 = 0x4;
		const SND_ALIAS: u32 = 0x10000;
		match choice {
			crate::sound::Play::Nothing => {}
			// Synchronous, so the buffer outlives the playback.
			crate::sound::Play::Wav(wav) => unsafe {
				PlaySoundW(
					wav.as_ptr() as *const u16,
					0,
					SND_SYNC | SND_NODEFAULT | SND_MEMORY,
				);
			},
			crate::sound::Play::System => {
				let alias: Vec<u16> = "SystemNotification\0".encode_utf16().collect();
				unsafe {
					PlaySoundW(alias.as_ptr(), 0, SND_SYNC | SND_ALIAS);
				}
			}
		}
	}

	/// fork: put the cursor in the Claude app's prompt box (the session it shows).
	/// Is the keyboard focus in a prompt box (the app's ProseMirror editor)?
	fn prompt_focused() -> Option<bool> {
		use windows::Win32::UI::Accessibility::{
			CUIAutomation, IUIAutomation, UIA_EditControlTypeId,
		};
		unsafe {
			let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
			let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
			let el = uia.GetFocusedElement().ok()?;
			let edit = el.CurrentControlType().ok()? == UIA_EditControlTypeId;
			let class = el.CurrentClassName().ok()?.to_string();
			Some(edit && class.contains("ProseMirror"))
		}
	}

	/// fork: cursor in the prompt box of the session the app shows. Opening a session link
	/// usually focuses it already (the app refocuses its composer on a session change). If not,
	/// F6 (the app's `focus_composer`) cycles the app's regions: press until the prompt has it.
	/// Checked with UI Automation, since a blind F6 moves focus off a prompt that had it.
	pub fn focus_prompt() -> anyhow::Result<()> {
		if !claude_focused() {
			focus_claude()?;
			std::thread::sleep(std::time::Duration::from_millis(150));
		}
		// Give the link a moment to land: the app focuses the prompt itself on a session change.
		for _ in 0..8 {
			if prompt_focused() != Some(false) {
				break;
			}
			std::thread::sleep(std::time::Duration::from_millis(150));
		}
		for _ in 0..5 {
			match prompt_focused() {
				Some(true) => return Ok(()),
				// Can't tell: one F6 is the documented way in.
				None => return send_shortcut(super::Shortcut::FocusPrompt),
				Some(false) => {
					send_shortcut(super::Shortcut::FocusPrompt)?;
					std::thread::sleep(std::time::Duration::from_millis(150));
				}
			}
		}
		anyhow::bail!("prompt box didn't take the focus")
	}

	/// The Claude desktop app is the window in front (you're already looking at it).
	pub fn claude_focused() -> bool {
		unsafe {
			let fg = GetForegroundWindow();
			if fg.is_invalid() {
				return false;
			}
			let mut found: Vec<(HWND, i64)> = Vec::new();
			let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut _ as isize));
			found.iter().any(|(hwnd, _)| *hwnd == fg)
		}
	}

	/// Quick wins (welcome back, queued follow-ups): time since the last keyboard/mouse input.
	pub fn idle_time() -> Option<std::time::Duration> {
		use windows::Win32::System::SystemInformation::GetTickCount;
		use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
		let mut info = LASTINPUTINFO {
			cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
			dwTime: 0,
		};
		unsafe {
			if !GetLastInputInfo(&mut info).as_bool() {
				return None;
			}
			// Both wrap every ~49 days; wrapping_sub keeps the difference right.
			let ms = GetTickCount().wrapping_sub(info.dwTime);
			Some(std::time::Duration::from_millis(ms as u64))
		}
	}
}

#[cfg(not(windows))]
mod imp {
	use super::Endpoint;

	pub fn focus_claude() -> anyhow::Result<()> {
		anyhow::bail!("focusing the Claude app is only implemented on Windows")
	}
	pub fn send_shortcut(_: super::Shortcut) -> anyhow::Result<()> {
		anyhow::bail!("shortcuts are only implemented on Windows")
	}
	pub fn type_text(_: &str, _: bool) -> anyhow::Result<()> {
		anyhow::bail!("typing is only implemented on Windows")
	}
	pub fn change_volume(_: Endpoint, _: i16, _: f32) -> anyhow::Result<f32> {
		anyhow::bail!("volume control is only implemented on Windows")
	}
	pub fn toggle_mute(_: Endpoint) -> anyhow::Result<bool> {
		anyhow::bail!("mute is only implemented on Windows")
	}
	pub fn is_muted(_: Endpoint) -> anyhow::Result<bool> {
		anyhow::bail!("mute is only implemented on Windows")
	}
	pub fn mic_muted(_: &str) -> anyhow::Result<bool> {
		anyhow::bail!("mute is only implemented on Windows")
	}
	pub fn play(_: crate::sound::Play) {}
	pub fn focus_prompt() -> anyhow::Result<()> {
		Ok(())
	}
	pub fn claude_focused() -> bool {
		false
	}
	pub fn idle_time() -> Option<std::time::Duration> {
		None
	}
}

pub use imp::*;

/// fork: open a folder in the file manager (project view's Open folder key).
pub fn open_folder(path: &str) -> bool {
	if path.is_empty() || !std::path::Path::new(path).is_dir() {
		return false;
	}
	let program = if cfg!(windows) {
		"explorer"
	} else {
		"xdg-open"
	};
	std::process::Command::new(program)
		.arg(path)
		.spawn()
		.is_ok()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn shortcut_chords() {
		assert_eq!(Shortcut::Stop.chord(), (false, false, 0x1B));
		assert_eq!(Shortcut::Mode.chord(), (true, true, b'M' as u16));
		assert_eq!(Shortcut::New.chord(), (true, false, b'N' as u16));
	}

	#[test]
	fn strokes_use_shift_enter_for_new_lines() {
		use Stroke::*;
		let u = |c: char| Unit(c as u16);
		assert_eq!(strokes("hi", true), [u('h'), u('i'), Send]);
		assert_eq!(strokes("a\r\nb\n", false), [u('a'), NewLine, u('b')]);
		assert_eq!(strokes("😀", false).len(), 2, "surrogate pair");
		assert_eq!(strokes("", true), [Send]);
	}

	#[test]
	fn volume_steps_clamp() {
		assert!((step_volume(0.5, 2, 0.02) - 0.54).abs() < 1e-6);
		assert_eq!(step_volume(0.99, 5, 0.02), 1.0);
		assert_eq!(step_volume(0.01, -3, 0.02), 0.0);
	}
}
