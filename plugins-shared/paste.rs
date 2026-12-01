//! fork: put long text into the focused window by pasting it (clipboard + Ctrl+V) instead of typing
//! it one key at a time. Typing a long dictation into an Electron app (the Claude desktop
//! composer) made it re-render per character: ~600 chars took about a minute. A paste is
//! one input event, so it lands at once.
//!
//! The previous clipboard text is put back afterwards (unless something else copied in the
//! meantime), and the pasted text is kept out of Windows clipboard history (Win+V). Only text
//! is restored: an image on the clipboard is lost.
//!
//! Shared by the AI Dock plugins via `#[path]` (outside plugins/: build.rs builds every folder
//! there as a plugin); each crate needs the `windows` features
//! Win32_Foundation, Win32_System_DataExchange, Win32_System_Memory and
//! Win32_UI_Input_KeyboardAndMouse.

use std::time::Duration;

/// Text up to this many UTF-16 units is typed key by key (clipboard untouched); longer text is
/// pasted. The Claude app keeps up with ~150 typed chars but crawled for a minute on ~600.
pub const PASTE_OVER: usize = 200;

/// Paste rather than type `text`?
pub fn should_paste(text: &str) -> bool {
	text.encode_utf16().count() > PASTE_OVER
}

/// Gap between Ctrl+V and Enter, so the paste has landed before the send.
pub const SETTLE: Duration = Duration::from_millis(150);
/// Wait this long before putting the old clipboard text back: the app reads the clipboard when
/// it handles Ctrl+V, which can lag if it's busy. Restored on a background thread.
pub const RESTORE_AFTER: Duration = Duration::from_millis(1500);

/// The clipboard text for `text`: Windows line endings, which every Windows app pastes right.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn clipboard_text(text: &str) -> Vec<u16> {
	let text = text
		.replace("\r\n", "\n")
		.replace('\r', "\n")
		.replace('\n', "\r\n");
	text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod imp {
	use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
	use windows::Win32::System::DataExchange::{
		CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
		IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
	};
	use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
	use windows::Win32::UI::Input::KeyboardAndMouse::{
		INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
		VIRTUAL_KEY, VK_CONTROL, VK_RETURN, VK_V,
	};
	use windows::core::w;

	const CF_UNICODETEXT: u32 = 13;

	/// Holds the clipboard open; closes it on drop.
	struct Open;

	impl Open {
		fn new() -> anyhow::Result<Self> {
			// Another app can hold it for a moment; retry briefly.
			for _ in 0..10 {
				if unsafe { OpenClipboard(None) }.is_ok() {
					return Ok(Open);
				}
				std::thread::sleep(std::time::Duration::from_millis(20));
			}
			anyhow::bail!("couldn't open the clipboard")
		}
	}

	impl Drop for Open {
		fn drop(&mut self) {
			let _ = unsafe { CloseClipboard() };
		}
	}

	fn read_text() -> Option<Vec<u16>> {
		unsafe {
			IsClipboardFormatAvailable(CF_UNICODETEXT).ok()?;
			let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
			let global = HGLOBAL(handle.0);
			let ptr = GlobalLock(global) as *const u16;
			if ptr.is_null() {
				return None;
			}
			let mut len = 0;
			while *ptr.add(len) != 0 {
				len += 1;
			}
			let text = std::slice::from_raw_parts(ptr, len + 1).to_vec();
			let _ = GlobalUnlock(global);
			Some(text)
		}
	}

	/// `units` must end in a 0. Caller holds the clipboard open.
	fn set(format: u32, units: &[u16]) -> anyhow::Result<()> {
		unsafe {
			let bytes = std::mem::size_of_val(units).max(2);
			let global = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
			let ptr = GlobalLock(global) as *mut u16;
			if ptr.is_null() {
				let _ = GlobalFree(Some(global));
				anyhow::bail!("couldn't lock clipboard memory");
			}
			std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
			let _ = GlobalUnlock(global);
			if let Err(error) = SetClipboardData(format, Some(HANDLE(global.0))) {
				let _ = GlobalFree(Some(global));
				return Err(error.into());
			}
			Ok(())
		}
	}

	/// Replace the clipboard with `units`, kept out of clipboard history.
	fn write(units: &[u16], private: bool) -> anyhow::Result<u32> {
		let _open = Open::new()?;
		unsafe { EmptyClipboard()? };
		set(CF_UNICODETEXT, units)?;
		if private {
			// Win+V history and cloud clipboard skip content that carries this format.
			let skip = unsafe {
				RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))
			};
			if skip != 0 {
				let _ = set(skip, &[0]);
			}
		}
		Ok(unsafe { GetClipboardSequenceNumber() })
	}

	fn keys(list: &[(VIRTUAL_KEY, bool)]) -> anyhow::Result<()> {
		let inputs: Vec<INPUT> = list
			.iter()
			.map(|&(vk, up)| INPUT {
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
			})
			.collect();
		let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
		if sent as usize != inputs.len() {
			anyhow::bail!("Windows blocked the paste (is an admin window focused?)");
		}
		Ok(())
	}

	pub fn paste(text: &str, enter: bool) -> anyhow::Result<()> {
		let saved = {
			let _open = Open::new()?;
			read_text()
		};
		let ours = write(&super::clipboard_text(text), true)?;
		let pasted = keys(&[
			(VK_CONTROL, false),
			(VK_V, false),
			(VK_V, true),
			(VK_CONTROL, true),
		]);
		let entered = match (&pasted, enter) {
			(Ok(()), true) => {
				std::thread::sleep(super::SETTLE);
				keys(&[(VK_RETURN, false), (VK_RETURN, true)])
			}
			_ => Ok(()),
		};
		// Put the old text back later, unless someone copied something new meanwhile.
		if let Some(saved) = saved {
			std::thread::spawn(move || {
				std::thread::sleep(super::RESTORE_AFTER);
				if unsafe { GetClipboardSequenceNumber() } == ours {
					let _ = write(&saved, false);
				}
			});
		}
		pasted?;
		entered
	}
}

/// Paste `text` into the focused window, then press Enter if `enter`.
#[cfg(windows)]
pub fn paste(text: &str, enter: bool) -> anyhow::Result<()> {
	imp::paste(text, enter)
}

#[cfg(not(windows))]
pub fn paste(_text: &str, _enter: bool) -> anyhow::Result<()> {
	anyhow::bail!("pasting is only implemented on Windows")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_long_text_is_pasted() {
		assert!(!should_paste(&"a".repeat(PASTE_OVER)));
		assert!(should_paste(&"a".repeat(PASTE_OVER + 1)));
	}

	#[test]
	fn clipboard_text_uses_crlf_and_ends_in_nul() {
		let units = clipboard_text("a\nb\r\nc\rd");
		assert_eq!(
			String::from_utf16(&units[..units.len() - 1]).unwrap(),
			"a\r\nb\r\nc\r\nd"
		);
		assert_eq!(*units.last().unwrap(), 0);
		assert_eq!(clipboard_text("😀").len(), 3, "surrogate pair + nul");
	}
}
