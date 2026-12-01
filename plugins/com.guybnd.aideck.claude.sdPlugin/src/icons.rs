//! fork: project icons. Every project gets a stable glyph and colour, picked by a hash of its
//! key (the group id, e.g. "local:aideck" / "cloud:ai dock"), so it looks the same every run
//! and on every key: project tiles, the project view's ping key, and a corner mark on sessions.
//!
//! Override per project in the plugin's global settings:
//! `{"projectIcons": {"aideck": {"icon": "bolt", "colour": "teal"}}}`. The key is the project
//! name or its group id (case-insensitive); `icon` is a glyph name from [`GLYPHS`]; `colour` is a
//! name from [`COLOURS`] or a `#rrggbb` value. Either field may be left out.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Glyphs drawn in a 48×48 box (centre 24,24), filled or stroked in the project colour, in
/// the same flat, rounded style as the deck's action icons (PR #46).
pub const GLYPHS: &[(&str, &str)] = &[
	(
		"bolt",
		r#"<path d="M 27 4 L 10 27 L 22 27 L 19 44 L 38 19 L 26 19 Z" fill="C"/>"#,
	),
	(
		"leaf",
		r##"<path d="M 8 40 C 8 18 20 8 42 6 C 42 28 32 40 10 40 Z" fill="C"/><path d="M 10 38 L 30 18" stroke="#0b0d10" stroke-width="3" stroke-linecap="round"/>"##,
	),
	(
		"star",
		r#"<path d="M 24 4 L 29.5 17 L 44 18 L 33 27.5 L 36.5 42 L 24 34 L 11.5 42 L 15 27.5 L 4 18 L 18.5 17 Z" fill="C" stroke-linejoin="round"/>"#,
	),
	(
		"flame",
		r#"<path d="M 24 4 C 30 14 38 20 38 30 C 38 38 32 44 24 44 C 16 44 10 38 10 30 C 10 24 14 20 17 16 C 18 22 21 24 23 24 C 21 16 22 10 24 4 Z" fill="C"/>"#,
	),
	(
		"diamond",
		r#"<path d="M 24 4 L 42 24 L 24 44 L 6 24 Z" fill="C"/>"#,
	),
	(
		"wave",
		r#"<path d="M 4 18 Q 14 8 24 18 T 44 18 M 4 32 Q 14 22 24 32 T 44 32" fill="none" stroke="C" stroke-width="6" stroke-linecap="round"/>"#,
	),
	(
		"moon",
		r#"<path d="M 30 4 A 20 20 0 1 0 44 32 A 16 16 0 1 1 30 4 Z" fill="C"/>"#,
	),
	(
		"heart",
		r#"<path d="M 24 42 C 10 32 4 24 4 16 C 4 9 9 5 15 5 C 19 5 22 7 24 11 C 26 7 29 5 33 5 C 39 5 44 9 44 16 C 44 24 38 32 24 42 Z" fill="C"/>"#,
	),
	(
		"hex",
		r#"<path d="M 24 4 L 41 14 L 41 34 L 24 44 L 7 34 L 7 14 Z" fill="none" stroke="C" stroke-width="6" stroke-linejoin="round"/>"#,
	),
	(
		"drop",
		r#"<path d="M 24 4 C 30 14 38 22 38 30 A 14 14 0 0 1 10 30 C 10 22 18 14 24 4 Z" fill="C"/>"#,
	),
	(
		"ring",
		r#"<circle cx="24" cy="24" r="16" fill="none" stroke="C" stroke-width="7"/><circle cx="24" cy="24" r="5" fill="C"/>"#,
	),
	(
		"spark",
		r#"<path d="M 24 2 L 28 20 L 46 24 L 28 28 L 24 46 L 20 28 L 2 24 L 20 20 Z" fill="C"/>"#,
	),
];

/// Distinct colours, away from the state colours' exact shades.
pub const COLOURS: &[(&str, &str)] = &[
	("pink", "#f472b6"),
	("violet", "#a78bfa"),
	("teal", "#2dd4bf"),
	("lime", "#a3e635"),
	("orange", "#fb923c"),
	("sky", "#38bdf8"),
	("rose", "#fb7185"),
	("yellow", "#facc15"),
	("indigo", "#818cf8"),
	("mint", "#6ee7b7"),
];

/// A project's mark: glyph index and colour value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
	pub glyph: usize,
	pub colour: String,
}

/// FNV-1a: stable across runs and Rust versions (std's hasher isn't promised to be).
fn hash(key: &str) -> u64 {
	key.to_lowercase()
		.bytes()
		.fold(0xcbf2_9ce4_8422_2325, |h, b| {
			(h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
		})
}

/// The auto-assigned icon for a project key.
pub fn auto(key: &str) -> Icon {
	let h = hash(key);
	Icon {
		glyph: (h % GLYPHS.len() as u64) as usize,
		colour: COLOURS[((h / GLYPHS.len() as u64) % COLOURS.len() as u64) as usize]
			.1
			.to_owned(),
	}
}

/// One override from the global settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Override {
	pub icon: Option<usize>,
	pub colour: Option<String>,
}

