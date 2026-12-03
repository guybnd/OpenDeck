//! Microphone capture on its own thread (cpal streams aren't Send everywhere), plus the pure
//! helpers that turn device audio into the 16 kHz mono f32 Whisper wants.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const WHISPER_RATE: u32 = 16_000;
/// Hard cap so a stuck key can't eat memory: 5 minutes of device audio.
const MAX_SECONDS: usize = 300;
/// Audio kept from just before the key press while the mic stays open between presses, so the
/// first word isn't lost (NVIDIA Broadcast and other mics need a moment to wake up).
pub const PREROLL_MS: usize = 500; // kept: 0.5-1 s

/// Give the audio callback thread top priority, so a busy CPU (builds, games) can't make the
/// device overrun and drop audio.
fn boost_this_thread() {
	#[cfg(windows)]
	unsafe {
		use windows::Win32::System::Threading::{
			GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
		};
		if let Err(error) = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) {
			log::warn!("push-to-talk: can't raise the audio thread priority: {error}");
		}
	}
}

/// Add device samples to the buffer. While not recording, keep only the last `keep`..`2*keep`
/// samples (the pre-roll); while recording, keep everything up to `cap`. Returns the peak of
/// `data`.
fn push(buf: &mut Vec<f32>, data: &[f32], recording: bool, keep: usize, cap: usize) -> f32 {
	let peak = data.iter().fold(0.0f32, |m, s| m.max(s.abs()));
	if recording {
		let room = cap.saturating_sub(buf.len());
		buf.extend_from_slice(&data[..data.len().min(room)]);
	} else {
		buf.extend_from_slice(data);
		// Trim in batches (at 2x) so the audio callback isn't shifting memory every time.
		if buf.len() > keep * 2 {
			let extra = buf.len() - keep;
			buf.drain(..extra);
		}
	}
	peak
}
/// Gain cap for quiet microphones in `prepare`.
pub const MAX_GAIN: f32 = 20.0;

/// Loudest sample since the last [`take_peak`] (f32 bits; non-negative floats order like u32).
/// fork: name of the microphone that's open (for the deck's live view).
static OPEN_MIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The microphone that's open (empty before the first open).
pub fn open_mic() -> String {
	OPEN_MIC.lock().unwrap().clone()
}

static PEAK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Loudest sample (0..1) since the last call, for the deck's level meter.
pub fn take_peak() -> f32 {
	f32::from_bits(PEAK.swap(0, std::sync::atomic::Ordering::Relaxed))
}

/// A peak as a 0..1 meter reading: -55 dBFS (silence) .. -10 dBFS (loud).
pub fn meter(peak: f32) -> f32 {
	if peak <= 0.0 {
		return 0.0;
	}
	((20.0 * peak.log10() + 55.0) / 45.0).clamp(0.0, 1.0)
}

/// Below this peak (-80 dBFS) a recording is silence: no real mic is that quiet while you talk.
/// Pure zeros come from a stale stream (Windows rebuilt the audio devices under it) or a muted mic.
const SILENT_PEAK: f32 = 1e-4;

/// The recording has no sound at all (empty counts as not silent: that's a mis-press).
pub fn is_silent(samples: &[f32]) -> bool {
	!samples.is_empty() && samples.iter().all(|s| s.abs() < SILENT_PEAK)
}

/// Exact digital zeros: what a dead or orphaned device gives. Even a denoised quiet room (NVIDIA
/// Broadcast, -109 dBFS) is not all zeros.
pub fn is_zero(samples: &[f32]) -> bool {
	!samples.is_empty() && samples.iter().all(|s| *s == 0.0)
}

/// Peak and RMS level in dBFS (for the log, so a quiet or wrong mic shows up).
pub fn levels(samples: &[f32]) -> (f32, f32) {
	if samples.is_empty() {
		return (f32::NEG_INFINITY, f32::NEG_INFINITY);
	}
	let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
	let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
	(20.0 * peak.log10(), 20.0 * rms.log10())
}

/// Average interleaved channels into mono.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
	if channels <= 1 {
		return interleaved.to_vec();
	}
	interleaved
		.chunks(channels)
		.map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
		.collect()
}

