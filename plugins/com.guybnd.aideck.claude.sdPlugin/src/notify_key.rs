//! The Notifications key: shows the notification mode. Tap = mute / unmute; hold = cycle
//! On -> Needs you -> Muted. Everything else lives in Mission Control's Notifications panel.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use openaction::*;

use crate::notify::{self, Mode};
use crate::render::data_url;
use crate::{NoSettings, SENT, keys_by_device};

pub const NOTIFY_KEY: &str = "com.guybnd.aideck.claude.notifications";

/// A press at least this long cycles the mode instead of toggling mute.
const HOLD: Duration = Duration::from_millis(500);

static DOWN: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);

/// Tap: muted -> on, anything else -> muted. Hold: the next mode.
pub fn after_press(mode: Mode, held: Duration) -> Mode {
	if held >= HOLD {
		mode.next()
	} else if mode == Mode::Muted {
		Mode::On
	} else {
		Mode::Muted
	}
}

pub fn key_image(mode: Mode) -> String {
	let (background, ink) = match mode {
		Mode::On => ("#1e293b", "#e2e8f0"),
		Mode::NeedsYou => ("#78350f", "#fde68a"),
		Mode::Muted => ("#27272a", "#a1a1aa"),
	};
	// A bell; struck through when muted.
	let slash = if mode == Mode::Muted {
		format!(
			r##"<path d="M 40 30 L 104 98" stroke="{ink}" stroke-width="8" stroke-linecap="round"/>"##
		)
	} else {
		String::new()
	};
	let svg = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="18" fill="{background}"/><path d="M 72 26 C 52 26 44 42 44 58 L 44 80 L 34 92 L 110 92 L 100 80 L 100 58 C 100 42 92 26 72 26 Z" fill="none" stroke="{ink}" stroke-width="7" stroke-linejoin="round"/><circle cx="72" cy="100" r="7" fill="{ink}"/>{slash}<text x="72" y="132" font-size="19" font-weight="700" fill="{ink}" text-anchor="middle" font-family="Segoe UI, sans-serif">{}</text></svg>"##,
		mode.label()
	);
	data_url(&svg)
}

pub async fn redraw() {
	let groups = keys_by_device(NOTIFY_KEY).await;
	if groups.is_empty() {
		return;
	}
	let image = key_image(notify::get().mode);
	let mut sent = SENT.lock().await;
	for instance in groups.into_iter().flatten() {
		if sent.get(&instance.instance_id) != Some(&image)
			&& instance.set_image(Some(image.clone()), None).await.is_ok()
		{
			sent.insert(instance.instance_id.clone(), image.clone());
		}
	}
}

pub(crate) struct NotifyKeyAction;
#[async_trait]
impl Action for NotifyKeyAction {
	const UUID: ActionUuid = NOTIFY_KEY;
	type Settings = NoSettings;

	async fn will_appear(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		SENT.lock().await.remove(&instance.instance_id);
		redraw().await;
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		SENT.lock().await.remove(&instance.instance_id);
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		DOWN.lock()
			.unwrap()
			.insert(instance.instance_id.clone(), Instant::now());
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		let held = DOWN
			.lock()
			.unwrap()
			.remove(&instance.instance_id)
			.map(|t| t.elapsed())
			.unwrap_or_default();
		let mode = after_press(notify::get().mode, held);
		log::info!("notifications: {}", mode.label());
		tokio::task::spawn_blocking(move || notify::set_mode(mode))
			.await
			.ok();
		redraw().await;
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tap_mutes_hold_cycles() {
		let tap = Duration::from_millis(100);
		let hold = Duration::from_millis(800);
		assert_eq!(after_press(Mode::On, tap), Mode::Muted);
		assert_eq!(after_press(Mode::NeedsYou, tap), Mode::Muted);
		assert_eq!(after_press(Mode::Muted, tap), Mode::On);
		assert_eq!(after_press(Mode::On, hold), Mode::NeedsYou);
		assert_eq!(after_press(Mode::Muted, hold), Mode::On);
		for m in [Mode::On, Mode::NeedsYou, Mode::Muted] {
			assert!(key_image(m).starts_with("data:image/svg+xml,"));
		}
	}
}
