//! fork: "locked down" defaults. No network calls unless the user opts in:
//! update check, statistics and the remote plugin catalogue all start off.

use crate::store::Settings;

/// Bump when a new lockdown step must be applied once to existing configs.
pub const LOCKDOWN_VERSION: u32 = 1;

/// Update check asks this fork's releases, never upstream's (whose build would replace the fork).
pub const RELEASES_URL: &str = "https://api.github.com/repos/guybnd/OpenDeck/releases/latest";

/// Turns network features off once in configs written before the lockdown (e.g. by upstream
/// OpenDeck, which shares the config dir). Later opt-ins by the user are kept.
/// Returns true if settings changed and should be saved.
pub fn apply(settings: &mut Settings) -> bool {
	if settings.fork_lockdown >= LOCKDOWN_VERSION {
		return false;
	}
	settings.updatecheck = false;
	settings.statistics = false;
	settings.remotecatalogue = false;
	settings.fork_lockdown = LOCKDOWN_VERSION;
	true
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn defaults_make_no_network_calls() {
		let s = Settings::default();
		assert!(!s.updatecheck);
		assert!(!s.statistics);
		assert!(!s.remotecatalogue);
	}

	#[test]
	fn upstream_config_gets_locked_down_once() {
		// Settings file as written by upstream OpenDeck: no fork fields, network features on.
		let mut s: Settings = serde_json::from_str(r#"{"version":"2.14.3","updatecheck":true,"statistics":true,"brightness":70}"#).unwrap();
		assert_eq!(s.fork_lockdown, 0);
		assert!(apply(&mut s));
		assert!(!s.updatecheck && !s.statistics && !s.remotecatalogue);
		assert_eq!(s.brightness, 70, "unrelated settings untouched");
		assert_eq!(s.fork_lockdown, LOCKDOWN_VERSION);
	}

	#[test]
	fn user_opt_in_survives_restart() {
		let mut s = Settings::default();
		apply(&mut s);
		s.updatecheck = true;
		s.remotecatalogue = true;
		let mut reloaded: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
		assert!(!apply(&mut reloaded));
		assert!(reloaded.updatecheck && reloaded.remotecatalogue);
	}

	#[test]
	fn update_check_targets_fork() {
		assert!(RELEASES_URL.contains("/repos/guybnd/OpenDeck/"));
	}
}
