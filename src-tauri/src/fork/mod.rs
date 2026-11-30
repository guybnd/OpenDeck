//! fork: code specific to guybnd/OpenDeck (AI control deck). Kept out of upstream files so
//! upstream merges stay small; upstream files only call in here behind `// fork:` comments.

pub mod knob;
pub mod lockdown;
