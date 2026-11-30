//! Local HTTP endpoint for Claude Code `http` hooks. Bound to 127.0.0.1 only.

use std::io::Read as _;
use std::time::Duration;

use crate::sessions::HookEvent;

const MAX_BODY: u64 = 1024 * 1024;

pub enum Reply {
	/// Hook accepted; body is the hook's JSON output (`{}` = no decision, Claude carries on).
	Ok(String),
	/// Debug view: JSON body.
	Json(String),
	NotFound,
	BadRequest,
}

/// Route one request. Split out from the socket loop so it can be tested.
pub fn route(
	method: &str,
	url: &str,
	body: &[u8],
	on_event: &dyn Fn(HookEvent) -> String,
	status: &dyn Fn() -> String,
) -> Reply {
	let path = url.split('?').next().unwrap_or("");
	match (method, path) {
		("POST", crate::hooks::HOOK_PATH) => match serde_json::from_slice::<HookEvent>(body) {
			Ok(event) => Reply::Ok(on_event(event)),
			Err(error) => {
				log::warn!("bad hook payload: {error}");
				Reply::BadRequest
			}
		},
		("GET", "/claude/status") => Reply::Json(status()),
		_ => Reply::NotFound,
	}
}

/// Serve forever on a background thread. Retries the bind if the port is busy.
pub fn spawn(
	on_event: impl Fn(HookEvent) -> String + Send + Sync + 'static,
	status: impl Fn() -> String + Send + Sync + 'static,
) {
	std::thread::spawn(move || {
		let addr = format!("127.0.0.1:{}", crate::hooks::PORT);
		let server = loop {
			match tiny_http::Server::http(&addr) {
				Ok(s) => break s,
				Err(error) => {
					log::error!("can't listen on {addr}: {error}; retrying in 10s");
					std::thread::sleep(Duration::from_secs(10));
				}
			}
		};
		log::info!("listening for Claude Code hooks on {addr}");
		let handlers = std::sync::Arc::new((on_event, status));
		for mut request in server.incoming_requests() {
			// One thread per request: a held PermissionRequest must not block other hooks.
			let handlers = handlers.clone();
			std::thread::spawn(move || {
				let json =
					tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
				let mut body = Vec::new();
				let _ = request.as_reader().take(MAX_BODY).read_to_end(&mut body);
				let reply = route(
					request.method().as_str(),
					request.url(),
					&body,
					&handlers.0,
					&handlers.1,
				);
				let response = match reply {
					Reply::Ok(s) | Reply::Json(s) => {
						tiny_http::Response::from_string(s).with_header(json)
					}
					Reply::NotFound => {
						tiny_http::Response::from_string("not found").with_status_code(404)
					}
					Reply::BadRequest => {
						tiny_http::Response::from_string("bad request").with_status_code(400)
					}
				};
				let _ = request.respond(response);
			});
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::cell::RefCell;

	#[test]
	fn routes_hook_posts() {
		let got = RefCell::new(Vec::new());
		let on = |e: HookEvent| {
			got.borrow_mut().push(e.hook_event_name);
			"{}".to_owned()
		};
		let st = || "[]".to_owned();
		let body = br#"{"hook_event_name":"Stop","session_id":"s","cwd":"/x"}"#;
		assert!(matches!(
			route("POST", "/claude/hook", body, &on, &st),
			Reply::Ok(_)
		));
		assert!(matches!(
			route("POST", "/claude/hook", b"nope", &on, &st),
			Reply::BadRequest
		));
		assert!(matches!(
			route("GET", "/claude/hook", body, &on, &st),
			Reply::NotFound
		));
		assert!(matches!(
			route("GET", "/claude/status", b"", &on, &st),
			Reply::Json(_)
		));
		assert_eq!(*got.borrow(), ["Stop"]);
	}
}