/// Resample with an anti-alias low-pass first when going down (e.g. a 48 kHz mic to 16 kHz).
/// Without it, everything above 8 kHz folds back into the speech band as noise.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
	if from > to {
		linear(
			&lowpass(input, to as f32 / 2.0 * 0.9 / from as f32),
			from,
			to,
		)
	} else {
		linear(input, from, to)
	}
}

/// Windowed-sinc FIR low-pass. `cutoff` is in cycles per input sample (0..0.5).
pub fn lowpass(input: &[f32], cutoff: f32) -> Vec<f32> {
	const TAPS: usize = 63;
	let mid = (TAPS / 2) as f32;
	let mut kernel: Vec<f32> = (0..TAPS)
		.map(|i| {
			let x = i as f32 - mid;
			let sinc = if x == 0.0 {
				2.0 * cutoff
			} else {
				(2.0 * std::f32::consts::PI * cutoff * x).sin() / (std::f32::consts::PI * x)
			};
			// Blackman window.
			let t = 2.0 * std::f32::consts::PI * i as f32 / (TAPS - 1) as f32;
			sinc * (0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos())
		})
		.collect();
	let sum: f32 = kernel.iter().sum();
	kernel.iter_mut().for_each(|k| *k /= sum);
	let half = TAPS / 2;
	(0..input.len())
		.map(|n| {
			let mut acc = 0.0;
			for (k, w) in kernel.iter().enumerate() {
				if let Some(x) = (n + k).checked_sub(half).and_then(|i| input.get(i)) {
					acc += x * w;
				}
			}
			acc
		})
		.collect()
}

/// Linear-interpolation resample (no filtering).
pub fn linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
	if from == to || input.is_empty() {
		return input.to_vec();
	}
	let ratio = from as f64 / to as f64;
	let out_len = ((input.len() as f64) / ratio).floor() as usize;
	(0..out_len)
		.map(|i| {
			let pos = i as f64 * ratio;
			let idx = pos as usize;
			let frac = (pos - idx as f64) as f32;
			let a = input[idx];
			let b = *input.get(idx + 1).unwrap_or(&a);
			a + (b - a) * frac
		})
		.collect()
}

/// Clean up 16 kHz speech for Whisper: remove DC offset, trim silence at both ends (keeping a
/// little margin), and bring quiet recordings up to a healthy level (gain capped so room noise
/// isn't blown up).
pub fn prepare(samples: &[f32]) -> Vec<f32> {
	if samples.is_empty() {
		return Vec::new();
	}
	let mean = samples.iter().sum::<f32>() / samples.len() as f32;
	let centred: Vec<f32> = samples.iter().map(|s| s - mean).collect();
	// 20 ms frames: speech starts/ends where the frame level passes 10% of the loudest frame.
	const FRAME: usize = WHISPER_RATE as usize / 50;
	let rms: Vec<f32> = centred
		.chunks(FRAME)
		.map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt())
		.collect();
	let loudest = rms.iter().cloned().fold(0.0, f32::max);
	if loudest < 1e-4 {
		return centred;
	}
	let threshold = (loudest * 0.1).max(0.002);
	let first = rms.iter().position(|r| *r > threshold).unwrap_or(0);
	let last = rms
		.iter()
		.rposition(|r| *r > threshold)
		.unwrap_or(rms.len() - 1);
	let margin = 15; // 300 ms
	let start = first.saturating_sub(margin) * FRAME;
	let end = ((last + 1 + margin) * FRAME).min(centred.len());
	let speech = &centred[start..end];
	let peak = speech.iter().fold(0.0f32, |m, s| m.max(s.abs()));
	// Up to 26 dB: Guy's mic peaks around -26 dBFS.
	let gain = (0.9 / peak).clamp(1.0, MAX_GAIN);
	speech.iter().map(|s| (s * gain).clamp(-1.0, 1.0)).collect()
}

/// Write mono f32 audio as a 16-bit PCM WAV (the "last recording" kept for tuning).
pub fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
	let data: Vec<u8> = samples
		.iter()
		.flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
		.collect();
	let mut v = Vec::with_capacity(44 + data.len());
	v.extend(b"RIFF");
	v.extend((36 + data.len() as u32).to_le_bytes());
	v.extend(b"WAVEfmt ");
	v.extend(16u32.to_le_bytes());
	v.extend(1u16.to_le_bytes());
	v.extend(1u16.to_le_bytes());
	v.extend(rate.to_le_bytes());
	v.extend((rate * 2).to_le_bytes());
	v.extend(2u16.to_le_bytes());
	v.extend(16u16.to_le_bytes());
	v.extend(b"data");
	v.extend((data.len() as u32).to_le_bytes());
	v.extend(data);
	v
}

