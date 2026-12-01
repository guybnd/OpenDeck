//! Turn a raw `UserPromptSubmit` prompt into what a person actually typed.
//!
//! Sessions driven by other tools (Claude projects, background tasks, coordinators) get prompts wrapped
//! in XML-ish envelopes: `<wake>…<message …>text</message>…</wake>`, `<coordinator-relay>…<cited>text</cited>
//! <note>text</note>`, `<task-notification>…`, `<system-reminder>…`. Mission Control and the deck should
//! show the human words, not the envelope; machine-only prompts give `None`.

/// The human text in `raw`, on one line, or `None` if there is none (a pure notification).
pub fn human_text(raw: &str) -> Option<String> {
	let mut text = raw.to_owned();
	for tag in [
		"system-reminder",
		"system-note",
		"untrusted-uploads",
		"remote-control-device-report",
	] {
		text = remove_blocks(&text, tag);
	}
	let trimmed = text.trim_start();
	if trimmed.starts_with("<task-notification")
		|| trimmed.starts_with("[SYSTEM NOTIFICATION")
		|| trimmed.starts_with("<cross-session-message")
		|| trimmed.starts_with("<local-command")
		|| trimmed.starts_with("<command-name>")
	{
		return None;
	}
	let picked = pick_message(&text)
		.or_else(|| first_inner(&text, "cited"))
		.or_else(|| first_inner(&text, "note"))
		.unwrap_or(text);
	let plain = unescape(&strip_tags(&picked));
	let line = plain.split_whitespace().collect::<Vec<_>>().join(" ");
	(!line.is_empty()).then_some(line)
}

/// The triggering `<message>` of a wake (else the last one).
fn pick_message(text: &str) -> Option<String> {
	let mut last = None;
	for (open, inner) in blocks(text, "message") {
		if open.contains("trigger=\"true\"") {
			return Some(inner);
		}
		last = Some(inner);
	}
	last
}

fn first_inner(text: &str, tag: &str) -> Option<String> {
	blocks(text, tag)
		.into_iter()
		.map(|(_, inner)| inner)
		.find(|s| !s.trim().is_empty())
}

/// Every `<tag …>inner</tag>` as (opening tag, inner text). Not nested-aware; fine for these envelopes.
fn blocks(text: &str, tag: &str) -> Vec<(String, String)> {
	let open_pat = format!("<{tag}");
	let close_pat = format!("</{tag}>");
	let mut out = Vec::new();
	let mut rest = text;
	while let Some(start) = rest.find(&open_pat) {
		let after = &rest[start + open_pat.len()..];
		// `<messages>` is not `<message>`.
		if !after.starts_with(['>', ' ', '\n', '\t', '/']) {
			rest = after;
			continue;
		}
		let Some(gt) = after.find('>') else { break };
		let open = &rest[start..start + open_pat.len() + gt + 1];
		let body = &after[gt + 1..];
		let Some(end) = body.find(&close_pat) else {
			break;
		};
		out.push((open.to_owned(), body[..end].to_owned()));
		rest = &body[end + close_pat.len()..];
	}
	out
}

fn remove_blocks(text: &str, tag: &str) -> String {
	let open_pat = format!("<{tag}");
	let close_pat = format!("</{tag}>");
	let mut out = String::with_capacity(text.len());
	let mut rest = text;
	while let Some(start) = rest.find(&open_pat) {
		out.push_str(&rest[..start]);
		match rest[start..].find(&close_pat) {
			Some(end) => rest = &rest[start + end + close_pat.len()..],
			None => {
				rest = "";
				break;
			}
		}
	}
	out.push_str(rest);
	out
}

/// Drop anything that looks like a tag (`<x …>`, `</x>`), keeping the text between.
fn strip_tags(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut rest = text;
	while let Some(lt) = rest.find('<') {
		out.push_str(&rest[..lt]);
		let tail = &rest[lt + 1..];
		let looks_like_tag =
			tail.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
		match (looks_like_tag, tail.find('>')) {
			(true, Some(gt)) => {
				out.push(' ');
				rest = &tail[gt + 1..];
			}
			_ => {
				out.push('<');
				rest = tail;
			}
		}
	}
	out.push_str(rest);
	out
}

fn unescape(text: &str) -> String {
	text.replace("&quot;", "\"")
		.replace("&#34;", "\"")
		.replace("&#39;", "'")
		.replace("&apos;", "'")
		.replace("&lt;", "<")
		.replace("&gt;", ">")
		.replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
	use super::human_text;

	#[test]
	fn plain_prompts_pass_through() {
		assert_eq!(
			human_text("fix   the deck\n now").as_deref(),
			Some("fix the deck now")
		);
		assert_eq!(
			human_text("is 3 < 4 > 2?").as_deref(),
			Some("is 3 < 4 > 2?")
		);
	}

	#[test]
	fn wake_keeps_the_triggering_message() {
		let raw = r#"<wake reason="mention" current-time="2026-12-01T03:04:37Z">
  <project id="chan_x" type="project">
    <thread ts="cmsg_A">
      <message from="human" id="cmsg_B">older</message>
      <message trigger="true" from="human" author="Guy" id="cmsg_C">can you also &#34;add&#34; a test?</message>
    </thread>
  </project>
  <system-note>internal</system-note>
</wake>"#;
		assert_eq!(
			human_text(raw).as_deref(),
			Some("can you also \"add\" a test?")
		);
	}

	#[test]
	fn relay_prefers_the_cited_user_message() {
		let raw = r#"<coordinator-relay><relay from="coordinator" session="s" current-time="t">
  <cited id="c" author="user" name="Guy">this looks kinda trash</cited>
  <note>Compare against the mockup.</note></relay></coordinator-relay>"#;
		assert_eq!(human_text(raw).as_deref(), Some("this looks kinda trash"));
		let note_only = r#"<coordinator-relay><relay from="coordinator"><note>Pick the work back up.</note></relay></coordinator-relay>"#;
		assert_eq!(
			human_text(note_only).as_deref(),
			Some("Pick the work back up.")
		);
	}

	#[test]
	fn notifications_have_no_human_text() {
		assert_eq!(
			human_text(
				"<task-notification> <task-id>by1</task-id> <tool-use-id>t</tool-use-id></task-notification>"
			),
			None
		);
		assert_eq!(human_text("<system-reminder>x</system-reminder>\n  "), None);
		assert_eq!(
			human_text(
				"<system-reminder>x</system-reminder>\n<task-notification>y</task-notification>"
			),
			None
		);
	}
}
