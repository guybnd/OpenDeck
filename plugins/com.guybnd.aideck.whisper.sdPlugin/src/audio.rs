//! Microphone capture on its own thread (cpal streams aren't Send everywhere), plus the pure
//! helpers that turn device audio into the 16 kHz mono f32 Whisper wants.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const WHISPER_RATE: u32 = 16_000;
/// Hard cap so a stuck key can't eat memory: 5 minutes of device audio.
const MAX_SECONDS: usize = 300;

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

/// Linear-interpolation resample. Good enough for speech recognition.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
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

enum Command {
	Start(mpsc::Sender<anyhow::Result<()>>),
	Stop(mpsc::Sender<Vec<f32>>),
}

pub struct Recorder {
	tx: mpsc::Sender<Command>,
}

struct Active {
	_stream: cpal::Stream,
	buffer: Arc<Mutex<Vec<f32>>>,
	rate: u32,
	channels: usize,
}

fn open() -> anyhow::Result<Active> {
	let host = cpal::default_host();
	let device = host
		.default_input_device()
		.ok_or_else(|| anyhow::anyhow!("no microphone found"))?;
	let supported = device.default_input_config()?;
	let format = supported.sample_format();
	let config = supported.config();
	let rate = config.sample_rate;
	let channels = config.channels as usize;
	let buffer = Arc::new(Mutex::new(Vec::<f32>::new()));
	let cap = rate as usize * channels * MAX_SECONDS;

	macro_rules! stream {
		($t:ty) => {{
			let buf = buffer.clone();
			device.build_input_stream::<$t, _, _>(
				config,
				move |data: &[$t], _| {
					let mut b = buf.lock().unwrap();
					if b.len() < cap {
						b.extend(
							data.iter()
								.map(|s| <f32 as cpal::FromSample<$t>>::from_sample_(*s)),
						);
					}
				},
				|error| log::error!("microphone stream error: {error}"),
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
	Ok(Active {
		_stream: stream,
		buffer,
		rate,
		channels,
	})
}

impl Recorder {
	pub fn spawn() -> Self {
		let (tx, rx) = mpsc::channel::<Command>();
		std::thread::spawn(move || {
			let mut active: Option<Active> = None;
			for command in rx {
				match command {
					Command::Start(reply) => {
						active = None;
						let result = open().map(|a| active = Some(a));
						let _ = reply.send(result);
					}
					Command::Stop(reply) => {
						let samples = match active.take() {
							Some(a) => {
								let (rate, channels) = (a.rate, a.channels);
								// Drop the stream first so the last callback has finished.
								let buffer = a.buffer.clone();
								drop(a);
								let raw = std::mem::take(&mut *buffer.lock().unwrap());
								resample(&to_mono(&raw, channels), rate, WHISPER_RATE)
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

	pub fn start(&self) -> anyhow::Result<()> {
		let (tx, rx) = mpsc::channel();
		self.tx.send(Command::Start(tx))?;
		rx.recv()?
	}

	/// Stop and return 16 kHz mono audio (empty if nothing was recording).
	pub fn stop(&self) -> Vec<f32> {
		let (tx, rx) = mpsc::channel();
		if self.tx.send(Command::Stop(tx)).is_err() {
			return Vec::new();
		}
		rx.recv().unwrap_or_default()
	}
}

/// Read a 16-bit PCM WAV (for the `transcribe-wav` self-test) as 16 kHz mono.
pub fn read_wav(bytes: &[u8]) -> anyhow::Result<Vec<f32>> {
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
	Ok(resample(
		&to_mono(&samples, channels as usize),
		rate,
		WHISPER_RATE,
	))
}

#[cfg(test)]
mod tests {
	use super::*;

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
		let out = read_wav(&stereo_32k).unwrap();
		assert_eq!(out.len(), 2);
		assert!((out[0] - 0.5).abs() < 1e-3);
		assert!(read_wav(b"nope").is_err());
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
		let up = resample(&[0.0, 1.0], 8_000, 16_000);
		assert_eq!(up.len(), 4);
		assert!((up[1] - 0.5).abs() < 1e-6);
	}
}
