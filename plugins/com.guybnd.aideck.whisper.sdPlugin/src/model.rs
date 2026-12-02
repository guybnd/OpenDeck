//! Whisper model files: which ones we offer, where they live, and an explicit, hash-checked
//! download. Nothing is downloaded unless the user presses Download.

use std::io::Write as _;
use std::path::PathBuf;

use sha1::{Digest as _, Sha1};

pub struct Model {
	pub id: &'static str,
	pub label: &'static str,
	/// SHA-1 from whisper.cpp's models/README.md.
	pub sha1: &'static str,
	pub mb: u32,
	/// Language passed to Whisper. "auto" lets multilingual models detect it.
	pub language: &'static str,
}

pub const MODELS: &[Model] = &[
	Model {
		id: "base.en",
		label: "Base, English (142 MB, fastest, less accurate)",
		sha1: "137c40403d78fd54d454da0f9bd998f78703390c",
		mb: 142,
		language: "en",
	},
	Model {
		id: "small.en",
		label: "Small, English (466 MB, best on CPU)",
		sha1: "db8a495a91d927739e50b3fc1cc4c6b8f6c2d022",
		mb: 466,
		language: "en",
	},
	Model {
		id: "large-v3-turbo-q5_0",
		label: "Large v3 Turbo (547 MB, most accurate; fast on GPU, slow on CPU)",
		sha1: "e050f7970618a659205450ad97eb95a18d69c9ee",
		mb: 547,
		language: "en",
	},
	Model {
		id: "large-v3-turbo",
		label: "Large v3 Turbo, full precision (1.6 GB, what Field notes uses; GPU)",
		sha1: "4af2b29d7ec73d781377bfd1758ca957a807e941",
		mb: 1624,
		language: "en",
	},
	Model {
		id: "base",
		label: "Base, any language (142 MB)",
		sha1: "465707469ff3a37a2b9b8d8f89f2f99de7299dac",
		mb: 142,
		language: "auto",
	},
];

/// GPU builds: full-precision Large v3 Turbo (Field notes' model): fewest errors on Guy's real
/// clips (10 vs small.en's 12 over 84 words), ~1 s with the model kept loaded. CPU builds:
/// small.en (Turbo takes 12+ s on his CPU).
pub const DEFAULT: &str = if GPU { "large-v3-turbo" } else { "small.en" };

/// Built with CUDA (see build.ts).
pub const GPU: bool = cfg!(feature = "cuda");

pub fn find(id: &str) -> &'static Model {
	MODELS
		.iter()
		.find(|m| m.id == id)
		.or_else(|| MODELS.iter().find(|m| m.id == DEFAULT))
		.unwrap_or(&MODELS[0])
}

/// `%LOCALAPPDATA%\aideck\whisper` (or `~/.local/share/aideck/whisper`).
pub fn dir() -> PathBuf {
	let base = std::env::var_os("LOCALAPPDATA")
		.map(PathBuf::from)
		.or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
		.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
		.unwrap_or_else(std::env::temp_dir);
	base.join("aideck").join("whisper")
}

#[path = "../../../plugins-shared/appdata.rs"]
mod appdata;

fn file_name(model: &Model) -> String {
	format!("ggml-{}.bin", model.id)
}

/// Where `model` is: the real folder, or the copy the Claude app's MSIX sandbox kept (models
/// downloaded from a Claude Code session land there; see plugins-shared/appdata.rs). Not
/// downloaded: the real folder (where a download goes).
pub fn path(model: &Model) -> PathBuf {
	let own = dir().join(file_name(model));
	if own.exists() {
		return own;
	}
	appdata::existing(
		&PathBuf::from("aideck")
			.join("whisper")
			.join(file_name(model)),
	)
	.unwrap_or(own)
}

/// Where a download of `model` is saved.
pub fn download_path(model: &Model) -> PathBuf {
	dir().join(file_name(model))
}

/// The newest copy of a settings file in the whisper folder (real or sandboxed).
pub fn shared_file(name: &str) -> PathBuf {
	appdata::newest(&PathBuf::from("aideck").join("whisper").join(name))
		.unwrap_or_else(|| dir().join(name))
}

pub fn url(model: &Model) -> String {
	format!(
		"https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{}.bin",
		model.id
	)
}

pub fn hex(bytes: &[u8]) -> String {
	bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Copy `reader` to `dest`, checking SHA-1. Writes to `<dest>.part` and renames only on success.
pub fn save_verified(
	mut reader: impl std::io::Read,
	dest: &std::path::Path,
	sha1: &str,
	total: Option<u64>,
	progress: &dyn Fn(u64, Option<u64>),
) -> anyhow::Result<()> {
	if let Some(d) = dest.parent() {
		std::fs::create_dir_all(d)?;
	}
	let part = dest.with_extension("bin.part");
	let mut file = std::fs::File::create(&part)?;
	let mut hasher = Sha1::new();
	let mut buf = vec![0u8; 1 << 16];
	let mut done = 0u64;
	loop {
		let n = reader.read(&mut buf)?;
		if n == 0 {
			break;
		}
		hasher.update(&buf[..n]);
		file.write_all(&buf[..n])?;
		done += n as u64;
		progress(done, total);
	}
	file.flush()?;
	drop(file);
	let got = hex(&hasher.finalize());
	if got != sha1 {
		let _ = std::fs::remove_file(&part);
		anyhow::bail!("download check failed (sha1 {got}, expected {sha1}); file discarded");
	}
	std::fs::rename(&part, dest)?;
	Ok(())
}

pub fn download(model: &Model, progress: &dyn Fn(u64, Option<u64>)) -> anyhow::Result<()> {
	let response = ureq::get(&url(model)).call()?;
	let total = response
		.headers()
		.get("content-length")
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.parse().ok());
	let reader = response.into_body().into_reader();
	save_verified(reader, &download_path(model), model.sha1, total, progress)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tmp(name: &str) -> PathBuf {
		std::env::temp_dir()
			.join(format!("aideck-model-test-{name}-{}", std::process::id()))
			.join("ggml-x.bin")
	}

	#[test]
	fn verified_save_accepts_matching_hash() {
		let dest = tmp("ok");
		// sha1("hello")
		save_verified(
			&b"hello"[..],
			&dest,
			"aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d",
			Some(5),
			&|_, _| {},
		)
		.unwrap();
		assert_eq!(std::fs::read(&dest).unwrap(), b"hello");
		let _ = std::fs::remove_dir_all(dest.parent().unwrap());
	}

	#[test]
	fn verified_save_rejects_bad_hash_and_leaves_nothing() {
		let dest = tmp("bad");
		assert!(
			save_verified(
				&b"evil"[..],
				&dest,
				"aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d",
				None,
				&|_, _| {}
			)
			.is_err()
		);
		assert!(!dest.exists());
		assert!(!dest.with_extension("bin.part").exists());
		let _ = std::fs::remove_dir_all(dest.parent().unwrap());
	}

	#[test]
	fn model_table_is_sane() {
		assert_eq!(find("nope").id, DEFAULT);
		assert_eq!(find("small.en").language, "en");
		for m in MODELS {
			assert_eq!(m.sha1.len(), 40);
			assert!(url(m).ends_with(&format!("ggml-{}.bin", m.id)));
		}
	}
}
