//! Local HTTP endpoint for Claude Code `http` hooks and the deck's MCP server (F10).
//! Bound to 127.0.0.1 only, and refuses anything a browser sends (an `Origin` header), so a web
//! page can't drive it.

use std::io::Read as _;
use std::time::Duration;

use crate::sessions::HookEvent;

const MAX_BODY: u64 = 1024 * 1024;

pub enum Reply {
	/// Hook accepted; body is the hook's JSON output (`{}` = no decision, Claude carries on).
	Ok(String),
	/// JSON body (status view, MCP replies).
	Json(String),
	/// MCP notification taken; no body.
	Accepted,
	NotFound,
	BadRequest,
	MethodNotAllowed,
	/// Came from a browser page.
	Forbidden,
}

type McpHandler = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;
type TalkHandler = Box<dyn Fn(&[u8]) -> String + Send + Sync>;
type FeedHandler = Box<dyn Fn(&str) -> String + Send + Sync>;
type ActHandler = Box<dyn Fn(&[u8]) -> Result<String, &'static str> + Send + Sync>;

pub struct Handlers {
	pub on_event: Box<dyn Fn(HookEvent) -> String + Send + Sync>,
	pub status: Box<dyn Fn() -> String + Send + Sync>,
	pub mcp: McpHandler,
	/// Push-to-talk reports (talk.rs); returns the JSON reply.
	pub talk: TalkHandler,
	/// Mission Control feed (feed.rs); gets the full URL for its query.
	pub feed: FeedHandler,
	/// Mission Control actions (feed.rs); Err = refused.
	pub act: ActHandler,
	/// Live usage JSON (`GET /claude/usage`).
	pub usage: Box<dyn Fn() -> String + Send + Sync>,
	/// fork: notification settings JSON (`GET /claude/notify`, notify.rs).
	pub notify: Box<dyn Fn() -> String + Send + Sync>,
	/// Quick wins: the AskUserQuestion hook (questions.rs); returns the hook reply.
	pub ask: Box<dyn Fn(HookEvent) -> String + Send + Sync>,
}

/// Route one request. Split out from the socket loop so it can be tested.
pub fn route(method: &str, url: &str, origin: Option<&str>, body: &[u8], h: &Handlers) -> Reply {
	if origin.is_some() {
		return Reply::Forbidden;
	}
	let path = url.split('?').next().unwrap_or("");
	match (method, path) {
		("POST", crate::hooks::HOOK_PATH) => match serde_json::from_slice::<HookEvent>(body) {
			Ok(event) => Reply::Ok((h.on_event)(event)),
			Err(error) => {
				log::warn!("bad hook payload: {error}");
				Reply::BadRequest
			}
		},
		("POST", crate::questions::PATH) => match serde_json::from_slice::<HookEvent>(body) {
			Ok(event) => Reply::Ok((h.ask)(event)),
			Err(error) => {
				log::warn!("bad ask payload: {error}");
				Reply::BadRequest
			}
		},
		("GET", "/claude/status") => Reply::Json((h.status)()),
		("GET", "/claude/usage") => Reply::Json((h.usage)()),
		("GET", crate::notify::PATH) => Reply::Json((h.notify)()),
		("POST", crate::mcp::PATH) => match std::str::from_utf8(body) {
			Ok(text) => match (h.mcp)(text) {
				Some(reply) => Reply::Json(reply),
				None => Reply::Accepted,
			},
			Err(_) => Reply::BadRequest,
		},
		("POST", crate::talk::PATH) => Reply::Json((h.talk)(body)),
		("GET", crate::feed::FEED_PATH) => Reply::Json((h.feed)(url)),
		("POST", crate::feed::ACT_PATH) => match (h.act)(body) {
			Ok(reply) => Reply::Json(reply),
			Err(_) => Reply::BadRequest,
		},
		// No server-to-client stream or sessions to end.
		(_, crate::mcp::PATH) => Reply::MethodNotAllowed,
		_ => Reply::NotFound,
	}
}

