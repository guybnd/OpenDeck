//! fork: export a deck's whole layout (every profile of one device: keys, knobs, round buttons,
//! their settings and custom images) to one shareable `.aidock` file, and import it back.
//!
//! The file is a zip:
//! - `layout.json`: [`Manifest`] (format version, the deck shape it came from, plugins it uses)
//! - `profiles/<id>.json`: the profile exactly as stored on disk (paths are already relative)
//! - `images/<id>/<Controller.pos.index>/<file>`: custom key images
//!
//! Import never trusts paths from the file: profile ids must match the editor's own name rule and
//! image paths are rebuilt from checked segments. Actions from plugins that aren't installed are
//! listed before import; OpenDeck drops them when it loads the profile, so the preview says so.

use crate::events::frontend::Error;
use crate::shared::{ActionInstance, DEVICES, DeviceInfo, Profile, config_dir};
use crate::store::profiles::{acquire_locks_mut, get_device_profiles};

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, command};
use tauri_plugin_dialog::{DialogExt, FilePath};

pub const FORMAT: &str = "aidock-layout";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "aidock";
/// Refuse files that unpack to more than this (a layout with images is a few MB at most).
const MAX_UNPACKED: u64 = 256 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct DeviceShape {
	pub name: String,
	pub rows: u8,
	pub columns: u8,
	pub encoders: u8,
	pub touchpoints: u8,
	pub infobars: u8,
}

impl From<&DeviceInfo> for DeviceShape {
	fn from(d: &DeviceInfo) -> Self {
		Self {
			name: d.name.clone(),
			rows: d.rows,
			columns: d.columns,
			encoders: d.encoders,
			touchpoints: d.touchpoints,
			infobars: d.infobars,
		}
	}
}

impl DeviceShape {
	fn same_controls(&self, other: &DeviceShape) -> bool {
		(self.rows, self.columns, self.encoders, self.touchpoints, self.infobars) == (other.rows, other.columns, other.encoders, other.touchpoints, other.infobars)
	}
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PluginUse {
	pub id: String,
	pub name: String,
	pub actions: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Manifest {
	pub format: String,
	pub version: u32,
	pub app_version: String,
	pub exported: String,
	pub device: DeviceShape,
	pub selected_profile: Option<String>,
	pub profiles: Vec<String>,
	pub plugins: Vec<PluginUse>,
}

/// Profile ids as the editor allows them: `name` or `folder/name`, letters, digits, `_` and spaces.
pub fn valid_id(id: &str) -> bool {
	let parts: Vec<&str> = id.split('/').collect();
	parts.len() <= 2
		&& parts
			.iter()
			.all(|p| !p.is_empty() && p.trim() == *p && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' '))
}

/// Image context dirs look like `Keypad.0.0`; profile name segments never contain a dot.
fn is_context_segment(s: &str) -> bool {
	let parts: Vec<&str> = s.split('.').collect();
	parts.len() == 3 && !parts[0].is_empty() && parts[0].chars().all(|c| c.is_ascii_alphanumeric()) && parts[1..].iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn is_safe_file_name(s: &str) -> bool {
	!s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0'])
}

fn id_path(base: &Path, id: &str) -> PathBuf {
	id.split('/').fold(base.to_path_buf(), |p, seg| p.join(seg))
}

/// Profile ids stored for a device, from the files on disk (no `.bak`/`.temp`, valid names only).
fn stored_profiles(config: &Path, device: &str) -> Vec<String> {
	let root = config.join("profiles").join(device);
	let mut ids = vec![];
	let Ok(entries) = fs::read_dir(&root) else { return ids };
	for entry in entries.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let path = entry.path();
		if path.is_file() {
			if let Some(id) = name.strip_suffix(".json") {
				ids.push(id.to_owned());
			}
		} else if path.is_dir()
			&& let Ok(sub) = fs::read_dir(&path)
		{
			for subentry in sub.flatten() {
				let subname = subentry.file_name().to_string_lossy().into_owned();
				if subentry.path().is_file()
					&& let Some(id) = subname.strip_suffix(".json")
				{
					ids.push(format!("{name}/{id}"));
				}
			}
		}
	}
	ids.retain(|id| valid_id(id));
	ids.sort();
	ids
}

/// Plugin id -> action names used by a stored profile (children of multi-actions and knobs too).
fn collect_plugins(profile: &serde_json::Value, into: &mut BTreeMap<String, BTreeSet<String>>) {
	fn visit(instance: &serde_json::Value, into: &mut BTreeMap<String, BTreeSet<String>>) {
		let action = &instance["action"];
		if let Some(plugin) = action["plugin"].as_str()
			&& !plugin.is_empty()
			&& plugin != "opendeck"
		{
			into.entry(plugin.to_owned()).or_default().insert(action["name"].as_str().unwrap_or_default().to_owned());
		}
		if let Some(children) = instance["children"].as_array() {
			children.iter().for_each(|c| visit(c, into));
		}
	}
	for list in ["keys", "sliders", "infobars"] {
		if let Some(slots) = profile[list].as_array() {
			slots.iter().filter(|s| !s.is_null()).for_each(|s| visit(s, into));
		}
	}
}

fn add_images<W: Write + Seek>(zip: &mut zip::ZipWriter<W>, dir: &Path, prefix: &str, options: zip::write::SimpleFileOptions) -> anyhow::Result<()> {
	for entry in fs::read_dir(dir)?.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let path = entry.path();
		if path.is_dir() {
			add_images(zip, &path, &format!("{prefix}/{name}"), options)?;
		} else if is_safe_file_name(&name) {
			zip.start_file(format!("{prefix}/{name}"), options)?;
			zip.write_all(&fs::read(&path)?)?;
		}
	}
	Ok(())
}

