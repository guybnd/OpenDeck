// fork: keep `target/plugins` stable between builds. tauri-build bundles it as a resource, so
// cargo marks the opendeck crate dirty whenever any file in it gets a new mtime. Plugins build
// into a staging dir and only files whose bytes changed are copied over (stale ones removed),
// so a no-change rebuild leaves it untouched and `tauri dev` finds the app already built.

use std::fs;
use std::io;
use std::path::Path;

/// Make `dst` match `src`, writing only files whose contents differ.
pub fn sync_dir(src: &Path, dst: &Path) -> io::Result<()> {
	fs::create_dir_all(dst)?;
	for entry in fs::read_dir(dst)?.flatten() {
		let from = src.join(entry.file_name());
		let stale = match (entry.file_type()?.is_dir(), fs::metadata(&from)) {
			(_, Err(_)) => true,
			(is_dir, Ok(meta)) => is_dir != meta.is_dir(),
		};
		if stale {
			if entry.file_type()?.is_dir() {
				fs::remove_dir_all(entry.path())?;
			} else {
				fs::remove_file(entry.path())?;
			}
		}
	}
	for entry in fs::read_dir(src)?.flatten() {
		let to = dst.join(entry.file_name());
		if entry.file_type()?.is_dir() {
			sync_dir(&entry.path(), &to)?;
		} else {
			let same = fs::metadata(&to).is_ok_and(|m| m.len() == entry.metadata().map(|e| e.len()).unwrap_or(u64::MAX)) && fs::read(&to)? == fs::read(entry.path())?;
			if !same {
				fs::copy(entry.path(), &to)?;
			}
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn copies_changes_only_and_drops_stale_files() {
		let root = std::env::temp_dir().join(format!("plugin_sync_test_{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		let (src, dst) = (root.join("src"), root.join("dst"));
		fs::create_dir_all(src.join("bin")).unwrap();
		fs::write(src.join("manifest.json"), "a").unwrap();
		fs::write(src.join("bin/x.exe"), "1").unwrap();
		sync_dir(&src, &dst).unwrap();
		assert_eq!(fs::read_to_string(dst.join("bin/x.exe")).unwrap(), "1");

		let before = fs::metadata(dst.join("manifest.json")).unwrap().modified().unwrap();
		std::thread::sleep(std::time::Duration::from_millis(20));
		fs::write(src.join("bin/x.exe"), "2").unwrap();
		fs::write(dst.join("old.txt"), "stale").unwrap();
		sync_dir(&src, &dst).unwrap();
		assert_eq!(fs::read_to_string(dst.join("bin/x.exe")).unwrap(), "2");
		assert!(!dst.join("old.txt").exists());
		assert_eq!(fs::metadata(dst.join("manifest.json")).unwrap().modified().unwrap(), before, "unchanged file untouched");
		fs::remove_dir_all(&root).unwrap();
	}
}
