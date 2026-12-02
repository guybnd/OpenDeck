//! fork: key images for the deck pages. Same language as the AI Dock keys: black key, coloured
//! glyph or ring, white bold value, dim second line, coloured outline for alerts. Drawn on the
//! 144 canvas; the N3 shows keys at ~64 px, so values are 52-64 px and labels 24-26 px here.

use std::time::{Duration, Instant};

use super::Page;
use super::media::{self, Output, Track};
use super::stats::{self, Level};
use super::winlist;
use crate::render::{data_url, escape};
use crate::render_home::{DONE, ERR, IDLE, WAIT, WORK, fit};

const BG: &str = "#0b0d10";
const FG: &str = "#eef0f4";
const MUTED: &str = "#9aa3b3";
const VIOLET: &str = "#a78bfa";
const FONT: &str = "Segoe UI, sans-serif";

fn svg(body: &str) -> String {
	data_url(&format!(
		r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><defs><clipPath id="k"><rect width="144" height="144" rx="18"/></clipPath></defs><g clip-path="url(#k)"><rect width="144" height="144" fill="{BG}"/>{body}</g></svg>"#
	))
}

fn text(x: i32, y: i32, size: i32, weight: i32, fill: &str, anchor: &str, s: &str) -> String {
	format!(
		r#"<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{fill}" text-anchor="{anchor}" font-family="{FONT}">{}</text>"#,
		escape(s)
	)
}

/// Alert outline (like the session keys' state outline).
fn outline(colour: &str) -> String {
	format!(
		r#"<rect x="4" y="4" width="136" height="136" rx="14" fill="none" stroke="{colour}" stroke-width="8"/>"#
	)
}

/// White selection frame.
fn frame() -> &'static str {
	r##"<rect x="3" y="3" width="138" height="138" rx="16" fill="none" stroke="#ffffff" stroke-width="6"/>"##
}

/// A ring from 12 o'clock, `fraction` filled.
fn ring(cx: i32, cy: i32, r: i32, width: i32, fraction: f32, colour: &str) -> String {
	let c = 2.0 * std::f32::consts::PI * r as f32;
	let on = c * fraction.clamp(0.0, 1.0);
	format!(
		r#"<circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{IDLE}" stroke-width="{width}" opacity="0.45"/><circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{colour}" stroke-width="{width}" stroke-linecap="round" stroke-dasharray="{on:.1} {c:.1}" transform="rotate(-90 {cx} {cy})"/>"#
	)
}

pub fn blank() -> String {
	svg("")
}

fn level_colour(level: Level) -> &'static str {
	match level {
		Level::Ok => DONE,
		Level::Warm => WAIT,
		Level::Hot => ERR,
	}
}

/// Label top-left, optional dim tag top-right.
fn header(label: &str, tag: &str) -> String {
	let mut s = text(14, 34, 24, 700, MUTED, "start", label);
	if !tag.is_empty() {
		s.push_str(&text(130, 34, 24, 700, MUTED, "end", tag));
	}
	s
}

/// Sparkline along the bottom (y 100..134) from bucketed history.
fn sparkline(points: &[Option<f32>], colour: &str) -> String {
	let n = points.len().max(2);
	let x = |i: usize| 8.0 + i as f32 * 128.0 / (n - 1) as f32;
	let y = |v: f32| 134.0 - v.clamp(0.0, 100.0) / 100.0 * 34.0;
	let mut out =
		format!(r#"<rect x="8" y="133" width="128" height="2" fill="{IDLE}" opacity="0.6"/>"#);
	// One polyline per run without gaps.
	let mut run: Vec<(f32, f32)> = Vec::new();
	let mut flush = |run: &mut Vec<(f32, f32)>| {
		if run.len() == 1 {
			let (px, py) = run[0];
			out.push_str(&format!(
				r#"<circle cx="{px:.1}" cy="{py:.1}" r="3" fill="{colour}"/>"#
			));
		} else if run.len() > 1 {
			let line: Vec<String> = run.iter().map(|(a, b)| format!("{a:.1},{b:.1}")).collect();
			let area = format!(
				"{:.1},134 {} {:.1},134",
				run[0].0,
				line.join(" "),
				run[run.len() - 1].0
			);
			out.push_str(&format!(
				r#"<polygon points="{area}" fill="{colour}" opacity="0.22"/><polyline points="{}" fill="none" stroke="{colour}" stroke-width="4" stroke-linejoin="round" stroke-linecap="round"/>"#,
				line.join(" ")
			));
		}
		run.clear();
	};
	for (i, p) in points.iter().enumerate() {
		match p {
			Some(v) => run.push((x(i), y(*v))),
			None => flush(&mut run),
		}
	}
	flush(&mut run);
	out
}

/// Segmented bar (y 118..134), `fraction` lit.
fn segments(fraction: f32, colour: &str) -> String {
	const N: i32 = 10;
	let lit = (fraction.clamp(0.0, 1.0) * N as f32).round() as i32;
	(0..N)
		.map(|i| {
			let (fill, o) = if i < lit { (colour, 1.0) } else { (IDLE, 0.4) };
			format!(
				r#"<rect x="{}" y="118" width="10" height="16" rx="2" fill="{fill}" opacity="{o}"/>"#,
				12 + i * 12
			)
		})
		.collect()
}

fn usage_colour(pct: f32) -> &'static str {
	if pct >= 90.0 {
		ERR
	} else if pct >= 75.0 {
		WAIT
	} else {
		WORK
	}
}