/// Write every stored profile of `device` (under `config`) into a layout file.
pub fn write_layout<W: Write + Seek>(config: &Path, device: &str, shape: DeviceShape, selected: Option<String>, plugin_name: impl Fn(&str) -> Option<String>, out: W) -> anyhow::Result<Manifest> {
	let profiles = stored_profiles(config, device);
	if profiles.is_empty() {
		bail!("this deck has no saved profiles yet");
	}

	let mut zip = zip::ZipWriter::new(out);
	let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
	let mut plugins = BTreeMap::new();

	for id in &profiles {
		let bytes = fs::read(id_path(&config.join("profiles").join(device), &format!("{id}.json"))).with_context(|| format!("couldn't read profile {id}"))?;
		let value: serde_json::Value = serde_json::from_slice(&bytes).with_context(|| format!("profile {id} isn't valid JSON"))?;
		collect_plugins(&value, &mut plugins);
		zip.start_file(format!("profiles/{id}.json"), options)?;
		zip.write_all(&bytes)?;

		// Only this profile's context dirs: a folder with the same name holds other profiles' images.
		let images = id_path(&config.join("images").join(device), id);
		if let Ok(entries) = fs::read_dir(&images) {
			for entry in entries.flatten() {
				let name = entry.file_name().to_string_lossy().into_owned();
				if entry.path().is_dir() && is_context_segment(&name) {
					add_images(&mut zip, &entry.path(), &format!("images/{id}/{name}"), options)?;
				}
			}
		}
	}

	let manifest = Manifest {
		format: FORMAT.to_owned(),
		version: VERSION,
		app_version: crate::built_info::PKG_VERSION.to_owned(),
		exported: chrono::Local::now().to_rfc3339(),
		device: shape,
		selected_profile: selected.filter(|s| profiles.contains(s)),
		profiles,
		plugins: plugins
			.into_iter()
			.map(|(id, actions)| PluginUse {
				name: plugin_name(&id).unwrap_or_else(|| id.clone()),
				actions: actions.into_iter().filter(|a| !a.is_empty()).collect(),
				id,
			})
			.collect(),
	};
	zip.start_file("layout.json", options)?;
	zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
	zip.finish()?;
	Ok(manifest)
}