/// Recordings kept (newest first) so transcription can be tuned on real speech. Local only.
pub const KEEP: usize = 5;

/// Save as `last.wav`, shifting older ones to `last-1.wav` .. `last-4.wav`.
fn keep_recording(mono: &[f32], rate: u32) {
	let dir = crate::model::dir();
	let name = |i: usize| {
		dir.join(if i == 0 {
			"last.wav".to_owned()
		} else {
			format!("last-{i}.wav")
		})
	};
	// fork: the folder may not exist outside the Claude sandbox (models live in its copy).
	let _ = std::fs::create_dir_all(&dir);
	for i in (0..KEEP - 1).rev() {
		let _ = std::fs::rename(name(i), name(i + 1));
	}
	if let Err(error) = std::fs::write(name(0), wav_bytes(mono, rate)) {
		log::warn!("can't save {}: {error}", name(0).display());
	}
}

enum Command {
	/// Open the mic (if needed) without recording, so the next press starts instantly.
	Warm(String),
	/// Microphone name ("" = the Windows default input).
	Start(String, mpsc::Sender<anyhow::Result<()>>),
	/// Stop recording; `keep_open` leaves the mic warm for the next press.
	Stop(bool, mpsc::Sender<Vec<f32>>),
}

pub struct Recorder {
	tx: mpsc::Sender<Command>,
}

struct Active {
	_stream: cpal::Stream,
	buffer: Arc<Mutex<Vec<f32>>>,
	recording: Arc<AtomicBool>,
	/// Set by the stream's error callback (device gone): reopen before the next recording.
	dead: Arc<AtomicBool>,
	/// The mic setting it was opened for.
	mic: String,
	rate: u32,
	channels: usize,
}

fn device_name(device: &cpal::Device) -> String {
	device
		.description()
		.map(|d| d.name().to_owned())
		.unwrap_or_else(|_| "?".to_owned())
}

/// Input device names, plus the name of the current default (for the settings panel).
pub fn microphones() -> (Vec<String>, Option<String>) {
	let host = cpal::default_host();
	let names = host
		.input_devices()
		.map(|d| d.map(|d| device_name(&d)).collect())
		.unwrap_or_default();
	(names, host.default_input_device().map(|d| device_name(&d)))
}

/// The named microphone, else the default one (a missing named mic falls back, with a warning).
fn pick(host: &cpal::Host, mic: &str) -> anyhow::Result<cpal::Device> {
	if !mic.is_empty() {
		if let Some(device) = host.input_devices()?.find(|d| device_name(d) == mic) {
			return Ok(device);
		}
		log::warn!("push-to-talk: microphone {mic:?} not found, using the default");
	}
	host.default_input_device()
		.ok_or_else(|| anyhow::anyhow!("no microphone found"))
}

/// fork: virtual mics (NVIDIA Broadcast and friends) only relay another mic, so a real one is
/// tried first when falling back.
fn is_virtual(name: &str) -> bool {
	let n = name.to_lowercase();
	[
		"nvidia broadcast",
		"virtual",
		"sonar",
		"cable output",
		"vb-audio",
		"voicemeeter",
	]
	.iter()
	.any(|v| n.contains(v))
}

/// Mics to try when `silent` gives no sound: every other input, real ones first.
pub fn fallback_order(names: &[String], silent: &str) -> Vec<String> {
	let mut out: Vec<String> = names.iter().filter(|n| *n != silent).cloned().collect();
	out.sort_by_key(|n| is_virtual(n));
	out.dedup();
	out
}

/// Open `name` briefly and say whether it gives any sound at all (a working mic always has
/// some room noise; a dead or orphaned one gives exact zeros).
fn has_sound(name: &str) -> bool {
	let Ok(a) = open(name, Some(name)) else {
		return false;
	};
	std::thread::sleep(std::time::Duration::from_millis(400));
	let raw = std::mem::take(&mut *a.buffer.lock().unwrap());
	let mono = to_mono(&raw, a.channels);
	let peak = levels(&mono).0;
	log::info!("push-to-talk: probe {name:?}: peak {peak:.1} dBFS");
	!mono.is_empty() && !is_zero(&mono)
}