// ---------------------------------------------------------------------------------------------
// PC stats

pub fn gpu_temp(temp: Option<f32>) -> String {
	let Some(t) = temp else {
		return dim_key("GPU", "No GPU");
	};
	let level = stats::temp_level(t);
	let colour = level_colour(level);
	let mut body = ring(72, 72, 56, 11, t / 100.0, colour);
	body.push_str(&text(72, 84, 46, 800, FG, "middle", &format!("{t:.0}°")));
	body.push_str(&text(72, 112, 22, 700, MUTED, "middle", "GPU"));
	if level == Level::Hot {
		body.push_str(&outline(ERR));
	}
	svg(&body)
}

fn load_key(
	label: &str,
	pct: Option<f32>,
	history: &[(Duration, f32)],
	window: Duration,
) -> String {
	let Some(p) = pct else {
		return dim_key(label, "No data");
	};
	let colour = usage_colour(p);
	let mut body = header(label, stats::window_label(window));
	body.push_str(&text(72, 90, 56, 800, FG, "middle", &format!("{p:.0}%")));
	body.push_str(&sparkline(&stats::buckets(history, window, 24), colour));
	svg(&body)
}

pub fn gpu_load(s: &stats::Snapshot) -> String {
	if s.gpu.is_none() {
		return dim_key("GPU", if s.no_gpu { "No GPU" } else { "Starting" });
	}
	load_key(
		"GPU",
		s.gpu.as_ref().map(|g| g.load_pct),
		&s.gpu_history,
		s.window,
	)
}

pub fn cpu_load(s: &stats::Snapshot) -> String {
	load_key("CPU", s.cpu_pct, &s.cpu_history, s.window)
}

/// "18.4" / "of 24 GB" + bar.
fn amount_key(label: &str, used_gib: f64, total_gib: f64, decimals: usize) -> String {
	let fraction = (used_gib / total_gib.max(0.01)) as f32;
	let mut body = header(label, "");
	body.push_str(&text(
		72,
		84,
		56,
		800,
		FG,
		"middle",
		&format!("{used_gib:.decimals$}"),
	));
	body.push_str(&text(
		72,
		110,
		24,
		700,
		MUTED,
		"middle",
		&format!("of {} GB", stats::total_gb(total_gib)),
	));
	body.push_str(&segments(fraction, usage_colour(fraction * 100.0)));
	svg(&body)
}

pub fn vram(s: &stats::Snapshot) -> String {
	match &s.gpu {
		Some(g) => amount_key(
			"VRAM",
			g.vram_used_mib as f64 / 1024.0,
			g.vram_total_mib as f64 / 1024.0,
			1,
		),
		None => dim_key("VRAM", if s.no_gpu { "No GPU" } else { "Starting" }),
	}
}

pub fn ram(s: &stats::Snapshot) -> String {
	const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
	match s.ram {
		Some((used, total)) => amount_key("RAM", used as f64 / GIB, total as f64 / GIB, 0),
		None => dim_key("RAM", "No data"),
	}
}

