//! fork: Media page data. What's playing from Windows' media session
//! (GlobalSystemMediaTransportControlsSessionManager), the playing app's own volume
//! (ISimpleAudioVolume on its audio session), default output (IMMDeviceEnumerator; switching
//! uses the undocumented IPolicyConfig like Windows' own Sound panel) and mic mute
//! (IAudioEndpointVolume). Polled only while the page shows.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Volume step per knob tick for the playing app.
pub const APP_STEP: f32 = 0.02;
/// How long the volume ring stays on the play key after a turn.
pub const OVERLAY: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
	pub title: String,
	pub artist: String,
	pub playing: bool,
	/// (elapsed, length) when the app reports a timeline.
	pub position: Option<(Duration, Duration)>,
	/// AppUserModelId of the app (to find its audio session).
	pub app: String,
	/// Cover as `data:<type>;base64,…`.
	pub cover: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
	/// Short kind: "Headphones", "Speakers" (the endpoint's description).
	pub kind: String,
	/// The device's own name ("Arctis Nova Pro").
	pub device: String,
	pub muted: bool,
	/// More than one output to flip between.
	pub can_flip: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
	pub track: Option<Track>,
	pub output: Option<Output>,
	pub mic_muted: Option<bool>,
	/// Knob feedback: (app volume 0..1, app name) while it shows.
	pub volume: Option<(f32, String)>,
}

struct State {
	track: Option<Track>,
	/// (title, artist) the cover was fetched for.
	cover_for: Option<(String, String)>,
	output: Option<Output>,
	mic_muted: Option<bool>,
	volume: Option<(f32, String, Instant)>,
}

static STATE: Mutex<State> = Mutex::new(State {
	track: None,
	cover_for: None,
	output: None,
	mic_muted: None,
	volume: None,
});

pub fn snapshot() -> Snapshot {
	let s = STATE.lock().unwrap();
	let now = Instant::now();
	Snapshot {
		track: s.track.clone(),
		output: s.output.clone(),
		mic_muted: s.mic_muted,
		volume: s
			.volume
			.as_ref()
			.filter(|(_, _, until)| now < *until)
			.map(|(v, n, _)| (*v, n.clone())),
	}
}

/// Elapsed time now: the app's last reported position plus the time since, while playing.
pub fn extrapolate(
	position: Duration,
	length: Duration,
	since: Duration,
	playing: bool,
) -> Duration {
	let p = if playing { position + since } else { position };
	if length > Duration::ZERO {
		p.min(length)
	} else {
		p
	}
}

/// "1:23", "12:05", "1:02:03".
pub fn clock(d: Duration) -> String {
	let s = d.as_secs();
	if s >= 3600 {
		format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
	} else {
		format!("{}:{:02}", s / 60, s % 60)
	}
}

/// Name tokens of an AppUserModelId (`Spotify.exe`, `SpotifyAB.SpotifyMusic_zpd…!Spotify`,
/// `Chrome`, `MSEdge`) to match against process names.
pub fn app_tokens(aumid: &str) -> Vec<String> {
	let mut out: Vec<String> = aumid
		.split(['.', '!', '_', '\\', '/', ' '])
		.map(str::to_lowercase)
		.filter(|t| t.len() >= 3 && t != "exe" && !t.chars().all(|c| c.is_ascii_hexdigit()))
		.collect();
	// Edge reports "MSEdge", its process is msedge.exe; Chrome "Chrome" -> chrome.exe.
	out.dedup();
	out
}

/// Does process `exe` (file name, any case) belong to the app with these tokens?
pub fn exe_matches(exe: &str, tokens: &[String]) -> bool {
	let stem = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
	let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
	stem.len() >= 3
		&& tokens
			.iter()
			.any(|t| t == stem || t.contains(stem) || stem.contains(t.as_str()))
}

