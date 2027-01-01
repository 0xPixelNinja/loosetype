//! Which microphone to record from.

use loosetype_contracts::{Device, DeviceId, ErrorCode, Result};

/// Names of inputs that carry something other than a person in the room.
const VIRTUAL: [&str; 17] = [
    "virtual",
    "loopback",
    "vb-audio",
    "vb-cable",
    "cable output",
    "voicemeeter",
    "blackhole",
    "soundflower",
    "stereo mix",
    "what u hear",
    "zoomaudio",
    "microsoft teams audio",
    "screen capture",
    "steam streaming",
    "nvidia broadcast",
    "krisp",
    "sonar",
];

/// The chosen microphone, or else the default. On its own it never takes a virtual
/// device that is not the default, and the built-in microphone under a closed lid only
/// when there is no other.
/// A Bluetooth default gives way to a built-in microphone, because opening a headset's
/// microphone lowers its sound quality.
pub fn pick<'a>(
    devices: &'a [Device],
    chosen: Option<&DeviceId>,
    lid_closed: impl FnOnce() -> bool,
) -> Result<&'a Device> {
    let device = match chosen {
        Some(id) => devices.iter().find(|d| d.id == *id),
        None => {
            let shut = devices.iter().any(|d| d.is_built_in) && lid_closed();
            let usable = |d: &&Device| !(shut && d.is_built_in) && (d.is_default || !is_virtual(d));
            let default = devices
                .iter()
                .find(|d| d.is_default && usable(d))
                .or_else(|| devices.iter().filter(usable).min_by_key(|d| d.is_bluetooth))
                .or_else(|| devices.iter().find(|d| d.is_built_in));
            default
                .filter(|d| d.is_bluetooth)
                .and_then(|_| {
                    devices
                        .iter()
                        .filter(usable)
                        .find(|d| d.is_built_in && !d.is_bluetooth && !is_virtual(d))
                })
                .or(default)
        }
    };
    device.ok_or_else(|| ErrorCode::MicrophoneMissing.into())
}

fn is_virtual(device: &Device) -> bool {
    let name = device.name.expose().to_lowercase();
    VIRTUAL.iter().any(|mark| name.contains(mark))
}

#[cfg(test)]
mod tests {
    use loosetype_contracts::Private;

    use super::*;

    fn device(name: &str, is_default: bool, is_bluetooth: bool, is_built_in: bool) -> Device {
        Device {
            id: name.into(),
            name: Private::new(name.to_owned()),
            is_default,
            is_bluetooth,
            is_built_in,
        }
    }

    fn picked(devices: &[Device], lid_closed: bool) -> Option<String> {
        pick(devices, None, || lid_closed)
            .ok()
            .map(|d| d.id.0.clone())
    }

    #[test]
    fn takes_a_virtual_device_only_if_it_is_the_default() {
        let cable = "CABLE Output (VB-Audio Virtual Cable)";
        let devices = [
            device(cable, false, false, false),
            device("USB", false, false, false),
        ];
        assert_eq!(picked(&devices, false).as_deref(), Some("USB"));
        assert_eq!(picked(&devices[..1], false), None);
        let chosen_by_the_user = [device(cable, true, false, false)];
        assert_eq!(picked(&chosen_by_the_user, false).as_deref(), Some(cable));
    }

    #[test]
    fn takes_the_built_in_microphone_under_a_closed_lid_only_if_it_is_the_last() {
        let headset = device("Headset", true, true, false);
        let built_in = device("Built-in", false, false, true);
        let devices = [headset, built_in.clone()];
        assert_eq!(picked(&devices, false).as_deref(), Some("Built-in"));
        assert_eq!(picked(&devices, true).as_deref(), Some("Headset"));

        let default_built_in = Device {
            is_default: true,
            ..built_in
        };
        let with_usb = [default_built_in.clone(), device("USB", false, false, false)];
        assert_eq!(picked(&with_usb, true).as_deref(), Some("USB"));
        assert_eq!(
            picked(&[default_built_in], true).as_deref(),
            Some("Built-in")
        );
    }
}