pub fn gpu_power(s: &stats::Snapshot) -> String {
	let Some(w) = s.gpu.as_ref().and_then(|g| g.power_w) else {
		return dim_key("POWER", if s.no_gpu { "No GPU" } else { "No data" });
	};
	let limit = s.gpu.as_ref().and_then(|g| g.power_limit_w);
	let mut body = header("POWER", "");
	body.push_str(&format!(
		r#"<text x="72" y="92" text-anchor="middle" font-family="{FONT}" fill="{FG}"><tspan font-size="60" font-weight="800">{w:.0}</tspan><tspan font-size="30" font-weight="700" fill="{MUTED}" dx="4">W</tspan></text>"#
	));
	if let Some(l) = limit.filter(|l| *l > 0.0) {
		let f = w / l;
		body.push_str(&segments(f, usage_colour(f * 100.0)));
	}
	svg(&body)
}

/// A key with nothing to show: label + a dim word.
fn dim_key(label: &str, words: &str) -> String {
	let mut body = header(label, "");
	let size = fit(&[words.to_owned()], 28, 124).max(20);
	body.push_str(&text(72, 88, size, 700, MUTED, "middle", words));
	svg(&body)
}

/// fork: a press that failed: amber outline and what went wrong, in up to 3 short lines.
/// OpenDeck only shows `showAlert` in its window, never on the deck, so the deck says it here.
pub fn note(words: &str) -> String {
	let lines = lines_of(words, 10, 3);
	let size = fit(&lines, 26, 124).max(18);
	let top = 72 - (lines.len() as i32 - 1) * (size + 4) / 2 + size / 3;
	let mut body = outline(WAIT);
	for (i, line) in lines.iter().enumerate() {
		body.push_str(&text(
			72,
			top + i as i32 * (size + 4),
			size,
			700,
			FG,
			"middle",
			line,
		));
	}
	svg(&body)
}

pub fn stats_keys(s: &stats::Snapshot, _now: Instant) -> Vec<String> {
	vec![
		gpu_temp(s.gpu.as_ref().map(|g| g.temp_c))
			.replace_if(s.gpu.is_none() && !s.no_gpu, || dim_key("GPU", "Starting")),
		gpu_load(s),
		vram(s),
		cpu_load(s),
		ram(s),
		gpu_power(s),
	]
}

trait ReplaceIf {
	fn replace_if(self, cond: bool, f: impl FnOnce() -> String) -> String;
}
impl ReplaceIf for String {
	fn replace_if(self, cond: bool, f: impl FnOnce() -> String) -> String {
		if cond { f() } else { self }
	}
}

// ---------------------------------------------------------------------------------------------
// Media

fn note_glyph(cx: i32, cy: i32, colour: &str, opacity: f32) -> String {
	format!(
		r#"<g transform="translate({} {})" fill="{colour}" opacity="{opacity}"><ellipse cx="0" cy="34" rx="14" ry="11"/><ellipse cx="36" cy="26" rx="14" ry="11"/><rect x="10" y="-22" width="6" height="56"/><rect x="46" y="-30" width="6" height="56"/><path d="M10 -22 L52 -30 L52 -16 L10 -8 Z"/></g>"#,
		cx - 22,
		cy - 10
	)
}

pub fn cover(track: Option<&Track>) -> String {
	match track {
		Some(Track {
			cover: Some(url), ..
		}) => svg(&format!(
			r#"<image href="{}" x="0" y="0" width="144" height="144" preserveAspectRatio="xMidYMid slice"/>"#,
			escape(url)
		)),
		Some(_) => svg(&note_glyph(72, 66, VIOLET, 1.0)),
		None => {
			let mut body = note_glyph(72, 52, IDLE, 0.8);
			body.push_str(&text(72, 126, 24, 700, MUTED, "middle", "Nothing on"));
			svg(&body)
		}
	}
}

/// Up to `lines` lines of whole words, at most `chars` each; the last gets "…" if cut.
pub fn lines_of(s: &str, chars: usize, lines: usize) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for w in s.split_whitespace() {
		let w: String = if w.chars().count() > chars {
			w.chars().take(chars - 1).collect::<String>() + "…"
		} else {
			w.to_owned()
		};
		let fits = out
			.last()
			.is_some_and(|l| l.chars().count() + 1 + w.chars().count() <= chars);
		if fits {
			let l = out.last_mut().unwrap();
			l.push(' ');
			l.push_str(&w);
		} else if out.len() == lines {
			let last = out.last_mut().unwrap();
			if !last.ends_with('…') {
				// "…" is narrow: a full line may take it as one extra character.
				if last.chars().count() > chars {
					*last = last.chars().take(chars - 1).collect::<String>();
				}
				*last = last.trim_end().to_owned() + "…";
			}
			return out;
		} else {
			out.push(w);
		}
	}
	out
}

