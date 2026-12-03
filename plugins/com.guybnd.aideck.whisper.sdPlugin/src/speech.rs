//! fork: keep Whisper's filler out of the typed text. On noise or near-silence Whisper invents
//! "Thank you.", "Thanks for watching!", "you" and so on. Three checks, cheapest first:
//! an energy gate before transcribing, dropping segments Whisper itself rates as no-speech, and
//! a filler list for transcripts that come from short or quiet audio.

use crate::audio::WHISPER_RATE;

/// 20 ms frames at 16 kHz.
const FRAME: usize = WHISPER_RATE as usize / 50;
/// A frame quieter than -50 dBFS RMS is never speech. Guy's speech frames sit around -40..-25 dBFS
/// (whole-recording RMS -46..-35, peaks -27..-19); NVIDIA Broadcast's denoised room noise is far
/// below -60.
const MIN_SPEECH: f32 = 0.003_16;
/// A frame louder than -35 dBFS RMS is speech whatever the noise floor.
const LOUD: f32 = 0.017_8;
/// Otherwise a speech frame must be 10 dB over the noise floor (20th percentile frame).
const OVER_FLOOR: f32 = 3.16;
/// Less than 200 ms of speech frames in a whole press is a click, a breath or a bump.
const MIN_SPEECH_MS: u32 = 200;
/// Whisper's own no-speech probability above which a segment is dropped.
pub const NO_SPEECH: f32 = 0.7;
/// A filler transcript is only typed with this much speech and a loud frame (a spoken "thank you").
const FILLER_SPEECH_MS: u32 = 300;

/// What the energy gate heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
	/// Total length of speech frames.
	pub speech_ms: u32,
	/// Loudest frame's RMS (0..1).
	pub loudest: f32,
}

impl Heard {
	pub fn has_speech(&self) -> bool {
		self.speech_ms >= MIN_SPEECH_MS
	}

	fn clear(&self) -> bool {
		self.speech_ms >= FILLER_SPEECH_MS && self.loudest >= LOUD
	}
}

/// Nothing worth typing was heard (noise, a bump, or only Whisper's filler).
#[derive(Debug)]
pub struct NoSpeech(pub Heard);

impl std::fmt::Display for NoSpeech {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(
			f,
			"no speech heard ({} ms of speech frames, loudest {:.1} dBFS)",
			self.0.speech_ms,
			20.0 * self.0.loudest.max(1e-9).log10()
		)
	}
}

impl std::error::Error for NoSpeech {}

/// Energy gate over 16 kHz mono audio.
pub fn hear(samples: &[f32]) -> Heard {
	let rms: Vec<f32> = samples
		.chunks(FRAME)
		.filter(|f| f.len() == FRAME)
		.map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt())
		.collect();
	if rms.is_empty() {
		return Heard {
			speech_ms: 0,
			loudest: 0.0,
		};
	}
	let mut sorted = rms.clone();
	sorted.sort_by(f32::total_cmp);
	let floor = sorted[sorted.len() / 5];
	let threshold = (floor * OVER_FLOOR).max(MIN_SPEECH);
	let frames = rms
		.iter()
		.filter(|r| **r >= LOUD || **r >= threshold)
		.count() as u32;
	Heard {
		speech_ms: frames * 20,
		loudest: *sorted.last().unwrap(),
	}
}

/// Lowercase letters and digits only, single-spaced ("Thank you!" → "thank you").
pub fn normalise(text: &str) -> String {
	text.chars()
		.map(|c| {
			if c.is_alphanumeric() {
				c.to_ascii_lowercase()
			} else {
				' '
			}
		})
		.collect::<String>()
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
}

/// Whisper's usual inventions on noise (YouTube-subtitle training leftovers).
const FILLER: &[&str] = &[
	"thank you",
	"thank you very much",
	"thank you so much",
	"thanks",
	"thanks for watching",
	"thank you for watching",
	"thanks for listening",
	"thank you for listening",
	"please subscribe",
	"like and subscribe",
	"you",
	"bye",
	"bye bye",
	"okay",
	"oh",
	"uh",
	"um",
	"hmm",
	"so",
	"the end",
];