/// A layout file read into memory and checked.
pub struct Archive {
	pub manifest: Manifest,
	pub profiles: BTreeMap<String, Vec<u8>>,
	/// profile id -> (`Context.dir/file` relative path, bytes)
	pub images: BTreeMap<String, Vec<(String, Vec<u8>)>>,
	/// Entries that were left out (bad names, unreadable profiles).
	pub skipped: Vec<String>,
}

pub fn read_layout<R: Read + Seek>(source: R) -> anyhow::Result<Archive> {
	let mut zip = zip::ZipArchive::new(source).context("not a layout file (not a zip)")?;
	let mut manifest: Option<Manifest> = None;
	let mut profiles = BTreeMap::new();
	let mut images: BTreeMap<String, Vec<(String, Vec<u8>)>> = BTreeMap::new();
	let mut skipped = vec![];
	let mut total: u64 = 0;

	for i in 0..zip.len() {
		let mut file = zip.by_index(i)?;
		if file.is_dir() {
			continue;
		}
		let name = file.name().replace('\\', "/");
		let mut bytes = vec![];
		(&mut file).take(MAX_UNPACKED - total + 1).read_to_end(&mut bytes)?;
		total += bytes.len() as u64;
		if total > MAX_UNPACKED {
			bail!("layout file is too large");
		}

		if name == "layout.json" {
			manifest = Some(serde_json::from_slice(&bytes).context("layout.json is damaged")?);
		} else if let Some(id) = name.strip_prefix("profiles/").and_then(|n| n.strip_suffix(".json")) {
			let ok = valid_id(id) && serde_json::from_slice::<serde_json::Value>(&bytes).map(|v| v.is_object()).unwrap_or(false);
			if ok {
				profiles.insert(id.to_owned(), bytes);
			} else {
				skipped.push(name);
			}
		} else if let Some(rest) = name.strip_prefix("images/") {
			let segs: Vec<&str> = rest.split('/').collect();
			let ctx = segs.iter().position(|s| is_context_segment(s));
			match ctx {
				Some(c) if (1..=2).contains(&c) && segs.len() == c + 2 && valid_id(&segs[..c].join("/")) && is_safe_file_name(segs[c + 1]) => {
					images.entry(segs[..c].join("/")).or_default().push((format!("{}/{}", segs[c], segs[c + 1]), bytes));
				}
				_ => skipped.push(name),
			}
		} else {
			skipped.push(name);
		}
	}

	let manifest = manifest.ok_or_else(|| anyhow!("not an AI Dock layout file (no layout.json)"))?;
	if manifest.format != FORMAT {
		bail!("not an AI Dock layout file");
	}
	if manifest.version > VERSION {
		bail!("this layout was made by a newer AI Dock (format {}); update AI Dock to import it", manifest.version);
	}
	if profiles.is_empty() {
		bail!("the layout file has no profiles");
	}
	images.retain(|id, _| profiles.contains_key(id));
	Ok(Archive { manifest, profiles, images, skipped })
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ProfilePlan {
	/// Name in the file.
	pub id: String,
	/// A profile with this name already exists on the deck.
	pub exists: bool,
	/// Name used when keeping both (same as `id` when there's no clash).
	pub keep_both_id: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Preview {
	pub path: String,
	pub exported: String,
	pub app_version: String,
	pub source_device: DeviceShape,
	pub same_controls: bool,
	pub selected_profile: Option<String>,
	pub profiles: Vec<ProfilePlan>,
	pub missing_plugins: Vec<PluginUse>,
	pub skipped: Vec<String>,
}

fn unique_id(id: &str, taken: &BTreeSet<String>) -> String {
	let (folder, name) = match id.split_once('/') {
		Some((f, n)) => (Some(f), n),
		None => (None, id),
	};
	let with = |n: String| folder.map(|f| format!("{f}/{n}")).unwrap_or(n);
	let mut candidate = with(format!("{name} imported"));
	let mut n = 2;
	while taken.contains(&candidate) {
		candidate = with(format!("{name} imported {n}"));
		n += 1;
	}
	candidate
}

pub fn plan(archive: &Archive, path: String, existing: &[String], installed: impl Fn(&str) -> bool, target: &DeviceShape) -> Preview {
	let mut taken: BTreeSet<String> = existing.iter().cloned().chain(archive.profiles.keys().cloned()).collect();
	let profiles = archive
		.profiles
		.keys()
		.map(|id| {
			let exists = existing.contains(id);
			let keep_both_id = if exists { unique_id(id, &taken) } else { id.clone() };
			taken.insert(keep_both_id.clone());
			ProfilePlan { id: id.clone(), exists, keep_both_id }
		})
		.collect();

	// Recount from the profiles themselves; the manifest list is only used for display names.
	let mut used = BTreeMap::new();
	for bytes in archive.profiles.values() {
		if let Ok(value) = serde_json::from_slice(bytes) {
			collect_plugins(&value, &mut used);
		}
	}
	let missing_plugins = used
		.into_iter()
		.filter(|(id, _)| !installed(id))
		.map(|(id, actions)| PluginUse {
			name: archive.manifest.plugins.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| id.clone()),
			actions: actions.into_iter().filter(|a| !a.is_empty()).collect(),
			id,
		})
		.collect();

	Preview {
		path,
		exported: archive.manifest.exported.clone(),
		app_version: archive.manifest.app_version.clone(),
		same_controls: archive.manifest.device.same_controls(target),
		source_device: archive.manifest.device.clone(),
		selected_profile: archive.manifest.selected_profile.clone().filter(|s| archive.profiles.contains_key(s)),
		profiles,
		missing_plugins,
		skipped: archive.skipped.clone(),
	}
}

/// `(id in file, id on deck)` pairs for the chosen mode.
pub fn targets(preview: &Preview, replace: bool) -> Vec<(String, String)> {
	preview.profiles.iter().map(|p| (p.id.clone(), if replace { p.id.clone() } else { p.keep_both_id.clone() })).collect()
}

/// Write the profiles and their images into `config` for `device`. Existing images of a replaced
/// profile are removed first so stale custom images don't linger.
pub fn write_profiles(config: &Path, device: &str, archive: &Archive, targets: &[(String, String)]) -> anyhow::Result<()> {
	let profiles_dir = config.join("profiles").join(device);
	let images_dir = config.join("images").join(device);
	for (source, target) in targets {
		if !valid_id(target) {
			bail!("invalid profile name {target}");
		}
		let Some(bytes) = archive.profiles.get(source) else { continue };
		let file = id_path(&profiles_dir, &format!("{target}.json"));
		fs::create_dir_all(file.parent().unwrap())?;
		let _ = fs::remove_file(file.with_extension("json.temp"));
		let _ = fs::remove_file(file.with_extension("json.bak"));
		fs::write(&file, bytes)?;

		let target_images = id_path(&images_dir, target);
		if let Ok(entries) = fs::read_dir(&target_images) {
			for entry in entries.flatten() {
				if entry.path().is_dir() && is_context_segment(&entry.file_name().to_string_lossy()) {
					let _ = fs::remove_dir_all(entry.path());
				}
			}
		}
		for (rel, data) in archive.images.get(source).map(|v| v.as_slice()).unwrap_or_default() {
			let (ctx, name) = rel.split_once('/').unwrap();
			let dir = target_images.join(ctx);
			fs::create_dir_all(&dir)?;
			fs::write(dir.join(name), data)?;
		}
	}
	Ok(())
}

fn sanitize_file_name(s: &str) -> String {
	let cleaned: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' }).collect();
	cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn installed_plugin(id: &str) -> bool {
	id == "opendeck" || config_dir().join("plugins").join(id).exists()
}

fn device_info(device: &str) -> Result<DeviceInfo, Error> {
	DEVICES.get(device).map(|d| d.value().clone()).ok_or_else(|| anyhow!("device {device} not found").into())
}

#[command]
pub async fn fork_export_layout(app: AppHandle, device: String) -> Result<Option<String>, Error> {
	let info = device_info(&device)?;
	crate::store::profiles::flush_stale_profiles().await?;
	let selected = acquire_locks_mut().await.device_stores.get_selected_profile(&device).ok();

	let name = sanitize_file_name(&info.name);
	let filename = format!(
		"AI Dock layout - {} - {}.{EXTENSION}",
		if name.is_empty() { "deck" } else { &name },
		chrono::Local::now().format("%Y-%m-%d")
	);
	let Some(FilePath::Path(path)) = app.dialog().file().set_file_name(filename).add_filter("AI Dock layout", &[EXTENSION]).blocking_save_file() else {
		return Ok(None);
	};

	let part = path.with_extension(format!("{EXTENSION}.part"));
	let config = config_dir();
	let plugin_name = |id: &str| crate::plugins::manifest::read_manifest(&config.join("plugins").join(id)).ok().map(|m| m.name);
	let result = fs::File::create(&part)
		.map_err(anyhow::Error::from)
		.and_then(|f| write_layout(&config, &device, (&info).into(), selected, plugin_name, f));
	if let Err(error) = result {
		let _ = fs::remove_file(&part);
		return Err(error.into());
	}
	fs::rename(&part, &path)?;
	Ok(Some(path.to_string_lossy().into_owned()))
}

fn load(path: &Path) -> anyhow::Result<Archive> {
	read_layout(fs::File::open(path).with_context(|| format!("couldn't open {}", path.display()))?)
}

#[command]
pub async fn fork_preview_layout(app: AppHandle, device: String) -> Result<Option<Preview>, Error> {
	let info = device_info(&device)?;
	let Some(FilePath::Path(path)) = app.dialog().file().add_filter("AI Dock layout", &[EXTENSION, "zip"]).blocking_pick_file() else {
		return Ok(None);
	};
	let archive = load(&path)?;
	let existing = get_device_profiles(&device)?;
	Ok(Some(plan(&archive, path.to_string_lossy().into_owned(), &existing, installed_plugin, &(&info).into())))
}

fn instances(profile: &Profile) -> Vec<ActionInstance> {
	let mut all = vec![];
	for instance in profile.keys.iter().chain(&profile.sliders).chain(&profile.infobars).flatten() {
		if crate::fork::knob::is_parent(&instance.action.uuid) {
			all.extend(instance.children.clone().unwrap_or_default());
		} else {
			all.push(instance.clone());
		}
	}
	all
}

/// Import a previewed layout file. `replace` overwrites profiles with the same name; otherwise
/// clashing profiles come in under their `keep_both_id`. Switches the deck to the layout's selected
/// profile and returns its id on this deck.
#[command]
pub async fn fork_import_layout(device: String, path: String, replace: bool) -> Result<String, Error> {
	let info = device_info(&device)?;
	let archive = load(Path::new(&path))?;
	let existing = get_device_profiles(&device)?;
	let preview = plan(&archive, path, &existing, installed_plugin, &(&info).into());
	let targets = targets(&preview, replace);
	let switch_to = preview
		.selected_profile
		.as_ref()
		.and_then(|s| targets.iter().find(|(source, _)| source == s))
		.or_else(|| targets.first())
		.map(|(_, target)| target.clone())
		.ok_or_else(|| anyhow!("the layout file has no profiles"))?;

	crate::store::profiles::flush_stale_profiles().await?;
	let mut locks = acquire_locks_mut().await;

	// Take the current page off the deck (it's being replaced or switched away from).
	let current = locks.device_stores.get_selected_profile(&device)?;
	if let Ok(store) = locks.profile_stores.get_profile_store(&info, &current) {
		for instance in instances(&store.value) {
			let _ = crate::events::outbound::will_appear::will_disappear(&instance, false).await;
		}
	}
	let _ = crate::events::outbound::devices::clear_screen(device.clone()).await;

	for (_, target) in &targets {
		locks.profile_stores.remove_profile(&device, target);
	}
	let written = write_profiles(&config_dir(), &device, &archive, &targets);

	// Load every imported profile (this drops actions whose plugin isn't installed), then show the new page.
	for (_, target) in &targets {
		if let Err(error) = locks.profile_stores.get_profile_store_mut(&info, target).await {
			log::warn!("layout import: couldn't load {target}: {error}");
		}
	}
	let shown = if written.is_ok() { switch_to.clone() } else { current };
	let store = locks.profile_stores.get_profile_store_mut(&info, &shown).await?;
	for instance in instances(&store.value) {
		let _ = crate::events::outbound::will_appear::will_appear(&instance).await;
	}
	locks.device_stores.set_selected_profile(&device, shown)?;
	written?;
	Ok(switch_to)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Cursor;

	struct TempDir(PathBuf);
	impl TempDir {
		fn new(tag: &str) -> Self {
			let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
			let dir = std::env::temp_dir().join(format!("aidock-layout-{tag}-{}-{nanos}", std::process::id()));
			fs::create_dir_all(&dir).unwrap();
			Self(dir)
		}
	}
	impl Drop for TempDir {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.0);
		}
	}

	fn instance(plugin: &str, name: &str, children: Option<Vec<serde_json::Value>>) -> serde_json::Value {
		serde_json::json!({
			"action": { "name": name, "uuid": format!("{plugin}.{name}"), "plugin": plugin, "states": [] },
			"context": "Keypad.0.0", "states": [], "current_state": 0, "settings": { "x": 1 }, "children": children
		})
	}

	fn n3() -> DeviceShape {
		DeviceShape {
			name: "N3".into(),
			rows: 3,
			columns: 3,
			encoders: 3,
			..Default::default()
		}
	}

	fn write(path: PathBuf, bytes: &[u8]) {
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, bytes).unwrap();
	}

	/// A config dir with three profiles, one in a folder that shares a name with a profile.
	fn sample_config() -> TempDir {
		let dir = TempDir::new("src");
		let p = dir.0.join("profiles").join("n3-A");
		let home = serde_json::json!({
			"keys": [instance("com.guybnd.aideck.claude", "Session", None), null, instance("opendeck", "Multi", Some(vec![instance("com.x.vol", "Volume", None)]))],
			"sliders": [instance("com.guybnd.aideck.claude", "Steer", None)], "infobars": []
		});
		write(p.join("AI Dock.json"), home.to_string().as_bytes());
		write(p.join("Work.json"), br#"{"keys":[],"sliders":[]}"#);
		write(p.join("Work").join("Deep.json"), br#"{"keys":[],"sliders":[]}"#);
		write(p.join("Work.json.bak"), b"{}");
		write(dir.0.join("images/n3-A/AI Dock/Keypad.0.0/0.png"), b"png0");
		write(dir.0.join("images/n3-A/Work/Keypad.1.0/0-user.png"), b"work");
		write(dir.0.join("images/n3-A/Work/Deep/Encoder.0.0/0.png"), b"deep");
		dir
	}

	fn export(config: &Path) -> (Manifest, Vec<u8>) {
		let mut out = Cursor::new(vec![]);
		let names = |id: &str| (id == "com.guybnd.aideck.claude").then(|| "AI Dock Claude".to_owned());
		let manifest = write_layout(config, "n3-A", n3(), Some("AI Dock".into()), names, &mut out).unwrap();
		(manifest, out.into_inner())
	}

	#[test]
	fn ids_follow_the_editor_rule() {
		for ok in ["Default", "AI Dock", "Work/Deep", "a_b 2"] {
			assert!(valid_id(ok), "{ok}");
		}
		for bad in ["", "../x", "a/b/c", "a\\b", "C:x", ".", "a.b", "/x", "x/", " lead", "ü"] {
			assert!(!valid_id(bad), "{bad}");
		}
		assert!(is_context_segment("Keypad.0.0") && is_context_segment("Encoder.2.1"));
		assert!(!is_context_segment("Work") && !is_context_segment("..") && !is_context_segment("a.b.c"));
	}

	#[test]
	fn export_then_read_round_trips() {
		let src = sample_config();
		let (manifest, bytes) = export(&src.0);
		assert_eq!(manifest.profiles, vec!["AI Dock", "Work", "Work/Deep"]);
		assert_eq!(manifest.selected_profile.as_deref(), Some("AI Dock"));
		assert_eq!(
			manifest.plugins,
			vec![
				PluginUse {
					id: "com.guybnd.aideck.claude".into(),
					name: "AI Dock Claude".into(),
					actions: vec!["Session".into(), "Steer".into()]
				},
				PluginUse {
					id: "com.x.vol".into(),
					name: "com.x.vol".into(),
					actions: vec!["Volume".into()]
				},
			]
		);

		let archive = read_layout(Cursor::new(bytes)).unwrap();
		assert!(archive.skipped.is_empty(), "{:?}", archive.skipped);
		assert_eq!(archive.profiles.keys().collect::<Vec<_>>(), vec!["AI Dock", "Work", "Work/Deep"]);
		// The "Work" profile only takes its own images, not the "Work/Deep" folder profile's.
		assert_eq!(archive.images["Work"], vec![("Keypad.1.0/0-user.png".to_owned(), b"work".to_vec())]);
		assert_eq!(archive.images["Work/Deep"], vec![("Encoder.0.0/0.png".to_owned(), b"deep".to_vec())]);
		assert_eq!(archive.profiles["AI Dock"], fs::read(src.0.join("profiles/n3-A/AI Dock.json")).unwrap());
	}

	#[test]
	fn import_into_an_empty_deck_restores_files() {
		let src = sample_config();
		let (_, bytes) = export(&src.0);
		let archive = read_layout(Cursor::new(bytes)).unwrap();
		let dst = TempDir::new("dst");
		let preview = plan(&archive, "f".into(), &["Default".into()], |_| true, &n3());
		assert!(preview.same_controls);
		assert!(preview.profiles.iter().all(|p| !p.exists && p.keep_both_id == p.id));
		write_profiles(&dst.0, "n3-B", &archive, &targets(&preview, false)).unwrap();
		for id in ["AI Dock", "Work", "Work/Deep"] {
			assert_eq!(fs::read(id_path(&dst.0.join("profiles/n3-B"), &format!("{id}.json"))).unwrap(), archive.profiles[id]);
		}
		assert_eq!(fs::read(dst.0.join("images/n3-B/Work/Deep/Encoder.0.0/0.png")).unwrap(), b"deep");
		assert_eq!(fs::read(dst.0.join("images/n3-B/AI Dock/Keypad.0.0/0.png")).unwrap(), b"png0");
	}

	#[test]
	fn clashes_keep_both_or_replace() {
		let src = sample_config();
		let (_, bytes) = export(&src.0);
		let archive = read_layout(Cursor::new(bytes)).unwrap();
		let existing: Vec<String> = vec!["AI Dock".into(), "AI Dock imported".into(), "Work/Deep".into()];
		let preview = plan(&archive, "f".into(), &existing, |_| true, &n3());
		let by_id = |id: &str| preview.profiles.iter().find(|p| p.id == id).unwrap().clone();
		assert_eq!(
			by_id("AI Dock"),
			ProfilePlan {
				id: "AI Dock".into(),
				exists: true,
				keep_both_id: "AI Dock imported 2".into()
			}
		);
		assert_eq!(by_id("Work/Deep").keep_both_id, "Work/Deep imported");
		assert!(!by_id("Work").exists);
		assert!(targets(&preview, true).iter().all(|(a, b)| a == b));

		// Replacing clears the old profile's stale images but leaves the folder's profiles alone.
		let dst = TempDir::new("replace");
		write(dst.0.join("profiles/n3-B/Work.json"), b"old");
		write(dst.0.join("profiles/n3-B/Work.json.bak"), b"old");
		write(dst.0.join("images/n3-B/Work/Keypad.5.0/0.png"), b"stale");
		write(dst.0.join("images/n3-B/Work/Other/Keypad.0.0/0.png"), b"other");
		write_profiles(&dst.0, "n3-B", &archive, &[("Work".into(), "Work".into())]).unwrap();
		assert_eq!(fs::read(dst.0.join("profiles/n3-B/Work.json")).unwrap(), archive.profiles["Work"]);
		assert!(!dst.0.join("profiles/n3-B/Work.json.bak").exists());
		assert!(!dst.0.join("images/n3-B/Work/Keypad.5.0").exists());
		assert!(dst.0.join("images/n3-B/Work/Other/Keypad.0.0/0.png").exists());
		assert!(dst.0.join("images/n3-B/Work/Keypad.1.0/0-user.png").exists());
	}

	#[test]
	fn missing_plugins_and_shape_are_reported() {
		let src = sample_config();
		let (_, bytes) = export(&src.0);
		let archive = read_layout(Cursor::new(bytes)).unwrap();
		let other = DeviceShape {
			rows: 3,
			columns: 5,
			encoders: 0,
			..Default::default()
		};
		let preview = plan(&archive, "f".into(), &[], |id| id == "com.guybnd.aideck.claude", &other);
		assert!(!preview.same_controls);
		assert_eq!(
			preview.missing_plugins,
			vec![PluginUse {
				id: "com.x.vol".into(),
				name: "com.x.vol".into(),
				actions: vec!["Volume".into()]
			}]
		);
		assert_eq!(preview.selected_profile.as_deref(), Some("AI Dock"));
	}

	fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
		let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
		for (name, data) in entries {
			zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
			zip.write_all(data).unwrap();
		}
		zip.finish().unwrap().into_inner()
	}

	#[test]
	fn hostile_or_broken_files_are_refused() {
		let manifest = serde_json::to_vec(&Manifest {
			format: FORMAT.into(),
			version: VERSION,
			..Default::default()
		})
		.unwrap();
		let good = br#"{"keys":[]}"#.as_slice();

		let archive = read_layout(Cursor::new(zip_of(&[
			("layout.json", &manifest),
			("profiles/Ok.json", good),
			("profiles/../../evil.json", good),
			("profiles/a/b/c.json", good),
			("profiles/Bad.json", b"not json"),
			("images/Ok/Keypad.0.0/0.png", b"img"),
			("images/Ok/Keypad.0.0/../../x.png", b"x"),
			("images/../Keypad.0.0/0.png", b"x"),
			("images/Ok/Keypad.0.0/sub/0.png", b"x"),
			("images/Gone/Keypad.0.0/0.png", b"x"),
			("plugins/com.evil/run.exe", b"x"),
		])))
		.unwrap();
		assert_eq!(archive.profiles.keys().collect::<Vec<_>>(), vec!["Ok"]);
		assert_eq!(archive.images.keys().collect::<Vec<_>>(), vec!["Ok"]);
		assert_eq!(archive.images["Ok"].len(), 1);
		assert_eq!(archive.skipped.len(), 7);

		assert!(read_layout(Cursor::new(b"nope".to_vec())).is_err());
		assert!(read_layout(Cursor::new(zip_of(&[("profiles/Ok.json", good)]))).is_err(), "no manifest");
		let newer = serde_json::to_vec(&Manifest {
			format: FORMAT.into(),
			version: VERSION + 1,
			..Default::default()
		})
		.unwrap();
		assert!(read_layout(Cursor::new(zip_of(&[("layout.json", &newer), ("profiles/Ok.json", good)]))).is_err(), "newer format");
		let foreign = serde_json::to_vec(&Manifest {
			format: "other".into(),
			version: 1,
			..Default::default()
		})
		.unwrap();
		assert!(read_layout(Cursor::new(zip_of(&[("layout.json", &foreign), ("profiles/Ok.json", good)]))).is_err(), "other format");
		assert!(read_layout(Cursor::new(zip_of(&[("layout.json", &manifest)]))).is_err(), "no profiles");
		assert!(write_profiles(Path::new("."), "d", &archive, &[("Ok".into(), "../x".into())]).is_err());
	}

	#[test]
	fn export_needs_profiles_and_names_are_safe() {
		let empty = TempDir::new("empty");
		assert!(write_layout(&empty.0, "n3-A", n3(), None, |_| None, Cursor::new(vec![])).is_err());
		assert_eq!(sanitize_file_name("Mirabox N3 (6603:1003)"), "Mirabox N3 6603 1003");
		assert_eq!(unique_id("Work/Deep", &BTreeSet::new()), "Work/Deep imported");
	}
}