pub fn title(track: Option<&Track>) -> String {
	let Some(t) = track else {
		return dim_key("MEDIA", "Nothing on");
	};
	let lines = lines_of(&t.title, 10, 2);
	let size = fit(&lines, 30, 132).max(22);
	let mut body = String::new();
	let top = if lines.len() > 1 { 48 } else { 64 };
	for (i, l) in lines.iter().enumerate() {
		body.push_str(&text(72, top + i as i32 * 34, size, 800, FG, "middle", l));
	}
	let artist = lines_of(&t.artist, 11, 1).pop().unwrap_or_default();
	body.push_str(&text(72, 124, 24, 700, MUTED, "middle", &artist));
	svg(&body)
}

pub fn play(track: Option<&Track>, volume: Option<&(f32, String)>) -> String {
	if let Some((level, app)) = volume {
		let mut body = ring(72, 64, 48, 10, *level, WORK);
		body.push_str(&text(
			72,
			78,
			40,
			800,
			FG,
			"middle",
			&format!("{:.0}%", level * 100.0),
		));
		let app = lines_of(app, 10, 1).pop().unwrap_or_default();
		body.push_str(&text(72, 136, 24, 700, MUTED, "middle", &app));
		return svg(&body);
	}
	let playing = track.is_some_and(|t| t.playing);
	let (fraction, elapsed) = match track.and_then(|t| t.position) {
		Some((p, len)) => (
			p.as_secs_f32() / len.as_secs_f32().max(1.0),
			media::clock(p),
		),
		None => (0.0, String::new()),
	};
	let colour = if playing { DONE } else { IDLE };
	let mut body = ring(72, 62, 48, 9, fraction, colour);
	if playing {
		body.push_str(&format!(
			r#"<rect x="56" y="42" width="11" height="40" rx="3" fill="{FG}"/><rect x="77" y="42" width="11" height="40" rx="3" fill="{FG}"/>"#
		));
	} else {
		body.push_str(&format!(
			r#"<path d="M60 40 L92 62 L60 84 Z" fill="{FG}"/>"#
		));
	}
	let under = if elapsed.is_empty() {
		if playing { "Playing" } else { "Paused" }.to_owned()
	} else {
		elapsed
	};
	body.push_str(&text(72, 136, 26, 700, MUTED, "middle", &under));
	svg(&body)
}

pub fn next_key() -> String {
	let mut body = format!(
		r#"<path d="M36 34 L70 60 L36 86 Z M70 34 L104 60 L70 86 Z" fill="{FG}"/><rect x="104" y="34" width="9" height="52" rx="2" fill="{FG}"/>"#
	);
	body.push_str(&text(72, 128, 28, 800, FG, "middle", "Next"));
	svg(&body)
}

fn headset_glyph(colour: &str) -> String {
	format!(
		r#"<g fill="none" stroke="{colour}" stroke-width="8" stroke-linecap="round"><path d="M44 72 V60 a28 28 0 0 1 56 0 V72"/></g><rect x="36" y="64" width="16" height="26" rx="5" fill="{colour}"/><rect x="92" y="64" width="16" height="26" rx="5" fill="{colour}"/>"#
	)
}