/// The first mic in `order` that gives sound.
fn first_with_sound(order: &[String]) -> Option<String> {
	order.iter().find(|name| has_sound(name)).cloned()
}

/// `device`: open this exact input instead of the one `mic` (the setting) picks.
fn open(mic: &str, device: Option<&str>) -> anyhow::Result<Active> {
	let host = cpal::default_host();
	let device = match device {
		Some(name) => host
			.input_devices()?
			.find(|d| device_name(d) == name)
			.ok_or_else(|| anyhow::anyhow!("microphone {name:?} is gone"))?,
		None => pick(&host, mic)?,
	};
	let supported = device.default_input_config()?;
	let format = supported.sample_format();
	let config = supported.config();
	let rate = config.sample_rate;
	let channels = config.channels as usize;
	let buffer = Arc::new(Mutex::new(Vec::<f32>::new()));
	let recording = Arc::new(AtomicBool::new(false));
	let dead = Arc::new(AtomicBool::new(false));
	let cap = rate as usize * channels * MAX_SECONDS;
	let keep = rate as usize * channels * PREROLL_MS / 1000;

	macro_rules! stream {
		($t:ty) => {{
			let buf = buffer.clone();
			let rec = recording.clone();
			let mut scratch = Vec::<f32>::new();
			let mut boosted = false;
			let gone = dead.clone();
			device.build_input_stream::<$t, _, _>(
				config,
				move |data: &[$t], _| {
					if !boosted {
						boosted = true;
						boost_this_thread();
					}
					scratch.clear();
					scratch.extend(
						data.iter()
							.map(|s| <f32 as cpal::FromSample<$t>>::from_sample_(*s)),
					);
					let on = rec.load(Ordering::Relaxed);
					let peak = push(&mut buf.lock().unwrap(), &scratch, on, keep, cap);
					if on {
						PEAK.fetch_max(peak.to_bits(), Ordering::Relaxed);
					}
				},
				move |error| {
					log::error!("microphone stream error: {error}");
					gone.store(true, Ordering::Relaxed);
				},
				None,
			)?
		}};
	}
	let stream = match format {
		cpal::SampleFormat::F32 => stream!(f32),
		cpal::SampleFormat::I16 => stream!(i16),
		cpal::SampleFormat::U16 => stream!(u16),
		cpal::SampleFormat::I32 => stream!(i32),
		other => anyhow::bail!("unsupported microphone sample format {other:?}"),
	};
	stream.play()?;
	let name = device_name(&device);
	log::info!("push-to-talk: mic open: {name:?} at {rate} Hz, {channels} ch, {format:?}");
	*OPEN_MIC.lock().unwrap() = name;
	Ok(Active {
		_stream: stream,
		buffer,
		recording,
		dead,
		mic: mic.to_owned(),
		rate,
		channels,
	})
}

