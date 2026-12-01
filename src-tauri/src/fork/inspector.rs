//! fork: native settings panels (redesign B). The editor draws Svelte panels for AI Dock's own actions
//! instead of the plugins' HTML property inspectors. A panel does what an inspector would over the
//! WebSocket: save settings (plugin gets didReceiveSettings), send `sendToPlugin`, and receive the
//! plugin's `sendToPropertyInspector` replies, which are mirrored to the webview as `fork://pi` events.

use std::str::FromStr;

use crate::events::frontend::Error;
use crate::shared::ActionContext;
use crate::store::profiles::{acquire_locks_mut, get_instance_mut, mark_profile_stale};

use serde::Serialize;
use serde_json::Value;
use tauri::{Emitter, command};

fn parse(context: &str) -> Result<ActionContext, Error> {
	ActionContext::from_str(context).map_err(|_| anyhow::anyhow!("bad context {context}").into())
}

/// Save an instance's settings, like an inspector's `setSettings`.
#[command]
pub async fn fork_set_settings(context: String, settings: Value) -> Result<(), Error> {
	let context = parse(&context)?;
	let mut locks = acquire_locks_mut().await;
	if let Some(instance) = get_instance_mut(&context, &mut locks).await? {
		instance.settings = settings;
		crate::events::outbound::settings::did_receive_settings(instance, false).await?;
		mark_profile_stale(&context.device, &mut locks).await?;
	}
	Ok(())
}

/// Send a message to the instance's plugin, like an inspector's `sendToPlugin`.
#[command]
pub async fn fork_send_to_plugin(context: String, payload: Value) -> Result<(), Error> {
	crate::events::outbound::property_inspector::send_to_plugin(parse(&context)?, payload).await?;
	Ok(())
}

#[derive(Clone, Serialize)]
struct NativeMessage {
	context: String,
	payload: Value,
}

/// Called where upstream forwards `sendToPropertyInspector` to the HTML inspector.
pub fn mirror(context: &ActionContext, payload: &Value) {
	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = app.emit(
			"fork://pi",
			NativeMessage {
				context: context.to_string(),
				payload: payload.clone(),
			},
		);
	}
}
