//! OS glue: bring the Claude desktop app forward, speaker/mic volume. Windows only for now;
//! other platforms log and do nothing.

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
	use windows::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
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
}

#[cfg(not(windows))]
mod imp {
	use super::Endpoint;

	pub fn focus_claude() -> anyhow::Result<()> {
		anyhow::bail!("focusing the Claude app is only implemented on Windows")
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
}

pub use imp::*;

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn volume_steps_clamp() {
		assert!((step_volume(0.5, 2, 0.02) - 0.54).abs() < 1e-6);
		assert_eq!(step_volume(0.99, 5, 0.02), 1.0);
		assert_eq!(step_volume(0.01, -3, 0.02), 0.0);
	}
}