/// Friendly app name from an AppUserModelId ("Spotify", "Chrome").
pub fn app_name(aumid: &str) -> String {
	let last = aumid.rsplit('!').next().unwrap_or(aumid);
	let last = last.strip_suffix(".exe").unwrap_or(last);
	let last = last.rsplit(['\\', '/']).next().unwrap_or(last);
	let name = if last.contains('.') && !aumid.contains('!') {
		last.split('.').next_back().unwrap_or(last)
	} else {
		last
	};
	match name.to_lowercase().as_str() {
		"msedge" => "Edge".to_owned(),
		_ => {
			let mut c = name.chars();
			c.next()
				.map(|f| f.to_uppercase().chain(c).collect())
				.unwrap_or_default()
		}
	}
}

pub fn poll() {
	let track = imp::current_track();
	let output = imp::output();
	let mic = crate::system::is_muted(crate::system::Endpoint::Microphone).ok();
	let need_cover = {
		let s = STATE.lock().unwrap();
		track
			.as_ref()
			.is_some_and(|t| s.cover_for.as_ref() != Some(&(t.title.clone(), t.artist.clone())))
	};
	let cover = if need_cover { imp::cover() } else { None };
	let mut s = STATE.lock().unwrap();
	match track {
		Some(mut t) => {
			if need_cover {
				s.cover_for = Some((t.title.clone(), t.artist.clone()));
				t.cover = cover;
			} else {
				t.cover = s.track.as_ref().and_then(|old| old.cover.clone());
			}
			s.track = Some(t);
		}
		None => {
			s.track = None;
			s.cover_for = None;
		}
	}
	s.output = output;
	s.mic_muted = mic;
}

pub fn play_pause() -> anyhow::Result<()> {
	imp::play_pause()?;
	poll();
	Ok(())
}

pub fn next() -> anyhow::Result<()> {
	imp::next()?;
	std::thread::sleep(Duration::from_millis(250));
	poll();
	Ok(())
}

pub fn flip_output() -> anyhow::Result<()> {
	imp::flip_output()?;
	poll();
	Ok(())
}

pub fn toggle_speaker_mute() -> anyhow::Result<()> {
	crate::system::toggle_mute(crate::system::Endpoint::Speakers)?;
	poll();
	Ok(())
}

pub fn toggle_mic() -> anyhow::Result<()> {
	let muted = crate::system::toggle_mute(crate::system::Endpoint::Microphone)?;
	STATE.lock().unwrap().mic_muted = Some(muted);
	Ok(())
}

/// Big knob turn: the playing app's volume (falls back to the loudest app). Blocking.
pub fn change_app_volume(ticks: i64, now: Instant) {
	let app = STATE
		.lock()
		.unwrap()
		.track
		.as_ref()
		.map(|t| t.app.clone())
		.unwrap_or_default();
	match imp::change_app_volume(&app, ticks as f32 * APP_STEP) {
		Ok(Some((level, exe))) => {
			let name = if app.is_empty() {
				app_name(&exe)
			} else {
				app_name(&app)
			};
			STATE.lock().unwrap().volume = Some((level, name, now + OVERLAY));
		}
		Ok(None) => log::info!("pages: no audio session for {app:?}"),
		Err(error) => log::warn!("pages: app volume: {error:#}"),
	}
}

#[cfg(windows)]
mod imp {
	use super::{Output, Track};
	use std::time::Duration;
	use windows::Media::Control::{
		GlobalSystemMediaTransportControlsSession,
		GlobalSystemMediaTransportControlsSessionManager,
		GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
	};
	use windows::Storage::Streams::DataReader;
	use windows::Win32::Devices::FunctionDiscovery::{
		PKEY_Device_DeviceDesc, PKEY_DeviceInterface_FriendlyName,
	};
	use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
	use windows::Win32::Media::Audio::{
		DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
		IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eMultimedia,
		eRender,
	};
	use windows::Win32::System::Com::{
		CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
		STGM_READ,
	};
	use windows::core::{GUID, Interface, PCWSTR};

	fn com() {
		unsafe {
			let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
		}
	}

	fn session() -> Option<GlobalSystemMediaTransportControlsSession> {
		com();
		let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
			.ok()?
			.join()
			.ok()?;
		manager.GetCurrentSession().ok()
	}

