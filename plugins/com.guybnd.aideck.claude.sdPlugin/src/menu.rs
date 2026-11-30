//! "Needs you" menu page: the Who Needs Me key switches the deck to the "AI Dock Menu" profile
//! (OpenDeck builds it on first use: session keys, Back / Previous / Next on the bottom row, knobs
//! page through), and Back or picking a session switches back. Pure helpers here.

pub const PROFILE: &str = "AI Dock Menu";

/// The profile an instance lives in, from its context `device.profile.controller.position.index`.
pub fn profile_of(instance_id: &str, device_id: &str) -> Option<String> {
	let rest = instance_id.strip_prefix(device_id)?.strip_prefix('.')?;
	let mut parts = rest.rsplitn(4, '.');
	let (_index, _position, _controller) = (parts.next()?, parts.next()?, parts.next()?);
	parts.next().map(str::to_owned)
}

/// Number of pages for `items` shown `per_page` at a time (at least 1).
pub fn pages(items: usize, per_page: usize) -> usize {
	if per_page == 0 {
		1
	} else {
		items.div_ceil(per_page).max(1)
	}
}

/// "2/3", or None when everything fits on one page.
pub fn page_label(page: usize, pages: usize) -> Option<String> {
	(pages > 1).then(|| format!("{}/{pages}", page + 1))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_profile_from_context() {
		assert_eq!(
			profile_of("n3-ABC.Default.Keypad.4.0", "n3-ABC").as_deref(),
			Some("Default")
		);
		assert_eq!(
			profile_of("n3-ABC.work.v2.Encoder.0.0", "n3-ABC").as_deref(),
			Some("work.v2"),
			"dots in profile names"
		);
		assert_eq!(
			profile_of("n3-ABC.AI Dock Menu.Keypad.0.0", "n3-ABC").as_deref(),
			Some(PROFILE)
		);
		assert_eq!(profile_of("other.Default.Keypad.4.0", "n3-ABC"), None);
		assert_eq!(profile_of("n3-ABC.Keypad.4", "n3-ABC"), None);
	}

	#[test]
	fn paging() {
		assert_eq!(pages(0, 6), 1);
		assert_eq!(pages(6, 6), 1);
		assert_eq!(pages(7, 6), 2);
		assert_eq!(pages(3, 0), 1);
		assert_eq!(page_label(0, 1), None);
		assert_eq!(page_label(1, 3).as_deref(), Some("2/3"));
	}
}