impl Recorder {
	pub fn spawn() -> Self {
		let (tx, rx) = mpsc::channel::<Command>();
		std::thread::spawn(move || {
			let mut active: Option<Active> = None;
			// fork: a live mic used instead of the setting's, after that one gave pure silence
			// (2026-12-03: NVIDIA Broadcast lost its source mic and relayed zeros for hours).
			let mut fallback: Option<String> = None;
			// Reuse the open stream when it's for the same mic setting.
			let ensure = |active: &mut Option<Active>,
			              fallback: &mut Option<String>,
			              mic: &str|
			 -> anyhow::Result<()> {
				if active.as_ref().is_some_and(|a| a.mic != mic) {
					*fallback = None;
				}
				if active
					.as_ref()
					.is_none_or(|a| a.mic != mic || a.dead.load(Ordering::Relaxed))
				{
					*active = None;
					*active = Some(match open(mic, fallback.as_deref()) {
						Ok(a) => a,
						// The fallback mic went away: back to the setting's.
						Err(_) if fallback.take().is_some() => open(mic, None)?,
						Err(error) => return Err(error),
					});
				}
				Ok(())
			};
			for command in rx {
				match command {
					Command::Warm(mic) => {
						if let Err(error) = ensure(&mut active, &mut fallback, &mic) {
							log::warn!("push-to-talk: can't warm the mic: {error:#}");
						}
					}
					Command::Start(mic, reply) => {
						let result = ensure(&mut active, &mut fallback, &mic);
						if let Some(a) = &active {
							a.recording.store(true, Ordering::Relaxed);
						}
						let _ = reply.send(result);
					}
					Command::Stop(keep_open, reply) => {
						let samples = match active.take() {
							Some(a) => {
								let (rate, channels) = (a.rate, a.channels);
								a.recording.store(false, Ordering::Relaxed);
								let buffer = a.buffer.clone();
								let mic = a.mic.clone();
								if keep_open {
									active = Some(a);
								} else {
									// Drop the stream first so the last callback has finished.
									drop(a);
								}
								let raw = std::mem::take(&mut *buffer.lock().unwrap());
								let mono = to_mono(&raw, channels);
								let (peak, rms) = levels(&mono);
								log::info!(
									"push-to-talk: {:.2}s, peak {peak:.1} dBFS, rms {rms:.1} dBFS",
									mono.len() as f32 / rate as f32
								);
								// fork: a kept-open stream can go silent for good when Windows
								// rebuilds the audio devices (2026-12-03). Reopen it now so the
								// next press works; the caller alerts instead of transcribing.
								// A freshly opened mic that is still silent is dead (or relays a dead
								// one): switch to another input that gives sound, real mics first.
								if is_zero(&mono) {
									let silent = open_mic();
									log::warn!(
										"push-to-talk: no sound from {silent:?}: looking for a live mic"
									);
									active = None;
									let order = fallback_order(&microphones().0, &silent);
									match first_with_sound(&order) {
										Some(live) => {
											log::warn!(
												"push-to-talk: using {live:?} instead of {silent:?} until the mic setting changes"
											);
											fallback = Some(live);
										}
										None => {
											log::warn!("push-to-talk: no other mic gives sound");
											fallback = None;
										}
									}
									if keep_open
										&& let Err(error) = ensure(&mut active, &mut fallback, &mic)
									{
										log::warn!("push-to-talk: can't reopen the mic: {error:#}");
									}
								}
								keep_recording(&mono, rate);
								resample(&mono, rate, WHISPER_RATE)
							}
							None => Vec::new(),
						};
						let _ = reply.send(samples);
					}
				}
			}
		});
		Self { tx }
	}

	/// Open the mic now (no recording), so the next press is instant.
	pub fn warm(&self, mic: &str) {
		let _ = self.tx.send(Command::Warm(mic.to_owned()));
	}

	pub fn start(&self, mic: &str) -> anyhow::Result<()> {
		let (tx, rx) = mpsc::channel();
		self.tx.send(Command::Start(mic.to_owned(), tx))?;
		rx.recv()?
	}

	/// Stop and return 16 kHz mono audio (empty if nothing was recording). `keep_open` leaves
	/// the mic open (warm) for the next press.
	pub fn stop(&self, keep_open: bool) -> Vec<f32> {
		let (tx, rx) = mpsc::channel();
		if self.tx.send(Command::Stop(keep_open, tx)).is_err() {
			return Vec::new();
		}
		rx.recv().unwrap_or_default()
	}
}

