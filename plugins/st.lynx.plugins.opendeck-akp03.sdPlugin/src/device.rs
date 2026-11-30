use std::time::Duration;

use data_url::DataUrl;
use image::load_from_memory_with_format;
use mirajazz::{device::Device, error::MirajazzError, state::DeviceStateUpdate};
use openaction::{OUTBOUND_EVENT_MANAGER, SetImageEvent};
use tokio_util::sync::CancellationToken;

use crate::{
    DEVICES, TOKENS,
    mappings::{COL_COUNT, CandidateDevice, ENCODER_COUNT, KEY_COUNT, Kind, ROW_COUNT},
};

/// Initializes a device and listens for events
pub async fn device_task(candidate: CandidateDevice, token: CancellationToken) {
    log::info!("Running device task for {:?}", candidate);

    // Wrap in a closure so we can use `?` operator
    let device = async || -> Result<Device, MirajazzError> {
        let device = connect(&candidate).await?;

        device.set_brightness(50).await?;
        device.clear_all_button_images().await?;
        device.flush().await?;

        Ok(device)
    }()
    .await;

    let device: Device = match device {
        Ok(device) => device,
        Err(err) => {
            handle_error(&candidate.id, err).await;

            log::error!(
                "Had error during device init, finishing device task: {:?}",
                candidate
            );

            return;
        }
    };

    log::info!("Registering device {}", candidate.id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound
            .register_device(
                candidate.id.clone(),
                candidate.kind.human_name(),
                ROW_COUNT as u8,
                COL_COUNT as u8,
                ENCODER_COUNT as u8,
                0,
            )
            .await
            .unwrap();
    }

    DEVICES.write().await.insert(candidate.id.clone(), device);

    tokio::select! {
        _ = device_events_task(&candidate) => {},
        _ = device_keep_alive_task(&candidate) => {},
        _ = crate::image_queue::writer_task(candidate.id.clone()) => {}, // fork
        _ = token.cancelled() => {}
    };

    log::info!("Shutting down device {:?}", candidate);
    crate::image_queue::forget(&candidate.id); // fork

    if let Some(device) = DEVICES.read().await.get(&candidate.id) {
        device.shutdown().await.ok();
    }

    log::info!("Device task finished for {:?}", candidate);

    // fork: an error (not an unplug: that removes the token) ended the task. The watcher only
    // reacts to plug events, so with the deck still plugged in nothing would reconnect it.
    let errored = TOKENS
        .read()
        .await
        .get(&candidate.id)
        .is_some_and(|t| t.is_cancelled());
    if errored {
        let tracker = crate::TRACKER.lock().await.clone();
        tracker.spawn(reconnect(candidate));
    }
}

/// fork: try the deck again a few seconds after an error dropped it.
fn reconnect(candidate: CandidateDevice) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let unplugged = !TOKENS
            .read()
            .await
            .get(&candidate.id)
            .is_some_and(|t| t.is_cancelled());
        if unplugged || DEVICES.read().await.contains_key(&candidate.id) {
            return;
        }
        log::info!("Reconnecting {} after an error", candidate.id);
        let token = CancellationToken::new();
        TOKENS
            .write()
            .await
            .insert(candidate.id.clone(), token.clone());
        device_task(candidate, token).await;
    })
}

/// Handles errors, returning true if should continue, returning false if an error is fatal
pub async fn handle_error(id: &String, err: MirajazzError) -> bool {
    log::error!("Device {} error: {}", id, err);

    // Some errors are not critical and can be ignored without sending disconnected event
    if matches!(err, MirajazzError::ImageError(_) | MirajazzError::BadData) {
        return true;
    }

    log::info!("Deregistering device {}", id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound.deregister_device(id.clone()).await.unwrap();
    }

    log::info!("Cancelling tasks for device {}", id);
    if let Some(token) = TOKENS.read().await.get(id) {
        token.cancel();
    }

    log::info!("Removing device {} from the list", id);
    DEVICES.write().await.remove(id);

    log::info!("Finished clean-up for {}", id);

    false
}

pub async fn connect(candidate: &CandidateDevice) -> Result<Device, MirajazzError> {
    let firmware_version = Device::read_firmware_version(&candidate.dev).await;

    let firmware_version = match firmware_version {
        Ok(fw) => fw,
        Err(e) => {
            log::error!("Failed to read firmware version from {}", &candidate.id);

            return Err(e);
        }
    };

    log::info!(
        "Connecting to {} with fw {:?}",
        &candidate.id,
        &firmware_version
    );

    let result = Device::connect(
        &candidate.dev,
        candidate.kind.protocol_version(),
        KEY_COUNT,
        ENCODER_COUNT,
    )
    .await;

    match result {
        Ok(device) => Ok(device),
        Err(e) => {
            log::error!("Error while connecting to device: {e}");

            Err(e)
        }
    }
}

