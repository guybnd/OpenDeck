//! Local speech-to-text with whisper.cpp. The loaded model is cached between presses.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::model::{self, Model};

static CONTEXT: Mutex<Option<(&'static str, WhisperContext)>> = Mutex::new(None);
/// Last time the model was loaded, used or a recording started (for the idle unload).
static LAST_USE: Mutex<Option<Instant>> = Mutex::new(None);

/// Default for "Free GPU memory after idle", in minutes.
pub const DEFAULT_IDLE_MINUTES: u32 = 10;

/// Mark the model as in use now (a press, a load, a transcription; any future external
/// transcribe request should call this too).
pub fn touch() {
	*LAST_USE.lock().unwrap() = Some(Instant::now());
}

/// Idle timeout from the setting: 0 minutes = never unload.
pub fn idle_timeout(minutes: u32) -> Option<Duration> {
	(minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

/// Pure idle decision: unload once `timeout` has passed since `last_use`, never while `busy`
/// (recording, loading or transcribing) and never when the timeout is off.
pub fn should_unload(
	last_use: Option<Instant>,
	now: Instant,
	timeout: Option<Duration>,
	busy: bool,
) -> bool {
	match (last_use, timeout) {
		(Some(last), Some(timeout)) if !busy => now.saturating_duration_since(last) >= timeout,
		_ => false,
	}
}

/// Drop the loaded model (frees its ~2 GB of VRAM) if it has been idle past `timeout`.
/// `recording`: a press is in progress, so the model is about to be needed. A model that is
/// loading or transcribing holds CONTEXT, so `try_lock` failing also means busy.
/// Returns the unloaded model and how long it was idle.
pub fn unload_if_idle(
	timeout: Option<Duration>,
	recording: bool,
) -> Option<(&'static str, Duration)> {
	let mut slot = CONTEXT.try_lock().ok()?;
	let id = slot.as_ref()?.0;
	let last = *LAST_USE.lock().unwrap();
	let now = Instant::now();
	if !should_unload(last, now, timeout, recording) {
		return None;
	}
	*slot = None;
	Some((
		id,
		last.map_or(Duration::ZERO, |l| now.saturating_duration_since(l)),
	))
}

/// Less than this much audio is a mis-press, not speech.
pub const MIN_SAMPLES: usize = crate::audio::WHISPER_RATE as usize * 3 / 10;

/// Whisper's non-speech markers ("[BLANK_AUDIO]", "(music)") and stray whitespace.
pub fn clean(raw: &str) -> String {
	let mut out = String::new();
	let mut skip_until: Option<char> = None;
	for c in raw.chars() {
		match (skip_until, c) {
			(Some(close), _) if c == close => skip_until = None,
			(Some(_), _) => {}
			(None, '[') => skip_until = Some(']'),
			(None, '(') => skip_until = Some(')'),
			(None, '*') => skip_until = Some('*'),
			(None, _) => out.push(c),
		}
	}
	out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_loaded(model: &Model) -> bool {
	CONTEXT
		.lock()
		.unwrap()
		.as_ref()
		.is_some_and(|(id, _)| *id == model.id)
}

fn load(
	slot: &mut Option<(&'static str, WhisperContext)>,
	model: &'static Model,
) -> anyhow::Result<()> {
	touch();
	if slot.as_ref().is_some_and(|(id, _)| *id == model.id) {
		return Ok(());
	}
	*slot = None;
	let path = model::path(model);
	if !path.exists() {
		anyhow::bail!("model {} not downloaded yet", model.id);
	}
	let mut params = WhisperContextParameters::default();
	// use_gpu already follows the cuda feature; flash attention speeds up the GPU path.
	params.flash_attn(model::GPU);
	let started = std::time::Instant::now();
	let ctx = WhisperContext::new_with_params(&path, params)?;
	log::info!(
		"push-to-talk: loaded {} on {} in {:.1}s",
		model.id,
		if model::GPU { "GPU" } else { "CPU" },
		started.elapsed().as_secs_f32()
	);
	*slot = Some((model.id, ctx));
	touch();
	Ok(())
}

/// Blocking: load the model now so the first transcription is quick.
pub fn preload(model: &'static Model) -> anyhow::Result<()> {
	load(&mut CONTEXT.lock().unwrap(), model)
}

/// Coding words for `--vocab` comparisons only. As a default prompt it made Whisper invent them
/// on unclear audio ("testing my input…" came out as "…which I call the OpenDeck").
pub const VOCAB: &str = "Claude, Claude Code, OpenDeck, AI Dock, GitHub, PR, pull request, commit, merge, branch, \
	Rust, cargo, clippy, TypeScript, Svelte, Tauri, Deno, npm, JSON, API, async, refactor, \
	README, CLI, MCP, hooks, repo, worktree, PowerShell, Windows.";

/// How to run Whisper. `default()` is the tuned setup; `legacy()` is the original one, kept for
/// before/after comparisons from the CLI.
#[derive(Clone, Debug)]
pub struct Tuning {
	/// Beam search (5) instead of greedy. Off by default: on Guy's PC it doubled small.en's
	/// time (7.8 s vs 4.4 s for 6.7 s of speech) for the same words.
	pub beam: bool,
	/// Clean up the audio first (audio::prepare).
	pub prepare: bool,
	/// Initial prompt: the user's own words only. None = no prompt (like Field notes).
	pub prompt: Option<String>,
}

impl Tuning {
	pub fn with_words(words: &str) -> Self {
		Self {
			beam: false,
			prepare: true,
			prompt: initial_prompt(words),
		}
	}

	pub fn legacy() -> Self {
		Self {
			beam: false,
			prepare: false,
			prompt: None,
		}
	}
}

/// The user's comma/line separated words as a prompt, or None.
pub fn initial_prompt(words: &str) -> Option<String> {
	let words = words.replace('\0', "");
	let extra: Vec<&str> = words
		.split([',', '\n', ';'])
		.map(str::trim)
		.filter(|w| !w.is_empty())
		.collect();
	(!extra.is_empty()).then(|| format!("{}.", extra.join(", ")))
}

/// Blocking: load the model if needed and transcribe 16 kHz mono audio.
pub fn transcribe(
	model: &'static Model,
	samples: &[f32],
	tuning: &Tuning,
) -> anyhow::Result<String> {
	if samples.len() < MIN_SAMPLES {
		return Ok(String::new());
	}
	// fork: Whisper turns pure silence into "Thank you." and similar, which then got typed.
	if crate::audio::is_silent(samples) {
		anyhow::bail!("no sound from the microphone (muted, or the device changed)");
	}
	// fork: and noise too. No speech frames → don't ask Whisper at all.
	let heard = crate::speech::hear(samples);
	log::info!("push-to-talk: heard {heard:?}");
	if !heard.has_speech() {
		return Err(crate::speech::NoSpeech(heard).into());
	}
	let prepared;
	let samples = if tuning.prepare {
		prepared = crate::audio::prepare(samples);
		&prepared[..]
	} else {
		samples
	};
	if samples.len() < MIN_SAMPLES {
		return Ok(String::new());
	}
	let mut guard = CONTEXT.lock().unwrap();
	load(&mut guard, model)?;
	let (_, ctx) = guard.as_ref().unwrap();
	let mut state = ctx.create_state()?;
	let mut params = FullParams::new(if tuning.beam {
		SamplingStrategy::BeamSearch {
			beam_size: 5,
			patience: -1.0,
		}
	} else {
		SamplingStrategy::Greedy { best_of: 1 }
	});
	if let Some(prompt) = &tuning.prompt {
		params.set_initial_prompt(prompt);
	}
	params.set_language(Some(model.language));
	let threads = std::thread::available_parallelism()
		.map(|n| n.get())
		.unwrap_or(4)
		.min(8);
	params.set_n_threads(threads as i32);
	params.set_no_context(true);
	params.set_suppress_blank(true);
	// fork: no temperature fallback. Retrying hot on unclear audio is where the inventions come from.
	params.set_temperature_inc(0.0);
	params.set_print_special(false);
	params.set_print_progress(false);
	params.set_print_realtime(false);
	params.set_print_timestamps(false);
	let ran = state.full(params, samples);
	touch();
	ran?;
	let mut text = String::new();
	for segment in state.as_iter() {
		// fork: Whisper's own "this was no speech" vote.
		let no_speech = segment.no_speech_probability();
		if no_speech > crate::speech::NO_SPEECH {
			log::info!(
				"push-to-talk: dropped a no-speech segment ({no_speech:.2}): {:?}",
				segment.to_str_lossy()?
			);
			continue;
		}
		text.push_str(&segment.to_str_lossy()?);
		text.push(' ');
	}
	let text = clean(&text);
	crate::speech::keep(&text, heard).ok_or_else(|| {
		if !text.is_empty() {
			log::info!("push-to-talk: dropped filler {text:?} ({heard:?})");
		}
		crate::speech::NoSpeech(heard).into()
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cleans_markers_and_spaces() {
		assert_eq!(clean(" Hello  world. "), "Hello world.");
		assert_eq!(clean("[BLANK_AUDIO]"), "");
		assert_eq!(
			clean(" (music) Fix the bug [inaudible] please"),
			"Fix the bug please"
		);
		assert_eq!(clean("*coughs* ok"), "ok");
	}

	#[test]
	fn short_audio_is_ignored_without_a_model() {
		let m = crate::model::find("base.en");
		assert_eq!(transcribe(m, &[0.0; 100], &Tuning::legacy()).unwrap(), "");
		assert_eq!(
			transcribe(m, &[0.0; 100], &Tuning::with_words("")).unwrap(),
			""
		);
	}

	#[test]
	fn noise_only_never_reaches_whisper() {
		// No model loaded or downloaded: the gate must answer before Whisper would run.
		let m = crate::model::find("base.en");
		let hiss: Vec<f32> = (0..MIN_SAMPLES * 10)
			.map(|i| if i % 2 == 0 { 0.001 } else { -0.001 })
			.collect();
		let error = transcribe(m, &hiss, &Tuning::with_words("")).unwrap_err();
		assert!(
			error.downcast_ref::<crate::speech::NoSpeech>().is_some(),
			"{error:#}"
		);
	}

	#[test]
	fn silence_is_an_error_not_text() {
		let m = crate::model::find("base.en");
		let silence = vec![0.0; MIN_SAMPLES * 10];
		assert!(transcribe(m, &silence, &Tuning::with_words("")).is_err());
		assert!(transcribe(m, &silence, &Tuning::legacy()).is_err());
	}

	#[test]
	fn idle_unload_decision() {
		let t0 = Instant::now();
		let ten = idle_timeout(10);
		assert_eq!(ten, Some(Duration::from_secs(600)));
		let at = |secs| t0 + Duration::from_secs(secs);
		assert!(
			!should_unload(Some(t0), at(599), ten, false),
			"not idle long enough"
		);
		assert!(should_unload(Some(t0), at(600), ten, false));
		assert!(should_unload(Some(t0), at(7200), ten, false));
		assert!(
			!should_unload(Some(t0), at(7200), ten, true),
			"recording or transcribing"
		);
		assert!(
			!should_unload(Some(t0), at(7200), idle_timeout(0), false),
			"Never"
		);
		assert!(!should_unload(None, at(7200), ten, false), "never used");
		// A clock that went backwards (last use after now) is not idle.
		assert!(!should_unload(Some(at(10)), t0, ten, false));
	}

	#[test]
	fn nothing_to_unload_without_a_model() {
		assert_eq!(unload_if_idle(Some(Duration::ZERO), false), None);
	}

	#[test]
	fn prompt_adds_user_words() {
		assert_eq!(initial_prompt(" \n,"), None);
		assert_eq!(
			initial_prompt("Guy, Event Horizon\nFHOOU;  ").as_deref(),
			Some("Guy, Event Horizon, FHOOU.")
		);
	}
}