fn colour_value(v: &str) -> Option<String> {
	let v = v.trim();
	if let Some((_, hex)) = COLOURS.iter().find(|(n, _)| n.eq_ignore_ascii_case(v)) {
		return Some((*hex).to_owned());
	}
	let ok = v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit());
	ok.then(|| v.to_owned())
}

/// Read `projectIcons` from the plugin's global settings. Bad entries are skipped.
pub fn parse_overrides(settings: &serde_json::Value) -> HashMap<String, Override> {
	let mut out = HashMap::new();
	let Some(map) = settings.get("projectIcons").and_then(|m| m.as_object()) else {
		return out;
	};
	for (key, v) in map {
		let icon = v.get("icon").and_then(|i| i.as_str()).and_then(|n| {
			GLYPHS
				.iter()
				.position(|(g, _)| g.eq_ignore_ascii_case(n.trim()))
		});
		let colour = v
			.get("colour")
			.or_else(|| v.get("color"))
			.and_then(|c| c.as_str())
			.and_then(colour_value);
		if icon.is_some() || colour.is_some() {
			out.insert(key.to_lowercase(), Override { icon, colour });
		}
	}
	out
}

static OVERRIDES: LazyLock<Mutex<HashMap<String, Override>>> = LazyLock::new(Default::default);

pub fn set_overrides(settings: &serde_json::Value) {
	*OVERRIDES.lock().unwrap() = parse_overrides(settings);
}

/// The icon for a project: its override (by id or name), else the auto-assigned one.
pub fn resolve(id: &str, name: &str, overrides: &HashMap<String, Override>) -> Icon {
	let mut icon = auto(id);
	if let Some(o) = overrides
		.get(&id.to_lowercase())
		.or_else(|| overrides.get(&name.to_lowercase()))
	{
		if let Some(g) = o.icon {
			icon.glyph = g;
		}
		if let Some(c) = &o.colour {
			icon.colour.clone_from(c);
		}
	}
	icon
}

/// The icon for a project, with the live overrides.
pub fn for_project(id: &str, name: &str) -> Icon {
	resolve(id, name, &OVERRIDES.lock().unwrap())
}

/// The icon as SVG, centred on (cx, cy), `size` px wide.
pub fn svg(icon: &Icon, cx: f32, cy: f32, size: f32) -> String {
	let glyph = GLYPHS[icon.glyph % GLYPHS.len()]
		.1
		.replace("\"C\"", &format!("\"{}\"", icon.colour));
	let scale = size / 48.0;
	format!(
		r#"<g transform="translate({} {}) scale({scale})">{glyph}</g>"#,
		cx - size / 2.0,
		cy - size / 2.0
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn icons_are_stable() {
		// Fixed values: a change here re-skins every project, so it must be on purpose.
		assert_eq!(hash("local:aideck"), hash("LOCAL:AIDECK"));
		assert_eq!(auto("local:aideck"), auto("local:aideck"));
		let a = auto("local:aideck");
		let pinned = (hash("local:aideck") % GLYPHS.len() as u64) as usize;
		assert_eq!(a.glyph, pinned);
		assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
		assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
		// Different projects mostly differ.
		let keys = [
			"local:aideck",
			"local:woke",
			"cloud:ai dock",
			"local:nozoma",
			"local:homeup",
		];
		let distinct: std::collections::HashSet<_> = keys
			.iter()
			.map(|k| (auto(k).glyph, auto(k).colour))
			.collect();
		assert!(distinct.len() >= 4);
	}

	#[test]
	fn overrides_by_id_or_name() {
		let o = parse_overrides(&json!({"projectIcons": {
			"AIDeck": {"icon": "bolt", "colour": "teal"},
			"cloud:ai dock": {"color": "#123abc"},
			"bad": {"icon": "nope", "colour": "red-ish"},
		}}));
		assert_eq!(o.len(), 2, "bad entry skipped");
		let i = resolve("local:aideck", "aideck", &o);
		assert_eq!(i.glyph, 0);
		assert_eq!(i.colour, "#2dd4bf");
		let c = resolve("cloud:ai dock", "AI Dock", &o);
		assert_eq!(c.colour, "#123abc");
		assert_eq!(c.glyph, auto("cloud:ai dock").glyph, "glyph left auto");
		assert!(parse_overrides(&json!({})).is_empty());
	}

	#[test]
	fn svg_paints_the_colour() {
		let s = svg(
			&Icon {
				glyph: 0,
				colour: "#ff0000".into(),
			},
			24.0,
			24.0,
			48.0,
		);
		assert!(s.contains("#ff0000") && !s.contains("\"C\""));
	}
}
