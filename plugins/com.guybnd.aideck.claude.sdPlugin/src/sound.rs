//! Notification sounds, made here as WAVs so nothing ships as a file, plus volume for a WAV of
//! your own. Which one plays, and how loud, comes from [`crate::notify::Settings`].

use crate::notify::Sound;

const RATE: u32 = 22_050;

/// A built-in tone: (frequency Hz, length ms) per note, how fast it fades, its loudness.
struct Tone {
	notes: &'static [(f32, u32)],
	decay: f32,
	gain: f32,
}

/// Two short rising notes (the original "needs you" chime).
const CHIME: Tone = Tone {
	notes: &[(659.25, 110), (987.77, 190)],
	decay: 9.0,
	gain: 0.32,
};
/// One short high blip: barely there.
const TICK: Tone = Tone {
	notes: &[(1318.5, 70)],
	decay: 40.0,
	gain: 0.30,
};
/// A low, slow two-note bell.
const BELL: Tone = Tone {
	notes: &[(523.25, 180), (392.0, 360)],
	decay: 5.0,
	gain: 0.30,
};

fn tone(t: &Tone, volume: f32) -> Vec<i16> {
	let mut samples = Vec::new();
	for &(freq, ms) in t.notes {
		let n = RATE * ms / 1000;
		for i in 0..n {
			let s = i as f32 / RATE as f32;
			// Soft attack, exponential decay: a bell, not a beep.
			let attack = (i as f32 / (RATE as f32 * 0.008)).min(1.0);
			let decay = (-s * t.decay).exp();
			let wave = (s * freq * std::f32::consts::TAU).sin()
				+ 0.25 * (s * freq * 2.0 * std::f32::consts::TAU).sin();
			samples.push((wave * attack * decay * t.gain * volume * i16::MAX as f32) as i16);
		}
	}
	samples
}

fn wav(samples: &[i16]) -> Vec<u8> {
	let data_len = samples.len() as u32 * 2;
	let mut out = Vec::with_capacity(44 + data_len as usize);
	out.extend_from_slice(b"RIFF");
	out.extend_from_slice(&(36 + data_len).to_le_bytes());
	out.extend_from_slice(b"WAVEfmt ");
	out.extend_from_slice(&16u32.to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes()); // PCM
	out.extend_from_slice(&1u16.to_le_bytes()); // mono
	out.extend_from_slice(&RATE.to_le_bytes());
	out.extend_from_slice(&(RATE * 2).to_le_bytes());
	out.extend_from_slice(&2u16.to_le_bytes());
	out.extend_from_slice(&16u16.to_le_bytes());
	out.extend_from_slice(b"data");
	out.extend_from_slice(&data_len.to_le_bytes());
	for s in samples {
		out.extend_from_slice(&s.to_le_bytes());
	}
	out
}

/// The original chime at full volume (tests compare against it).
#[cfg(test)]
pub fn chime_wav() -> Vec<u8> {
	wav(&tone(&CHIME, 1.0))
}

/// Scale a 16-bit PCM WAV's samples by `volume` (0..1). Any other format comes back unchanged
/// (Windows plays it at its own level).
pub fn scale_wav(mut bytes: Vec<u8>, volume: f32) -> Vec<u8> {
	if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
		return bytes;
	}
	let mut pcm16 = false;
	let mut at = 12;
	while at + 8 <= bytes.len() {
		let id = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
		let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
		let body = at + 8;
		let end = (body + len).min(bytes.len());
		if &id == b"fmt " && end >= body + 16 {
			let format = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
			let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
			pcm16 = format == 1 && bits == 16;
		} else if &id == b"data" {
			if !pcm16 {
				return bytes;
			}
			for i in (body..end.saturating_sub(1)).step_by(2) {
				let s = i16::from_le_bytes([bytes[i], bytes[i + 1]]);
				let scaled = (s as f32 * volume).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
				bytes[i..i + 2].copy_from_slice(&scaled.to_le_bytes());
			}
			return bytes;
		}
		// Chunks are padded to an even length.
		at = body + len + (len & 1);
	}
	bytes
}

/// What to play: a WAV to play from memory, Windows' own notification sound, or nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum Play {
	Wav(Vec<u8>),
	System,
	Nothing,
}

/// The sound for these settings. `custom` reads the user's file (None = unreadable: falls back
/// to the chime so a moved file doesn't go silent).
pub fn pick(sound: Sound, volume: u8, custom: impl FnOnce() -> Option<Vec<u8>>) -> Play {
	let v = volume.min(100) as f32 / 100.0;
	if v <= 0.0 {
		return Play::Nothing;
	}
	match sound {
		Sound::Off => Play::Nothing,
		Sound::System => Play::System,
		Sound::Chime => Play::Wav(wav(&tone(&CHIME, v))),
		Sound::Tick => Play::Wav(wav(&tone(&TICK, v))),
		Sound::Bell => Play::Wav(wav(&tone(&BELL, v))),
		Sound::Custom => match custom() {
			Some(bytes) => Play::Wav(scale_wav(bytes, v)),
			None => Play::Wav(wav(&tone(&CHIME, v))),
		},
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn loudest(wav: &[u8]) -> i32 {
		wav[44..]
			.chunks(2)
			.map(|c| (i16::from_le_bytes([c[0], c[1]]) as i32).abs())
			.max()
			.unwrap_or(0)
	}

	#[test]
	fn valid_wav() {
		let wav = chime_wav();
		assert_eq!(&wav[0..4], b"RIFF");
		assert_eq!(&wav[8..16], b"WAVEfmt ");
		let riff = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
		assert_eq!(riff + 8, wav.len());
		let data = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
		assert_eq!(data + 44, wav.len());
		// ~300 ms of audio, and not silent.
		assert!((data / 2) as u32 > RATE / 4);
		assert!(loudest(&wav) > 3000);
	}

	#[test]
	fn volume_and_choices() {
		let Play::Wav(full) = pick(Sound::Chime, 100, || None) else {
			panic!()
		};
		let Play::Wav(quiet) = pick(Sound::Chime, 25, || None) else {
			panic!()
		};
		let (f, q) = (loudest(&full), loudest(&quiet));
		assert!(q * 3 < f && q > 0, "{q} vs {f}");
		assert_eq!(pick(Sound::Chime, 0, || None), Play::Nothing);
		assert_eq!(pick(Sound::Off, 80, || None), Play::Nothing);
		assert_eq!(pick(Sound::System, 80, || None), Play::System);
		for s in [Sound::Tick, Sound::Bell] {
			assert!(matches!(pick(s, 50, || None), Play::Wav(w) if loudest(&w) > 1000));
		}
		// A missing custom file falls back to the chime.
		assert!(matches!(pick(Sound::Custom, 50, || None), Play::Wav(_)));
	}

	#[test]
	fn scales_custom_pcm16_only() {
		let original = chime_wav();
		let half = scale_wav(original.clone(), 0.5);
		assert_eq!(half.len(), original.len());
		let (o, h) = (loudest(&original), loudest(&half));
		assert!((h - o / 2).abs() <= 1, "{h} vs {o}");
		// 8-bit PCM: left alone.
		let mut eight = original.clone();
		eight[34] = 8;
		assert_eq!(scale_wav(eight.clone(), 0.5), eight);
		assert_eq!(scale_wav(b"junk".to_vec(), 0.5), b"junk");
	}
}