	/// 100 ns ticks since 1601 for "now".
	fn now_ticks() -> i64 {
		let unix = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.unwrap_or_default();
		(unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
	}

	pub fn current_track() -> Option<Track> {
		let s = session()?;
		let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
		let title = props.Title().ok()?.to_string();
		let artist = props.Artist().map(|a| a.to_string()).unwrap_or_default();
		let playing = s
			.GetPlaybackInfo()
			.and_then(|p| p.PlaybackStatus())
			.is_ok_and(|st| st == Status::Playing);
		let position = s.GetTimelineProperties().ok().and_then(|t| {
			let len = t.EndTime().ok()?.Duration;
			let pos = t.Position().ok()?.Duration;
			let updated = t.LastUpdatedTime().ok()?.UniversalTime;
			if len <= 0 {
				return None;
			}
			let since = Duration::from_nanos(((now_ticks() - updated).max(0) as u64) * 100);
			let len = Duration::from_nanos(len as u64 * 100);
			let pos = Duration::from_nanos(pos.max(0) as u64 * 100);
			Some((super::extrapolate(pos, len, since, playing), len))
		});
		let app = s
			.SourceAppUserModelId()
			.map(|a| a.to_string())
			.unwrap_or_default();
		if title.trim().is_empty() && artist.trim().is_empty() {
			return None;
		}
		Some(Track {
			title,
			artist,
			playing,
			position,
			app,
			cover: None,
		})
	}

	pub fn cover() -> Option<String> {
		let s = session()?;
		let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
		let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
		let size = stream.Size().ok()?;
		if size == 0 || size > 4 * 1024 * 1024 {
			return None;
		}
		let kind = stream
			.ContentType()
			.map(|c| c.to_string())
			.ok()
			.filter(|c| c.starts_with("image/"))
			.unwrap_or_else(|| "image/png".to_owned());
		let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
		let op: windows_future::IAsyncOperation<u32> =
			reader.LoadAsync(size as u32).ok()?.cast().ok()?;
		let got = op.join().ok()?;
		let mut bytes = vec![0u8; got as usize];
		reader.ReadBytes(&mut bytes).ok()?;
		Some(format!(
			"data:{kind};base64,{}",
			super::super::base64(&bytes)
		))
	}

	pub fn play_pause() -> anyhow::Result<()> {
		let s = session().ok_or_else(|| anyhow::anyhow!("nothing is playing"))?;
		s.TryTogglePlayPauseAsync()?.join()?;
		Ok(())
	}

	pub fn next() -> anyhow::Result<()> {
		let s = session().ok_or_else(|| anyhow::anyhow!("nothing is playing"))?;
		s.TrySkipNextAsync()?.join()?;
		Ok(())
	}

	fn enumerator() -> anyhow::Result<IMMDeviceEnumerator> {
		com();
		Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? })
	}

	fn device_id(d: &IMMDevice) -> Option<String> {
		unsafe {
			let p = d.GetId().ok()?;
			let s = p.to_string().ok();
			CoTaskMemFree(Some(p.0 as _));
			s
		}
	}

	fn prop(d: &IMMDevice, key: &windows::Win32::Foundation::PROPERTYKEY) -> String {
		unsafe {
			d.OpenPropertyStore(STGM_READ)
				.and_then(|store| store.GetValue(key))
				.map(|v| v.to_string())
				.unwrap_or_default()
		}
	}

	fn outputs(e: &IMMDeviceEnumerator) -> anyhow::Result<Vec<IMMDevice>> {
		unsafe {
			let c = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
			let n = c.GetCount()?;
			Ok((0..n).filter_map(|i| c.Item(i).ok()).collect())
		}
	}

	pub fn output() -> Option<Output> {
		let e = enumerator().ok()?;
		let d = unsafe { e.GetDefaultAudioEndpoint(eRender, eConsole).ok()? };
		let muted = unsafe {
			d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
				.and_then(|v| v.GetMute())
				.is_ok_and(|m| m.as_bool())
		};
		Some(Output {
			kind: prop(&d, &PKEY_Device_DeviceDesc),
			device: prop(&d, &PKEY_DeviceInterface_FriendlyName),
			muted,
			can_flip: outputs(&e).map(|o| o.len() > 1).unwrap_or(false),
		})
	}

	mod policy {
		#![allow(non_snake_case, dead_code)]
		use windows::Win32::Media::Audio::ERole;
		use windows::core::{HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

		/// Windows' own (undocumented, stable since Windows 7) interface for the default device.
		/// Method names follow the C++ header; only the vtable order matters.
		#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
		pub unsafe trait IPolicyConfig: IUnknown {
			fn GetMixFormat(&self, id: PCWSTR, f: *mut *mut core::ffi::c_void) -> HRESULT;
			fn GetDeviceFormat(
				&self,
				id: PCWSTR,
				d: i32,
				f: *mut *mut core::ffi::c_void,
			) -> HRESULT;
			fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
			fn SetDeviceFormat(
				&self,
				id: PCWSTR,
				a: *mut core::ffi::c_void,
				b: *mut core::ffi::c_void,
			) -> HRESULT;
			fn GetProcessingPeriod(&self, id: PCWSTR, d: i32, a: *mut i64, b: *mut i64) -> HRESULT;
			fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
			fn GetShareMode(&self, id: PCWSTR, m: *mut core::ffi::c_void) -> HRESULT;
			fn SetShareMode(&self, id: PCWSTR, m: *mut core::ffi::c_void) -> HRESULT;
			fn GetPropertyValue(
				&self,
				id: PCWSTR,
				k: *const core::ffi::c_void,
				v: *mut core::ffi::c_void,
			) -> HRESULT;
			fn SetPropertyValue(
				&self,
				id: PCWSTR,
				k: *const core::ffi::c_void,
				v: *mut core::ffi::c_void,
			) -> HRESULT;
			fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
			fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
		}

		/// Set `id` as the default output for `role`.
		pub fn set_default(
			p: &IPolicyConfig,
			id: PCWSTR,
			role: ERole,
		) -> windows::core::Result<()> {
			unsafe { p.SetDefaultEndpoint(id, role).ok() }
		}
	}
	use policy::IPolicyConfig;

	const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

	/// Make the next active output the default (console + multimedia, like the Sound panel's
	/// "Set Default"; the communications default is left alone).
	pub fn flip_output() -> anyhow::Result<()> {
		let e = enumerator()?;
		let all = outputs(&e)?;
		let ids: Vec<String> = all.iter().filter_map(device_id).collect();
		if ids.len() < 2 {
			anyhow::bail!("only one output device");
		}
		let current = unsafe { e.GetDefaultAudioEndpoint(eRender, eConsole) }
			.ok()
			.and_then(|d| device_id(&d));
		let at = current
			.and_then(|c| ids.iter().position(|i| *i == c))
			.unwrap_or(ids.len() - 1);
		let next = &ids[(at + 1) % ids.len()];
		let wide: Vec<u16> = next.encode_utf16().chain(Some(0)).collect();
		unsafe {
			let cfg: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
			policy::set_default(&cfg, PCWSTR(wide.as_ptr()), eConsole)?;
			policy::set_default(&cfg, PCWSTR(wide.as_ptr()), eMultimedia)?;
		}
		Ok(())
	}

	/// Change the volume of `app`'s audio sessions by `delta`; no match = the loudest active
	/// session. Returns (new level, process exe).
	pub fn change_app_volume(app: &str, delta: f32) -> anyhow::Result<Option<(f32, String)>> {
		use windows::Win32::Media::Audio::AudioSessionStateActive;
		let e = enumerator()?;
		let tokens = super::app_tokens(app);
		unsafe {
			let d = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
			let mgr: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
			let list = mgr.GetSessionEnumerator()?;
			let mut matched: Vec<(ISimpleAudioVolume, String)> = Vec::new();
			let mut loudest: Option<(f32, ISimpleAudioVolume, String)> = None;
			for i in 0..list.GetCount()? {
				let Ok(ctl) = list.GetSession(i) else {
					continue;
				};
				let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else {
					continue;
				};
				let pid = ctl2.GetProcessId().unwrap_or(0);
				if pid == 0 {
					continue; // system sounds
				}
				let exe = crate::pages::winlist::process_exe(pid).unwrap_or_default();
				let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else {
					continue;
				};
				if !tokens.is_empty() && super::exe_matches(&exe, &tokens) {
					matched.push((vol, exe));
					continue;
				}
				let active = ctl.GetState().is_ok_and(|s| s == AudioSessionStateActive);
				let peak = ctl
					.cast::<IAudioMeterInformation>()
					.and_then(|m| m.GetPeakValue())
					.unwrap_or(0.0);
				if active && loudest.as_ref().is_none_or(|(p, _, _)| peak > *p) {
					loudest = Some((peak, vol, exe));
				}
			}
			if matched.is_empty()
				&& let Some((_, vol, exe)) = loudest
			{
				matched.push((vol, exe));
			}
			let Some((first, exe)) = matched.first() else {
				return Ok(None);
			};
			let level = (first.GetMasterVolume()? + delta).clamp(0.0, 1.0);
			for (vol, _) in &matched {
				vol.SetMasterVolume(level, std::ptr::null())?;
				if level > 0.0 {
					let _ = vol.SetMute(false, std::ptr::null());
				}
			}
			Ok(Some((level, exe.clone())))
		}
	}
}

