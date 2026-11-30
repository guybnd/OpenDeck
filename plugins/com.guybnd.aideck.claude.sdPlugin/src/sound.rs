//! "Needs you" chime: two short rising notes, made here as a WAV so nothing ships as a file.

const RATE: u32 = 22_050;

/// (frequency Hz, length ms) of each note.
const NOTES: [(f32, u32); 2] = [(659.25, 110), (987.77, 190)];

/// 16-bit mono PCM WAV of the chime.
pub fn chime_wav() -> Vec<u8> {
	let mut samples: Vec<i16> = Vec::new();
	for (freq, ms) in NOTES {
		let n = RATE * ms / 1000;
		for i in 0..n {
			let t = i as f32 / RATE as f32;
			// Soft attack, exponential decay: a bell, not a beep.
			let attack = (i as f32 / (RATE as f32 * 0.008)).min(1.0);
			let decay = (-t * 9.0).exp();
			let tone = (t * freq * std::f32::consts::TAU).sin()
				+ 0.25 * (t * freq * 2.0 * std::f32::consts::TAU).sin();
			samples.push((tone * attack * decay * 0.32 * i16::MAX as f32) as i16);
		}
	}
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

#[cfg(test)]
mod tests {
	use super::*;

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
		assert!(
			wav[44..]
				.chunks(2)
				.any(|c| i16::from_le_bytes([c[0], c[1]]).abs() > 3000)
		);
	}
}
