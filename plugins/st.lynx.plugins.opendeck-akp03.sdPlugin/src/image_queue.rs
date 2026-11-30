//! fork: key images are written to the deck from a per-device writer task, not from the
//! OpenDeck event handler.
//!
//! openaction holds its outbound lock while a `setImage` handler runs, and the input loop needs
//! that same lock to forward key presses and knob turns. Writing the image inline (JPEG decode,
//! USB write, flush) made every press and knob tick wait behind queued image writes: deck lag
//! and knob ticks that seemed to "stick". Now the handler only queues the image and returns.
//! The queue keeps the newest image per key, so a burst of redraws costs one write per key.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

use openaction::SetImageEvent;
use tokio::sync::Notify;

use crate::{
    DEVICES,
    device::{handle_error, handle_set_image},
};

static QUEUES: LazyLock<Mutex<HashMap<String, Vec<SetImageEvent>>>> =
    LazyLock::new(Default::default);
/// One USB write sequence at a time per process: an image is several HID reports, and a
/// keep-alive landing in the middle of one could confuse the deck's firmware.
pub static WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static WAKE: LazyLock<Mutex<HashMap<String, Arc<Notify>>>> = LazyLock::new(Default::default);

fn wake(device: &str) -> Arc<Notify> {
    WAKE.lock()
        .unwrap()
        .entry(device.to_owned())
        .or_default()
        .clone()
}

/// Add `evt` to `queue`, dropping what it makes obsolete.
fn coalesce(queue: &mut Vec<SetImageEvent>, evt: SetImageEvent) {
    match evt.position {
        Some(position) => queue.retain(|e| e.position != Some(position)),
        // Clear-all: nothing queued before it matters.
        None => queue.clear(),
    }
    queue.push(evt);
}

/// Keys 0-5 have screens; 6-8 (the bottom row) are plain buttons on every device this plugin
/// supports, so an image for them is a USB write that shows nothing.
const SCREEN_KEYS: u8 = 6;

/// Queue an image for the device's writer task. Returns at once.
pub fn push(evt: SetImageEvent) {
    if evt.position.is_some_and(|p| p >= SCREEN_KEYS) {
        return;
    }
    let device = evt.device.clone();
    coalesce(
        QUEUES.lock().unwrap().entry(device.clone()).or_default(),
        evt,
    );
    wake(&device).notify_one();
}

/// Writes queued images to the device until it goes away.
pub async fn writer_task(device_id: String) {
    let notify = wake(&device_id);
    loop {
        notify.notified().await;
        let batch = std::mem::take(QUEUES.lock().unwrap().entry(device_id.clone()).or_default());
        for evt in batch {
            let result = {
                let _write = WRITE.lock().await;
                let devices = DEVICES.read().await;
                let Some(device) = devices.get(&device_id) else {
                    return;
                };
                handle_set_image(device, evt).await
            };
            if let Err(err) = result
                && !handle_error(&device_id, err).await
            {
                return;
            }
        }
    }
}

/// Forget a device's queue (it disconnected).
pub fn forget(device_id: &str) {
    QUEUES.lock().unwrap().remove(device_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evt(position: Option<u8>, image: &str) -> SetImageEvent {
        SetImageEvent {
            device: "n3-x".into(),
            controller: Some("Keypad".into()),
            position,
            image: Some(image.into()),
        }
    }

    #[test]
    fn keeps_newest_per_key() {
        let mut q = vec![];
        coalesce(&mut q, evt(Some(1), "a"));
        coalesce(&mut q, evt(Some(2), "b"));
        coalesce(&mut q, evt(Some(1), "c"));
        let got: Vec<_> = q
            .iter()
            .map(|e| (e.position, e.image.clone().unwrap()))
            .collect();
        assert_eq!(got, vec![(Some(2), "b".into()), (Some(1), "c".into())]);
        coalesce(&mut q, evt(None, "clear"));
        coalesce(&mut q, evt(Some(3), "d"));
        let got: Vec<_> = q.iter().map(|e| e.position).collect();
        assert_eq!(got, vec![None, Some(3)]);
    }
}