pub fn is_filler(text: &str) -> bool {
	let n = normalise(text);
	n.is_empty()
		|| FILLER.contains(&n.as_str())
		|| n.starts_with("subtitles by")
		|| n.starts_with("subtitled by")
		|| n.starts_with("translated by")
		|| n.contains("amara org")
}

/// The text to type, or None when it's Whisper's filler for audio without clear speech.
pub fn keep(text: &str, heard: Heard) -> Option<String> {
	if text.trim().is_empty() || (is_filler(text) && !heard.clear()) {
		None
	} else {
		Some(text.to_owned())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tone(amp: f32, secs: f32) -> Vec<f32> {
		(0..(WHISPER_RATE as f32 * secs) as usize)
			.map(|i| {
				(2.0 * std::f32::consts::PI * 220.0 * i as f32 / WHISPER_RATE as f32).sin() * amp
			})
			.collect()
	}

	fn noise(amp: f32, secs: f32) -> Vec<f32> {
		let mut x: u32 = 12345;
		(0..(WHISPER_RATE as f32 * secs) as usize)
			.map(|_| {
				x ^= x << 13;
				x ^= x >> 17;
				x ^= x << 5;
				(x as f32 / u32::MAX as f32 * 2.0 - 1.0) * amp
			})
			.collect()
	}

	/// dBFS peak to linear.
	fn db(d: f32) -> f32 {
		10f32.powf(d / 20.0)
	}

	#[test]
	fn background_noise_is_not_speech() {
		// Room hiss at -60 dBFS for 3 s: under the absolute floor.
		assert!(!hear(&noise(db(-60.0), 3.0)).has_speech());
		// Steady fan at -40 dBFS: loud enough, but nothing stands out over the floor.
		assert!(!hear(&noise(db(-40.0), 3.0)).has_speech());
		assert!(!hear(&[0.0; 32_000]).has_speech());
		assert!(!hear(&[]).has_speech());
	}

	#[test]
	fn a_short_bump_is_not_speech() {
		let mut x = noise(db(-65.0), 2.0);
		x.extend(tone(0.3, 0.1)); // 100 ms click
		x.extend(noise(db(-65.0), 1.0));
		assert!(!hear(&x).has_speech());
	}

	#[test]
	fn speech_over_noise_is_heard() {
		// Guy's level: peaks around -26 dBFS, half a second of it in a quiet room.
		let mut x = noise(db(-65.0), 1.0);
		x.extend(tone(db(-26.0), 0.5));
		x.extend(noise(db(-65.0), 1.0));
		let heard = hear(&x);
		assert!(heard.has_speech(), "{heard:?}");
		assert!((heard.speech_ms as i32 - 500).abs() <= 40, "{heard:?}");
		// Quieter speech over a fan still clears the floor by 10 dB.
		let mut y = noise(db(-55.0), 1.0);
		y.extend(tone(db(-38.0), 0.6));
		y.extend(noise(db(-55.0), 1.0));
		assert!(hear(&y).has_speech());
	}

	#[test]
	fn filler_is_recognised() {
		for t in [
			"Thank you.",
			" thank you! ",
			"Thanks for watching!",
			"You",
			"Bye.",
			"Subtitles by the Amara.org community",
			"...",
			"",
		] {
			assert!(is_filler(t), "{t:?}");
		}
		for t in [
			"Thank you for the fix, ship it.",
			"run the tests",
			"You did it",
		] {
			assert!(!is_filler(t), "{t:?}");
		}
	}

	#[test]
	fn filler_from_noise_is_dropped_but_a_spoken_thank_you_is_kept() {
		let quiet = Heard {
			speech_ms: 240,
			loudest: db(-45.0),
		};
		let spoken = hear(
			&[
				noise(db(-65.0), 0.5),
				tone(db(-20.0), 0.6),
				noise(db(-65.0), 0.5),
			]
			.concat(),
		);
		assert_eq!(keep("Thank you.", quiet), None);
		assert_eq!(keep("Thank you.", spoken).as_deref(), Some("Thank you."));
		assert_eq!(
			keep("run the tests", quiet).as_deref(),
			Some("run the tests")
		);
		assert_eq!(keep("  ", spoken), None);
	}
}
