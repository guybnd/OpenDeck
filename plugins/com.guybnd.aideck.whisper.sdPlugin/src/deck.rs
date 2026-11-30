//! Talk to the selected Claude session (deck UX v2): tell the AI Dock Claude plugin what we're
//! doing, so its home page can show it and send the text to the session you picked. If the
//! plugin isn't running, isn't on its home page, or says no, we type into the focused window.
//!
//! Plain HTTP over a local socket with short timeouts (no proxy, no extra crates). The request
//! carries the token the Claude plugin writes at start-up.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const ADDR: &str = "127.0.0.1:47392";
const PATH: &str = "/claude/talk";
const TIMEOUT: Duration = Duration::from_millis(800);

fn token() -> Option<String> {
	let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
	let path = std::path::PathBuf::from(base)
		.join("aideck")
		.join("talk-token");
	std::fs::read_to_string(path)
		.ok()
		.map(|t| t.trim().to_owned())
}

pub fn request(body: &str) -> String {
	format!(
		"POST {PATH} HTTP/1.1\r\nHost: {ADDR}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
		body.len()
	)
}

/// True if the reply is a 200 whose JSON says `"accepted":true`.
pub fn accepted(response: &str) -> bool {
	let ok = response.starts_with("HTTP/1.1 200") || response.starts_with("HTTP/1.0 200");
	let body = response.split("\r\n\r\n").nth(1).unwrap_or("");
	ok && serde_json::from_str::<serde_json::Value>(body)
		.ok()
		.and_then(|v| v.get("accepted").and_then(|a| a.as_bool()))
		.unwrap_or(false)
}

/// Report `state` ("listening", "transcribing", "text", "cancel"). Returns true if the Claude
/// plugin took it (for "text": it will deliver the words, so don't type them).
pub fn report(state: &str, text: &str) -> bool {
	post(state, text, false)
}

/// Same states for talk we type ourselves (Send to: focused window): the deck only shows it.
pub fn show(state: &str, text: &str) {
	post(state, text, true);
}

/// The mic level (0..1 as text) for the strip's meter while recording.
pub fn level(level: &str, here: bool) {
	post("level", level, here);
}

fn post(state: &str, text: &str, here: bool) -> bool {
	let Some(token) = token() else {
		return false;
	};
	let body = serde_json::json!({ "token": token, "state": state, "text": text, "here": here })
		.to_string();
	let send = || -> std::io::Result<String> {
		let addr: SocketAddr = ADDR.parse().expect("valid address");
		let mut stream = TcpStream::connect_timeout(&addr, TIMEOUT)?;
		stream.set_read_timeout(Some(TIMEOUT))?;
		stream.set_write_timeout(Some(TIMEOUT))?;
		stream.write_all(request(&body).as_bytes())?;
		let mut response = String::new();
		stream.take(64 * 1024).read_to_string(&mut response)?;
		Ok(response)
	};
	match send() {
		Ok(response) => accepted(&response),
		Err(error) => {
			log::info!("push-to-talk: Claude plugin not reachable ({error}); typing here");
			false
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn builds_request() {
		let r = request(r#"{"a":1}"#);
		assert!(r.starts_with("POST /claude/talk HTTP/1.1\r\n"));
		assert!(r.contains("Content-Length: 7\r\n"));
		assert!(r.ends_with("\r\n\r\n{\"a\":1}"));
		assert!(!r.contains("Origin"), "the plugin refuses browser requests");
	}

	#[test]
	fn reads_reply() {
		assert!(accepted(
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"accepted\":true}"
		));
		assert!(!accepted("HTTP/1.1 200 OK\r\n\r\n{\"accepted\":false}"));
		assert!(!accepted(
			"HTTP/1.1 404 Not Found\r\n\r\n{\"accepted\":true}"
		));
		assert!(!accepted("HTTP/1.1 200 OK\r\n\r\nnot json"));
		assert!(!accepted(""));
	}
}