/// A 16-bit PCM WAV (for the `transcribe-wav` self-test) as mono samples at its own rate.
pub fn read_wav_raw(bytes: &[u8]) -> anyhow::Result<(Vec<f32>, u32)> {
	let u16_at = |i: usize| {
		bytes
			.get(i..i + 2)
			.map(|b| u16::from_le_bytes([b[0], b[1]]))
	};
	let u32_at = |i: usize| {
		bytes
			.get(i..i + 4)
			.map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
	};
	if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
		anyhow::bail!("not a WAV file");
	}
	let (mut pos, mut fmt, mut data) = (12usize, None, None);
	while let (Some(id), Some(len)) = (bytes.get(pos..pos + 4), u32_at(pos + 4)) {
		let body = pos + 8;
		match id {
			b"fmt " => {
				fmt = Some((
					u16_at(body),
					u16_at(body + 2),
					u32_at(body + 4),
					u16_at(body + 14),
				))
			}
			b"data" => data = bytes.get(body..(body + len as usize).min(bytes.len())),
			_ => {}
		}
		pos = body + len as usize + (len as usize & 1);
	}
	let Some((Some(1), Some(channels), Some(rate), Some(16))) = fmt else {
		anyhow::bail!("only 16-bit PCM WAV is supported");
	};
	let data = data.ok_or_else(|| anyhow::anyhow!("WAV has no data"))?;
	let samples: Vec<f32> = data
		.as_chunks::<2>()
		.0
		.iter()
		.map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
		.collect();
	Ok((to_mono(&samples, channels as usize), rate))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn meter_scale() {
		assert_eq!(meter(0.0), 0.0);
		assert_eq!(meter(1.0), 1.0);
		assert!((meter(10f32.powf(-32.5 / 20.0)) - 0.5).abs() < 0.01);
		PEAK.fetch_max(0.25f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
		PEAK.fetch_max(0.5f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
		PEAK.fetch_max(0.1f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
		assert_eq!(take_peak(), 0.5);
		assert_eq!(take_peak(), 0.0);
	}

	fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
		let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
		let mut v = Vec::new();
		v.extend(b"RIFF");
		v.extend((36 + data.len() as u32).to_le_bytes());
		v.extend(b"WAVEfmt ");
		v.extend(16u32.to_le_bytes());
		v.extend(1u16.to_le_bytes());
		v.extend(channels.to_le_bytes());
		v.extend(rate.to_le_bytes());
		v.extend((rate * channels as u32 * 2).to_le_bytes());
		v.extend((channels * 2).to_le_bytes());
		v.extend(16u16.to_le_bytes());
		v.extend(b"data");
		v.extend((data.len() as u32).to_le_bytes());
		v.extend(data);
		v
	}

	#[test]
	fn reads_pcm_wav() {
		let stereo_32k = wav(32_000, 2, &[16384, 16384, -16384, -16384, 0, 0, 0, 0]);
		let (mono, rate) = read_wav_raw(&stereo_32k).unwrap();
		assert_eq!((mono.len(), rate), (4, 32_000));
		assert!((mono[0] - 0.5).abs() < 1e-3);
		assert!(read_wav_raw(b"nope").is_err());
	}

	#[test]
	fn silence_is_only_near_zero_audio() {
		assert!(is_silent(&[0.0; 1000]));
		assert!(is_silent(&[0.00005, -0.00005, 0.0]));
		assert!(!is_silent(&[]), "empty is a mis-press, not silence");
		assert!(!is_silent(&tone(300.0, WHISPER_RATE, 0.1)));
		// Guy's quietest real recordings peak around -27 dBFS; a -60 dBFS hiss isn't silence.
		assert!(!is_silent(&[0.0, 0.001, 0.0]));
		assert!(is_zero(&[0.0; 10]));
		assert!(!is_zero(&[0.0, 1e-6]), "a denoised room is quiet, not dead");
		assert!(!is_zero(&[]));
	}

	#[test]
	fn fallback_tries_real_mics_before_virtual_ones() {
		let names: Vec<String> = [
			"Microphone (NVIDIA Broadcast)",
			"Microphone (USB Audio Device)",
			"Microphone (Maono Fairy)",
			"CABLE Output (VB-Audio Virtual Cable)",
		]
		.map(String::from)
		.to_vec();
		assert_eq!(
			fallback_order(&names, "Microphone (NVIDIA Broadcast)"),
			[
				"Microphone (USB Audio Device)",
				"Microphone (Maono Fairy)",
				"CABLE Output (VB-Audio Virtual Cable)"
			]
		);
		assert_eq!(
			fallback_order(&names, "Microphone (Maono Fairy)")[..2],
			[
				"Microphone (USB Audio Device)",
				"Microphone (NVIDIA Broadcast)"
			]
		);
		assert!(fallback_order(&[], "x").is_empty());
	}

	#[test]
	fn mono_averages_channels() {
		assert_eq!(to_mono(&[1.0, 0.0, 0.5, 0.5], 2), [0.5, 0.5]);
		assert_eq!(to_mono(&[0.1, 0.2], 1), [0.1, 0.2]);
	}

	#[test]
	fn resample_lengths_and_values() {
		let one_sec_48k: Vec<f32> = (0..48_000).map(|i| (i % 100) as f32 / 100.0).collect();
		assert_eq!(resample(&one_sec_48k, 48_000, 16_000).len(), 16_000);
		assert_eq!(resample(&[0.0, 1.0], 16_000, 16_000), [0.0, 1.0]);
		let up = linear(&[0.0, 1.0], 8_000, 16_000);
		assert_eq!(up.len(), 4);
		assert!((up[1] - 0.5).abs() < 1e-6);
	}

	fn tone(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
		(0..(rate as f32 * secs) as usize)
			.map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin() * 0.5)
			.collect()
	}

	fn rms(x: &[f32]) -> f32 {
		let x = &x[x.len() / 4..x.len() * 3 / 4];
		(x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
	}

	#[test]
	fn downsampling_keeps_speech_and_drops_aliases() {
		// 1 kHz (speech band) passes; 12 kHz would alias to 4 kHz without the filter.
		let speech = resample(&tone(1_000.0, 48_000, 0.5), 48_000, 16_000);
		assert!((rms(&speech) - 0.354).abs() < 0.02, "{}", rms(&speech));
		let hiss = resample(&tone(12_000.0, 48_000, 0.5), 48_000, 16_000);
		assert!(rms(&hiss) < 0.01, "aliased: {}", rms(&hiss));
		assert!(rms(&linear(&tone(12_000.0, 48_000, 0.5), 48_000, 16_000)) > 0.1);
	}

	#[test]
	fn prepare_trims_centres_and_boosts() {
		let rate = WHISPER_RATE as usize;
		let mut x = vec![0.01; rate]; // 1 s of DC-offset silence
		x.extend(
			tone(300.0, WHISPER_RATE, 1.0)
				.iter()
				.map(|s| s * 0.2 + 0.01),
		);
		x.extend(vec![0.01; rate]);
		let out = prepare(&x);
		assert!(
			out.len() <= rate * 17 / 10 && out.len() > rate,
			"trimmed to ~1.6 s: {}",
			out.len()
		);
		let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
		assert!((peak - 0.9).abs() < 0.02, "boosted: {peak}");
		assert!(
			out.iter().take(100).all(|s| s.abs() < 0.01),
			"no DC offset left"
		);
		assert!(prepare(&[]).is_empty());
		assert_eq!(prepare(&[0.0; 10]), [0.0; 10]);
	}

	#[test]
	fn quiet_mic_is_boosted_to_a_healthy_level() {
		// Guy's mic: peaks around -26 dBFS (0.05); tone() peaks at 0.5.
		let x: Vec<f32> = tone(300.0, WHISPER_RATE, 1.0)
			.iter()
			.map(|s| s * 0.1)
			.collect();
		let out = prepare(&x);
		let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
		assert!((peak - 0.9).abs() < 0.02, "boosted: {peak}");
	}

	#[test]
	fn preroll_keeps_only_the_last_bit_until_recording() {
		let mut buf = Vec::new();
		assert_eq!(push(&mut buf, &[0.1, -0.5, 0.2], false, 2, 10), 0.5);
		assert_eq!(buf, [0.1, -0.5, 0.2], "trimmed in batches");
		push(&mut buf, &[0.9, 0.8], false, 2, 10);
		assert_eq!(buf, [0.9, 0.8], "back to the last 2 once over 2x");
		push(&mut buf, &[0.3, 0.4, 0.5], true, 2, 6);
		assert_eq!(buf, [0.9, 0.8, 0.3, 0.4, 0.5]);
		push(&mut buf, &[0.6, 0.7], true, 2, 6);
		assert_eq!(buf.len(), 6, "capped");
	}

	#[test]
	fn levels_in_dbfs() {
		let (peak, rms) = levels(&tone(300.0, WHISPER_RATE, 1.0));
		// tone() is a half-scale sine: peak -6 dB, rms -9 dB.
		assert!((peak + 6.0).abs() < 0.1, "peak: {peak}");
		assert!((rms + 9.0).abs() < 0.2, "rms: {rms}");
		assert_eq!(levels(&[]).0, f32::NEG_INFINITY);
	}

	#[test]
	fn wav_round_trip() {
		let x = [0.0, 0.5, -0.5];
		let (back, rate) = read_wav_raw(&wav_bytes(&x, 44_100)).unwrap();
		assert_eq!(rate, 44_100);
		assert!(back.iter().zip(x).all(|(a, b)| (a - b).abs() < 1e-3));
	}
}