/// Serve forever on a background thread. Retries the bind if the port is busy.
pub fn spawn(handlers: Handlers) {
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
		let handlers = std::sync::Arc::new(handlers);
		for mut request in server.incoming_requests() {
			// One thread per request: a held prompt or question must not block other hooks.
			let handlers = handlers.clone();
			std::thread::spawn(move || {
				let json =
					tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
				let origin = request
					.headers()
					.iter()
					.find(|h| h.field.equiv("Origin"))
					.map(|h| h.value.as_str().to_owned());
				let mut body = Vec::new();
				let _ = request.as_reader().take(MAX_BODY).read_to_end(&mut body);
				let reply = route(
					request.method().as_str(),
					request.url(),
					origin.as_deref(),
					&body,
					&handlers,
				);
				let text = |s: &str, code: u16| {
					tiny_http::Response::from_string(s.to_owned()).with_status_code(code)
				};
				let response = match reply {
					Reply::Ok(s) | Reply::Json(s) => {
						tiny_http::Response::from_string(s).with_header(json)
					}
					Reply::Accepted => text("", 202),
					Reply::NotFound => text("not found", 404),
					Reply::BadRequest => text("bad request", 400),
					Reply::MethodNotAllowed => text("method not allowed", 405),
					Reply::Forbidden => text("forbidden", 403),
				};
				let _ = request.respond(response);
			});
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::{Arc, Mutex};

	#[test]
	fn routes_hooks_status_and_mcp() {
		let got = Arc::new(Mutex::new(Vec::new()));
		let seen = got.clone();
		let h = Handlers {
			on_event: Box::new(move |e: HookEvent| {
				seen.lock().unwrap().push(e.hook_event_name);
				"{}".to_owned()
			}),
			status: Box::new(|| "[]".to_owned()),
			mcp: Box::new(|body: &str| body.contains("\"id\"").then(|| "{}".to_owned())),
			talk: Box::new(|_| r#"{"accepted":false}"#.to_owned()),
			feed: Box::new(|url: &str| format!("{{\"url\":\"{url}\"}}")),
			act: Box::new(|body: &[u8]| {
				if body == b"ok" {
					Ok("{}".to_owned())
				} else {
					Err("bad token")
				}
			}),
			usage: Box::new(|| r#"{"block":null}"#.to_owned()),
			notify: Box::new(|| r#"{"settings":{}}"#.to_owned()),
			ask: Box::new(|e: HookEvent| format!("ask:{}", e.session_id)),
		};
		let body = br#"{"hook_event_name":"Stop","session_id":"s","cwd":"/x"}"#;
		assert!(matches!(
			route("POST", "/claude/hook", None, body, &h),
			Reply::Ok(_)
		));
		assert!(matches!(
			route("POST", "/claude/hook", None, b"nope", &h),
			Reply::BadRequest
		));
		assert!(matches!(
			route("GET", "/claude/hook", None, body, &h),
			Reply::NotFound
		));
		assert!(matches!(
			route("GET", "/claude/status", None, b"", &h),
			Reply::Json(_)
		));
		assert!(matches!(
			route("GET", "/claude/notify", None, b"", &h),
			Reply::Json(_)
		));
		assert!(matches!(
			route("POST", "/mcp", None, br#"{"id":1}"#, &h),
			Reply::Json(_)
		));
		assert!(matches!(
			route("POST", "/mcp", None, br#"{"method":"x"}"#, &h),
			Reply::Accepted
		));
		assert!(matches!(
			route("GET", "/mcp", None, b"", &h),
			Reply::MethodNotAllowed
		));
		assert!(matches!(
			route(
				"POST",
				"/claude/hook",
				Some("https://evil.example"),
				body,
				&h
			),
			Reply::Forbidden
		));
		assert!(matches!(
			route("POST", "/claude/talk", None, b"{}", &h),
			Reply::Json(_)
		));
		assert!(matches!(
			route("POST", "/claude/talk", Some("null"), b"{}", &h),
			Reply::Forbidden
		));
		assert!(matches!(
			route("GET", "/claude/feed?since=1", None, b"", &h),
			Reply::Json(s) if s.contains("since=1")
		));
		assert!(matches!(
			route("GET", "/claude/usage", None, b"", &h),
			Reply::Json(s) if s.contains("block")
		));
		assert!(matches!(
			route(
				"GET",
				"/claude/feed",
				Some("http://localhost:5199"),
				b"",
				&h
			),
			Reply::Forbidden
		));
		assert!(matches!(
			route(
				"GET",
				"/claude/usage",
				Some("http://tauri.localhost"),
				b"",
				&h
			),
			Reply::Forbidden
		));
		assert!(matches!(
			route("POST", "/claude/act", None, b"ok", &h),
			Reply::Json(_)
		));
		assert!(matches!(
			route("POST", "/claude/act", None, b"bad", &h),
			Reply::BadRequest
		));
		assert!(matches!(
			route("POST", "/claude/ask", None, body, &h),
			Reply::Ok(r) if r == "ask:s"
		));
		assert!(matches!(
			route("POST", "/claude/ask", Some("x"), body, &h),
			Reply::Forbidden
		));
		assert_eq!(*got.lock().unwrap(), ["Stop"]);
	}
}
