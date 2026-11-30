//! Local speech-to-text with whisper.cpp. The loaded model is cached between presses.

use std::sync::Mutex;

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::model::{self, Model};

static CONTEXT: Mutex<Option<(&'static str, WhisperContext)>> = Mutex::new(None);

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
	if slot.as_ref().is_some_and(|(id, _)| *id == model.id) {
		return Ok(());
	}
	*slot = None;
	let path = model::path(model);
	if !path.exists() {
		anyhow::bail!("model {} not downloaded yet", model.id);
	}
	let ctx = WhisperContext::new_with_params(&path, WhisperContextParameters::default())?;
	*slot = Some((model.id, ctx));
	Ok(())
}

/// Blocking: load the model now so the first transcription is quick.
pub fn preload(model: &'static Model) -> anyhow::Result<()> {
	load(&mut CONTEXT.lock().unwrap(), model)
}

/// Blocking: load the model if needed and transcribe 16 kHz mono audio.
pub fn transcribe(model: &'static Model, samples: &[f32]) -> anyhow::Result<String> {
	if samples.len() < MIN_SAMPLES {
		return Ok(String::new());
	}
	let mut guard = CONTEXT.lock().unwrap();
	load(&mut guard, model)?;
	let (_, ctx) = guard.as_ref().unwrap();
	let mut state = ctx.create_state()?;
	let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
	params.set_language(Some(model.language));
	let threads = std::thread::available_parallelism()
		.map(|n| n.get())
		.unwrap_or(4)
		.min(8);
	params.set_n_threads(threads as i32);
	params.set_no_context(true);
	params.set_suppress_blank(true);
	params.set_print_special(false);
	params.set_print_progress(false);
	params.set_print_realtime(false);
	params.set_print_timestamps(false);
	state.full(params, samples)?;
	let mut text = String::new();
	for segment in state.as_iter() {
		text.push_str(&segment.to_str_lossy()?);
		text.push(' ');
	}
	Ok(clean(&text))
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
		assert_eq!(transcribe(m, &[0.0; 100]).unwrap(), "");
	}
}