/// Handles events from device to OpenDeck
async fn device_events_task(candidate: &CandidateDevice) -> Result<(), MirajazzError> {
    log::info!("Connecting to {} for incoming events", candidate.id);

    let devices_lock = DEVICES.read().await;
    let reader = match devices_lock.get(&candidate.id) {
        Some(device) => device.get_reader(crate::inputs::process_input),
        None => return Ok(()),
    };
    drop(devices_lock);

    log::info!("Connected to {} for incoming events", candidate.id);

    log::info!("Reader is ready for {}", candidate.id);

    // fork: read on a long-lived thread of its own. HID reads are overlapped I/O, which Windows
    // cancels when the thread that started them exits. mirajazz converts images inside
    // `block_in_place`, which retires that tokio worker to the blocking pool, where it exits
    // after 10 s idle: a read started on it then failed with "I/O operation has been aborted
    // because of either a thread exit", and the deck dropped off.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let thread_reader = reader.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("hid-read-{}", candidate.id))
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                loop {
                    log::debug!("Reading updates...");
                    if tx.send(thread_reader.read(None).await).is_err() {
                        break; // device task gone
                    }
                }
            });
        });
    if let Err(error) = spawned {
        log::error!("can't start the reader thread: {error}");
        return Ok(());
    }

    loop {
        let Some(read) = rx.recv().await else {
            break;
        };
        let updates = match read {
            Ok(updates) => updates,
            Err(e) => {
                if !handle_error(&candidate.id, e).await {
                    break;
                }

                continue;
            }
        };

        for update in updates {
            log::info!("New update: {:#?}", update);

            let id = candidate.id.clone();

            if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
                match update {
                    DeviceStateUpdate::ButtonDown(key) => outbound.key_down(id, key).await.unwrap(),
                    DeviceStateUpdate::ButtonUp(key) => outbound.key_up(id, key).await.unwrap(),
                    DeviceStateUpdate::EncoderDown(encoder) => {
                        outbound.encoder_down(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderUp(encoder) => {
                        outbound.encoder_up(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderTwist(encoder, val) => {
                        outbound
                            .encoder_change(id, encoder, val as i16)
                            .await
                            .unwrap();
                    }
                }
            }
        }
    }

    Ok(())
}

pub async fn device_keep_alive_task(candidate: &CandidateDevice) -> Result<(), MirajazzError> {
    log::info!("Starting keep alive task for {}", candidate.id);

    loop {
        log::debug!("Sending keep alive request");

        let devices_lock = DEVICES.read().await;
        match devices_lock.get(&candidate.id) {
            Some(device) => {
                let _write = crate::image_queue::WRITE.lock().await; // fork
                device.keep_alive().await?
            }
            None => return Ok(()),
        };
        drop(devices_lock);

        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

/// Handles different combinations of "set image" event, including clearing the specific buttons and whole device
pub async fn handle_set_image(device: &Device, evt: SetImageEvent) -> Result<(), MirajazzError> {
    match (evt.position, evt.image) {
        (Some(position), Some(image)) => {
            log::info!("Setting image for button {}", position);

            // OpenDeck sends image as a data url, so parse it using a library
            let url = DataUrl::process(image.as_str()).unwrap(); // Isn't expected to fail, so unwrap it is
            let (body, _fragment) = url.decode_to_vec().unwrap(); // Same here

            // Allow only image/jpeg mime for now
            if url.mime_type().subtype != "jpeg" {
                log::error!("Incorrect mime type: {}", url.mime_type());

                return Ok(()); // Not a fatal error, enough to just log it
            }

            let image = load_from_memory_with_format(body.as_slice(), image::ImageFormat::Jpeg)?;

            device
                .set_button_image(
                    position,
                    Kind::from_vid_pid(device.vid, device.pid)
                        .unwrap()
                        .image_format(),
                    image,
                )
                .await?;
            device.flush().await?;
        }
        (Some(position), None) => {
            device.clear_button_image(position).await?;
            device.flush().await?;
        }
        (None, None) => {
            device.clear_all_button_images().await?;
            device.flush().await?;
        }
        _ => {}
    }

    Ok(())
}
