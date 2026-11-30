use std::fs;

#[path = "build/plugin_sync.rs"]
mod plugin_sync; // fork

fn main() {
	#[cfg(not(debug_assertions))]
	println!("cargo:rerun-if-changed=../plugins");
	if let Err(error) = || -> Result<(), std::io::Error> {
		for entry in fs::read_dir("../plugins")?.flatten() {
			// fork: build into a staging dir, then sync changed files into target/plugins.
			let out_dir = std::path::Path::new("target").join("plugins-build").join(entry.file_name());
			let final_dir = std::path::Path::new("target").join("plugins").join(entry.file_name());
			fs::create_dir_all(&out_dir)?;
			let mut command = std::process::Command::new("deno");
			// fork: `deno task tauri dev` drops `ProgramFiles(x86)` (not a plain identifier), which
			// plugin builds need to find Visual Studio Build Tools and the Windows SDK.
			if cfg!(windows)
				&& std::env::var_os("ProgramFiles(x86)").is_none()
				&& let Some(mut x86) = std::env::var_os("ProgramFiles")
			{
				x86.push(" (x86)");
				command.env("ProgramFiles(x86)", x86);
			}
			let status = command
				.args([
					"run",
					"--lock=target/deno.lock",
					"--allow-all",
					"build.ts",
					fs::canonicalize(&out_dir)?.to_string_lossy().as_ref(),
					&std::env::var("TARGET").unwrap(),
				])
				.current_dir(entry.path())
				.status()?;
			if !status.success() {
				panic!("Failed to build plugin {}: status code {}", entry.file_name().to_string_lossy(), status.code().unwrap());
			}
			// fork: a plugin whose build.ts skipped itself (push-to-talk without CMake, or
			// AIDECK_SKIP_WHISPER for release installers) removes its out dir: don't bundle it.
			if !out_dir.exists() {
				let _ = fs::remove_dir_all(&final_dir);
				continue;
			}
			plugin_sync::sync_dir(&out_dir, &final_dir)?;
		}

		Ok(())
	}() {
		#[cfg(debug_assertions)]
		eprintln!("Failed to build builtin plugins: {error}");
		#[cfg(not(debug_assertions))]
		panic!("Failed to build builtin plugins: {error}");
	}

	built::write_built_file().expect("failed to acquire build-time information");
	tauri_build::build();
}
