use rodio::{
    Decoder, Player,
    cpal::{
        self,
        traits::{DeviceTrait, HostTrait},
    },
    stream::DeviceSinkBuilder,
};
use std::{fs::File, path::Path};

pub fn devices() -> Result<Vec<(String, String)>, String> {
    let host = cpal::default_host();
    Ok(host
        .output_devices()
        .map_err(|error| error.to_string())?
        .filter_map(|device| {
            Some((
                device.id().ok()?.to_string(),
                device.description().ok()?.name().to_owned(),
            ))
        })
        .collect())
}

pub fn default_device() -> Option<String> {
    cpal::default_host()
        .default_output_device()?
        .id()
        .ok()
        .map(|id| id.to_string())
}

pub fn run_player(path: &Path, id: &str) -> Result<(), String> {
    let host = cpal::default_host();
    let device = host
        .output_devices()
        .map_err(|error| error.to_string())?
        .find(|device| {
            device
                .id()
                .is_ok_and(|device_id| device_id.to_string() == id)
        })
        .ok_or("The selected Windows audio output is unavailable.")?;
    let sink = DeviceSinkBuilder::from_device(device)
        .map_err(|error| error.to_string())?
        .open_stream()
        .map_err(|error| error.to_string())?;
    let player = Player::connect_new(sink.mixer());
    let file = File::open(path).map_err(|error| error.to_string())?;
    player.append(Decoder::try_from(file).map_err(|error| error.to_string())?);
    player.sleep_until_end();
    Ok(())
}
