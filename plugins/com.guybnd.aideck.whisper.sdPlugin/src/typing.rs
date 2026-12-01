//! Type text into whatever window has focus (the deck press doesn't steal focus).

#[cfg_attr(not(windows), allow(dead_code))]
/// UTF-16 units to send, with newlines dropped (Enter is sent separately on request).
pub fn units(text: &str) -> Vec<u16> {
	text.replace(['\r', '\n'], " ").encode_utf16().collect()
}

#[cfg_attr(not(windows), allow(dead_code))]
#[path = "../../../plugins-shared/paste.rs"]
mod paste;

/// fork: short text is typed; long text is pasted (instant), falling back to typing if the
/// clipboard is unavailable. Typing ~600 chars into the Claude app took about a minute.
#[cfg(windows)]
pub fn type_text(text: &str, enter: bool) -> anyhow::Result<()> {
	let flat = String::from_utf16_lossy(&units(text));
	if !paste::should_paste(&flat) {
		return type_keys(text, enter);
	}
	match paste::paste(&flat, enter) {
		Ok(()) => Ok(()),
		Err(error) => {
			log::warn!("push-to-talk: paste failed, typing instead: {error:#}");
			type_keys(text, enter)
		}
	}
}

#[cfg(windows)]
fn type_keys(text: &str, enter: bool) -> anyhow::Result<()> {
	use windows::Win32::UI::Input::KeyboardAndMouse::{
		INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
		KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_RETURN,
	};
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
	let mut inputs = Vec::new();
	for unit in units(text) {
		inputs.push(key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
		inputs.push(key(
			VIRTUAL_KEY(0),
			unit,
			KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
		));
	}
	if enter {
		inputs.push(key(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)));
		inputs.push(key(VK_RETURN, 0, KEYEVENTF_KEYUP));
	}
	// Small batches: some apps drop input when flooded.
	for chunk in inputs.chunks(64) {
		let sent = unsafe { SendInput(chunk, std::mem::size_of::<INPUT>() as i32) };
		if sent as usize != chunk.len() {
			anyhow::bail!("Windows blocked typed input (is an admin window focused?)");
		}
		std::thread::sleep(std::time::Duration::from_millis(5));
	}
	Ok(())
}

#[cfg(not(windows))]
pub fn type_text(_text: &str, _enter: bool) -> anyhow::Result<()> {
	anyhow::bail!("typing is only implemented on Windows")
}

/// Press Enter (`enter`) or Backspace `times` times in the focused window.
#[cfg(windows)]
pub fn press(enter: bool, times: usize) -> anyhow::Result<()> {
	use windows::Win32::UI::Input::KeyboardAndMouse::{
		INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
		VK_BACK, VK_RETURN,
	};
	let vk = if enter { VK_RETURN } else { VK_BACK };
	let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
		r#type: INPUT_KEYBOARD,
		Anonymous: INPUT_0 {
			ki: KEYBDINPUT {
				wVk: vk,
				wScan: 0,
				dwFlags: flags,
				time: 0,
				dwExtraInfo: 0,
			},
		},
	};
	let inputs: Vec<INPUT> = (0..times)
		.flat_map(|_| [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)])
		.collect();
	for chunk in inputs.chunks(64) {
		let sent = unsafe { SendInput(chunk, std::mem::size_of::<INPUT>() as i32) };
		if sent as usize != chunk.len() {
			anyhow::bail!("Windows blocked typed input (is an admin window focused?)");
		}
		std::thread::sleep(std::time::Duration::from_millis(5));
	}
	Ok(())
}

#[cfg(not(windows))]
pub fn press(_enter: bool, _times: usize) -> anyhow::Result<()> {
	anyhow::bail!("typing is only implemented on Windows")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn units_handle_unicode_and_newlines() {
		assert_eq!(units("a\nb"), "a b".encode_utf16().collect::<Vec<_>>());
		assert_eq!(units("é😀").len(), 3);
	}
}