fn speaker_glyph(colour: &str, muted: bool) -> String {
	let mut s = format!(r#"<path d="M40 52 H54 L72 38 V90 L54 76 H40 Z" fill="{colour}"/>"#);
	if muted {
		s.push_str(&format!(
			r#"<path d="M84 52 L104 76 M104 52 L84 76" stroke="{colour}" stroke-width="7" stroke-linecap="round"/>"#
		));
	} else {
		s.push_str(&format!(
			r#"<path d="M84 52 a16 16 0 0 1 0 24 M94 44 a28 28 0 0 1 0 40" fill="none" stroke="{colour}" stroke-width="6" stroke-linecap="round"/>"#
		));
	}
	s
}

/// Short name of an output kind: "Headphones" -> "Headset".
pub fn output_word(kind: &str) -> String {
	let k = kind.to_lowercase();
	if k.contains("head") || k.contains("ear") {
		"Headset".to_owned()
	} else if k.contains("speak") {
		"Speakers".to_owned()
	} else if kind.trim().is_empty() {
		"Output".to_owned()
	} else {
		lines_of(kind.split_whitespace().next().unwrap_or(kind), 9, 1)
			.pop()
			.unwrap_or_default()
	}
}

pub fn output(out: Option<&Output>) -> String {
	let Some(o) = out else {
		return dim_key("OUTPUT", "No device");
	};
	let word = output_word(&o.kind);
	let headset = word == "Headset";
	let colour = if o.muted { ERR } else { FG };
	let mut body = String::from(r#"<g transform="translate(0 -8)">"#);
	body.push_str(&if headset && !o.muted {
		headset_glyph(colour)
	} else {
		speaker_glyph(colour, o.muted)
	});
	body.push_str("</g>");
	let label = if o.muted { "Muted".to_owned() } else { word };
	body.push_str(&text(
		72,
		124,
		28,
		800,
		if o.muted { ERR } else { FG },
		"middle",
		&label,
	));
	if o.muted {
		body.push_str(&outline(ERR));
	}
	svg(&body)
}

fn mic_glyph(colour: &str, muted: bool) -> String {
	let mut s = format!(
		r#"<rect x="58" y="26" width="28" height="48" rx="14" fill="{colour}"/><path d="M46 60 a26 26 0 0 0 52 0" fill="none" stroke="{colour}" stroke-width="7" stroke-linecap="round"/><rect x="68" y="84" width="8" height="14" fill="{colour}"/>"#
	);
	if muted {
		s.push_str(&format!(
			r#"<path d="M40 30 L104 96" stroke="{BG}" stroke-width="14" stroke-linecap="round"/><path d="M40 30 L104 96" stroke="{colour}" stroke-width="7" stroke-linecap="round"/>"#
		));
	}
	s
}

pub fn mic(muted: Option<bool>) -> String {
	let Some(m) = muted else {
		return dim_key("MIC", "No mic");
	};
	let colour = if m { ERR } else { DONE };
	let mut body = mic_glyph(colour, m);
	body.push_str(&text(
		72,
		128,
		28,
		800,
		colour,
		"middle",
		if m { "Muted" } else { "Mic on" },
	));
	if m {
		body.push_str(&outline(ERR));
	}
	svg(&body)
}

pub fn media_keys(s: &media::Snapshot, _now: Instant) -> Vec<String> {
	let t = s.track.as_ref();
	vec![
		cover(t),
		title(t),
		play(t, s.volume.as_ref()),
		next_key(),
		output(s.output.as_ref()),
		mic(s.mic_muted),
	]
}

// ---------------------------------------------------------------------------------------------
// Windows

pub fn window_key(w: Option<&winlist::Win>, selected: bool) -> String {
	let Some(w) = w else {
		return blank();
	};
	let mut body = String::new();
	match &w.thumb {
		Some(url) => body.push_str(&format!(
			r#"<image href="{}" x="0" y="4" width="144" height="102" preserveAspectRatio="xMidYMid meet"/>"#,
			escape(url)
		)),
		None => body.push_str(&format!(
			r#"<rect x="30" y="24" width="84" height="64" rx="6" fill="none" stroke="{IDLE}" stroke-width="6"/><rect x="30" y="24" width="84" height="14" fill="{IDLE}"/>"#
		)),
	}
	body.push_str(r##"<rect x="0" y="106" width="144" height="38" fill="#1a1e25"/>"##);
	let name = lines_of(&w.app, 10, 1).pop().unwrap_or_default();
	let size = fit(std::slice::from_ref(&name), 26, 128).max(20);
	body.push_str(&text(72, 134, size, 800, FG, "middle", &name));
	if selected {
		body.push_str(frame());
	}
	svg(&body)
}

pub fn window_keys(s: &winlist::Snapshot) -> Vec<String> {
	(0..winlist::SLOTS)
		.map(|i| window_key(s.shown.get(i), s.selected == Some(i)))
		.collect()
}

// ---------------------------------------------------------------------------------------------
// Banner

fn page_glyph(page: Page, colour: &str) -> String {
	match page {
		Page::AiDock => format!(
			r#"<path d="M72 22 C76 52 92 68 122 72 C92 76 76 92 72 122 C68 92 52 76 22 72 C52 68 68 52 72 22 Z" fill="{colour}"/>"#
		),
		Page::Stats => format!(
			r#"<rect x="30" y="76" width="20" height="40" rx="3" fill="{colour}"/><rect x="62" y="46" width="20" height="70" rx="3" fill="{colour}"/><rect x="94" y="28" width="20" height="88" rx="3" fill="{colour}"/>"#
		),
		Page::Media => note_glyph(72, 66, colour, 1.0),
		Page::Windows => format!(
			r#"<rect x="28" y="28" width="40" height="40" rx="4" fill="{colour}"/><rect x="76" y="28" width="40" height="40" rx="4" fill="{colour}"/><rect x="28" y="76" width="40" height="40" rx="4" fill="{colour}"/><rect x="76" y="76" width="40" height="40" rx="4" fill="{colour}"/>"#
		),
	}
}

pub fn page_colour(page: Page) -> &'static str {
	match page {
		Page::AiDock => VIOLET,
		Page::Stats => WORK,
		Page::Media => DONE,
		Page::Windows => WAIT,
	}
}

/// Top row while landing on a page: its glyph, its name, where it is in the order.
pub fn banner(page: Page, on: &[Page]) -> Vec<String> {
	let colour = page_colour(page);
	let bar = format!(r#"<rect x="0" y="132" width="144" height="12" fill="{colour}"/>"#);
	let glyph = svg(&format!("{}{bar}", page_glyph(page, colour)));
	let words: Vec<String> = page.name().split(' ').map(str::to_owned).collect();
	let size = fit(&words, 44, 132).max(28);
	let mut name = String::new();
	let top = 72 - (words.len() as i32 - 1) * (size + 4) / 2 + size * 36 / 100;
	for (i, w) in words.iter().enumerate() {
		name.push_str(&text(
			72,
			top + i as i32 * (size + 4),
			size,
			800,
			FG,
			"middle",
			w,
		));
	}
	name.push_str(&bar);
	let at = on.iter().position(|p| *p == page).unwrap_or(0);
	let n = on.len().max(1) as i32;
	let gap = 26;
	let left = 72 - (n - 1) * gap / 2;
	let mut dots: String = (0..n)
		.map(|i| {
			let (r, fill) = if i as usize == at {
				(9, colour)
			} else {
				(6, IDLE)
			};
			format!(
				r#"<circle cx="{}" cy="60" r="{r}" fill="{fill}"/>"#,
				left + i * gap
			)
		})
		.collect();
	dots.push_str(&text(
		72,
		112,
		26,
		700,
		MUTED,
		"middle",
		&format!("{} of {}", at + 1, n),
	));
	dots.push_str(&bar);
	vec![glyph, svg(&name), svg(&dots)]
}

#[cfg(test)]
mod tests {
	use super::*;

	fn decoded(url: &str) -> String {
		let body = url.strip_prefix("data:image/svg+xml,").unwrap();
		let mut out = Vec::new();
		let b = body.as_bytes();
		let mut i = 0;
		while i < b.len() {
			if b[i] == b'%' {
				out.push(
					u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap(), 16).unwrap(),
				);
				i += 3;
			} else {
				out.push(b[i]);
				i += 1;
			}
		}
		String::from_utf8(out).unwrap()
	}

	#[test]
	fn temperature_ring_colours_and_hot_outline() {
		assert!(decoded(&gpu_temp(Some(60.0))).contains(DONE));
		assert!(decoded(&gpu_temp(Some(78.0))).contains(WAIT));
		let hot = decoded(&gpu_temp(Some(88.0)));
		assert!(hot.contains(ERR));
		assert!(hot.contains(r#"stroke-width="8""#), "red outline when hot");
		assert!(!decoded(&gpu_temp(Some(60.0))).contains(r#"stroke-width="8""#));
	}

	#[test]
	fn titles_wrap_to_two_lines() {
		assert_eq!(
			lines_of("Bohemian Rhapsody", 9, 2),
			["Bohemian", "Rhapsody"]
		);
		assert_eq!(
			lines_of("Somebody That I Used To Know", 9, 2),
			["Somebody", "That I…"]
		);
		assert_eq!(
			lines_of("I discovered a sound that leaks", 10, 2),
			["I", "discovered…"]
		);
		assert_eq!(lines_of("Supercalifragilistic", 9, 2), ["Supercal…"]);
		assert!(lines_of("", 9, 2).is_empty());
	}

	#[test]
	fn output_words() {
		assert_eq!(output_word("Headphones"), "Headset");
		assert_eq!(output_word("Speakers"), "Speakers");
		assert_eq!(output_word("Realtek Digital Output"), "Realtek");
		assert_eq!(output_word(""), "Output");
	}

	#[test]
	fn every_key_is_a_complete_svg() {
		let s = stats::Snapshot::default();
		let m = media::Snapshot::default();
		let w = winlist::Snapshot::default();
		let now = Instant::now();
		for k in stats_keys(&s, now)
			.into_iter()
			.chain(media_keys(&m, now))
			.chain(window_keys(&w))
			.chain(banner(Page::Media, &super::super::ORDER))
		{
			let d = decoded(&k);
			assert!(d.starts_with("<svg") && d.ends_with("</svg>"));
		}
	}

	/// Writes every page key as an SVG file, to look at them at 64 px (a contact sheet) before shipping.
	/// Run: `cargo test -- --ignored write_page_keys` with AIDECK_KEYS_OUT set.
	#[test]
	#[ignore]
	fn write_page_keys() {
		let Some(dir) = std::env::var_os("AIDECK_KEYS_OUT") else {
			return;
		};
		let dir = std::path::PathBuf::from(dir);
		std::fs::create_dir_all(&dir).unwrap();
		let now = Instant::now();
		let hist: Vec<(Duration, f32)> = (0..60)
			.map(|i| {
				(
					Duration::from_secs(60 - i),
					40.0 + 40.0 * ((i as f32) / 6.0).sin().abs(),
				)
			})
			.collect();
		let s = stats::Snapshot {
			gpu: Some(stats::Gpu {
				temp_c: 84.0,
				load_pct: 87.0,
				vram_used_mib: 18841.0,
				vram_total_mib: 24576.0,
				power_w: Some(312.0),
				power_limit_w: Some(350.0),
			}),
			no_gpu: false,
			cpu_pct: Some(23.0),
			ram: Some((41 * (1 << 30), 64 * (1 << 30))),
			gpu_history: hist.clone(),
			cpu_history: hist,
			window: Duration::from_secs(60),
		};
		let track = Track {
			title: "Somebody That I Used To Know".into(),
			artist: "Gotye, Kimbra".into(),
			playing: true,
			position: Some((Duration::from_secs(83), Duration::from_secs(244))),
			app: "Spotify.exe".into(),
			cover: None,
		};
		let m = media::Snapshot {
			track: Some(track.clone()),
			output: Some(Output {
				kind: "Headphones".into(),
				device: "Arctis".into(),
				muted: false,
				can_flip: true,
			}),
			mic_muted: Some(true),
			volume: None,
		};
		let mut keys: Vec<(String, String)> = Vec::new();
		for (i, k) in stats_keys(&s, now).into_iter().enumerate() {
			keys.push((format!("stats-{i}"), k));
		}
		for (i, k) in media_keys(&m, now).into_iter().enumerate() {
			keys.push((format!("media-{i}"), k));
		}
		keys.push(("stats-temp-ok".into(), gpu_temp(Some(61.0))));
		keys.push((
			"media-volume".into(),
			play(Some(&track), Some(&(0.42, "Spotify".into()))),
		));
		keys.push((
			"media-paused".into(),
			play(
				Some(&Track {
					playing: false,
					..track.clone()
				}),
				None,
			),
		));
		keys.push(("media-mic-on".into(), mic(Some(false))));
		keys.push((
			"media-out-muted".into(),
			output(Some(&Output {
				kind: "Speakers".into(),
				device: String::new(),
				muted: true,
				can_flip: true,
			})),
		));
		keys.push(("media-none-cover".into(), cover(None)));
		keys.push(("media-none-title".into(), title(None)));
		let wins = winlist::Snapshot {
			shown: [
				"Edge", "VS Code", "Claude", "Terminal", "Explorer", "Spotify",
			]
			.iter()
			.enumerate()
			.map(|(i, a)| winlist::Win {
				hwnd: i as isize,
				app: (*a).into(),
				title: String::new(),
				thumb: None,
				icon_only: false,
			})
			.collect(),
			selected: Some(1),
		};
		for (i, k) in window_keys(&wins).into_iter().enumerate() {
			keys.push((format!("windows-{i}"), k));
		}
		for p in super::super::ORDER {
			for (i, k) in banner(p, &super::super::ORDER).into_iter().enumerate() {
				keys.push((format!("banner-{}-{i}", p.key()), k));
			}
		}
		for (name, url) in keys {
			std::fs::write(dir.join(format!("{name}.svg")), decoded(&url)).unwrap();
		}
	}
}
