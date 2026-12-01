//! fork: code specific to guybnd/OpenDeck (AI control deck). Kept out of upstream files so
//! upstream merges stay small; upstream files only call in here behind `// fork:` comments.

pub mod companion;
pub mod deck_home;
pub mod deck_menu;
pub mod feed;
pub mod inspector;
pub mod knob;
pub mod layout_share;
pub mod lockdown;