#[cfg(not(windows))]
mod imp {
	use super::{Output, Track};
	pub fn current_track() -> Option<Track> {
		None
	}
	pub fn cover() -> Option<String> {
		None
	}
	pub fn output() -> Option<Output> {
		None
	}
	pub fn play_pause() -> anyhow::Result<()> {
		anyhow::bail!("media control is Windows only")
	}
	pub fn next() -> anyhow::Result<()> {
		anyhow::bail!("media control is Windows only")
	}
	pub fn flip_output() -> anyhow::Result<()> {
		anyhow::bail!("output switching is Windows only")
	}
	pub fn change_app_volume(_: &str, _: f32) -> anyhow::Result<Option<(f32, String)>> {
		Ok(None)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn app_ids_match_their_processes() {
		let spotify = app_tokens("Spotify.exe");
		assert!(exe_matches(
			"C:\\Users\\g\\AppData\\Roaming\\Spotify\\Spotify.exe",
			&spotify
		));
		let store = app_tokens("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify");
		assert!(exe_matches("Spotify.exe", &store));
		assert!(exe_matches("msedge.exe", &app_tokens("MSEdge")));
		assert!(exe_matches("chrome.exe", &app_tokens("Chrome")));
		assert!(!exe_matches("chrome.exe", &spotify));
		assert!(!exe_matches("a.exe", &spotify), "too short to match");
		// Firefox reports a hash: no tokens, so the loudest session is used instead.
		assert!(app_tokens("308046B0AF4A39CB").is_empty());
	}

	#[test]
	fn app_names_read_well() {
		assert_eq!(app_name("Spotify.exe"), "Spotify");
		assert_eq!(
			app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
			"Spotify"
		);
		assert_eq!(app_name("MSEdge"), "Edge");
		assert_eq!(app_name("chrome"), "Chrome");
		assert_eq!(app_name("C:\\Apps\\foobar2000.exe"), "Foobar2000");
	}

	#[test]
	fn elapsed_time_runs_on_while_playing() {
		let len = Duration::from_secs(200);
		let pos = Duration::from_secs(50);
		let since = Duration::from_secs(10);
		assert_eq!(extrapolate(pos, len, since, true), Duration::from_secs(60));
		assert_eq!(extrapolate(pos, len, since, false), pos);
		assert_eq!(
			extrapolate(pos, len, Duration::from_secs(500), true),
			len,
			"capped"
		);
	}

	#[test]
	fn clock_format() {
		assert_eq!(clock(Duration::from_secs(83)), "1:23");
		assert_eq!(clock(Duration::from_secs(725)), "12:05");
		assert_eq!(clock(Duration::from_secs(3723)), "1:02:03");
	}
}
