//! F10: a minimal MCP server (Streamable HTTP, JSON responses only) so Claude can put a
//! message or a question on the deck. Pure JSON-RPC handling; the deck side is passed in.

use serde_json::{Value, json};

pub const PATH: &str = "/mcp";
pub const URL: &str = "http://127.0.0.1:47392/mcp";
const PROTOCOL: &str = "2025-06-18";

/// A tool call Claude made.
#[derive(Debug, PartialEq, Eq)]
pub enum Call {
	Notify {
		message: String,
	},
	Ask {
		question: String,
		options: Vec<String>,
	},
}

fn tools() -> Value {
	json!([
		{
			"name": "deck_notify",
			"description": "Show a short message on the user's hardware deck (AI Dock). Use it to get their attention without stopping, e.g. when a long task finishes. Keep it under about 40 characters.",
			"inputSchema": {
				"type": "object",
				"properties": { "message": { "type": "string", "description": "Short text for the deck keys." } },
				"required": ["message"]
			}
		},
		{
			"name": "deck_ask",
			"description": "Ask the user a short question on their hardware deck (AI Dock) and wait up to 5 minutes for them to press an answer key. Returns the option they picked, or says nobody answered. Use 1 to 3 very short options (one or two words each).",
			"inputSchema": {
				"type": "object",
				"properties": {
					"question": { "type": "string", "description": "Short question, under about 40 characters." },
					"options": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 3 }
				},
				"required": ["question", "options"]
			}
		}
	])
}

fn parse_call(params: &Value) -> Result<Call, String> {
	let name = params.get("name").and_then(Value::as_str).unwrap_or("");
	let args = params.get("arguments").cloned().unwrap_or(json!({}));
	let text = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
	match name {
		"deck_notify" => Ok(Call::Notify {
			message: text("message").ok_or("message is required")?,
		}),
		"deck_ask" => Ok(Call::Ask {
			question: text("question").ok_or("question is required")?,
			options: args
				.get("options")
				.and_then(Value::as_array)
				.ok_or("options is required")?
				.iter()
				.filter_map(Value::as_str)
				.map(str::to_owned)
				.collect(),
		}),
		other => Err(format!("unknown tool {other}")),
	}
}

fn error(id: &Value, code: i64, message: &str) -> Value {
	json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Handle one JSON-RPC message. None = it was a notification (reply 202, no body).
pub fn handle(body: &str, run: &dyn Fn(Call) -> Result<String, String>) -> Option<String> {
	let Ok(request) = serde_json::from_str::<Value>(body) else {
		return Some(error(&Value::Null, -32700, "parse error").to_string());
	};
	let id = request.get("id")?.clone();
	let method = request.get("method").and_then(Value::as_str).unwrap_or("");
	let params = request.get("params").cloned().unwrap_or(json!({}));
	let result = match method {
		"initialize" => json!({
			"protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
			"capabilities": { "tools": {} },
			"serverInfo": { "name": "aideck", "version": env!("CARGO_PKG_VERSION") },
			"instructions": "AI Dock: the user's hardware deck. deck_notify shows a short message; deck_ask asks a short question they answer with a key press."
		}),
		"ping" => json!({}),
		"tools/list" => json!({ "tools": tools() }),
		"tools/call" => {
			let (text, is_error) = match parse_call(&params).and_then(run) {
				Ok(text) => (text, false),
				Err(text) => (text, true),
			};
			json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
		}
		_ => return Some(error(&id, -32601, "method not found").to_string()),
	};
	Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn run(call: Call) -> Result<String, String> {
		match call {
			Call::Notify { message } => Ok(format!("shown: {message}")),
			Call::Ask { options, .. } => options.first().cloned().ok_or("no options".into()),
		}
	}

	fn reply(body: &str) -> Value {
		serde_json::from_str(&handle(body, &run).unwrap()).unwrap()
	}

	#[test]
	fn speaks_enough_mcp() {
		let init = reply(
			r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
		);
		assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
		assert!(init["result"]["capabilities"]["tools"].is_object());
		assert_eq!(
			handle(
				r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
				&run
			),
			None
		);
		let list = reply(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
		assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 2);
		assert_eq!(
			reply(r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#)["error"]["code"],
			-32601
		);
		assert_eq!(reply("not json")["error"]["code"], -32700);
	}

	#[test]
	fn calls_tools() {
		let r = reply(
			r#"{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"deck_notify","arguments":{"message":"Tests pass"}}}"#,
		);
		assert_eq!(r["id"], "a");
		assert_eq!(r["result"]["content"][0]["text"], "shown: Tests pass");
		assert_eq!(r["result"]["isError"], false);
		let r = reply(
			r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"deck_ask","arguments":{"question":"Merge?","options":["Yes","No"]}}}"#,
		);
		assert_eq!(r["result"]["content"][0]["text"], "Yes");
		let r = reply(
			r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"deck_ask","arguments":{"question":"Merge?"}}}"#,
		);
		assert_eq!(r["result"]["isError"], true);
		assert_eq!(
			parse_call(&json!({"name":"x"})),
			Err("unknown tool x".to_owned())
		);
	}
}
