//! The bus Windows records for the default output, and its name where the bus does not say.

use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToString};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

pub fn is_bluetooth() -> Option<bool> {
    let _com = Com::enter();
    let store = default_output().ok()?;
    let bus = text(&store, &PKEY_Device_EnumeratorName);
    let name = text(&store, &PKEY_Device_FriendlyName);
    on_bus(bus.as_deref(), name.as_deref())
}

fn on_bus(bus: Option<&str>, name: Option<&str>) -> Option<bool> {
    match bus.map(str::to_uppercase).as_deref() {
        Some(bus) if bus.starts_with("BTH") => Some(true),
        Some("USB") => Some(false),
        // Some sound chips carry Bluetooth audio themselves. Windows does not
        // translate the adapter's name.
        _ => {
            let name = name?.to_lowercase();
            Some(
                ["hands-free", "ag audio", "bluetooth"]
                    .iter()
                    .any(|mark| name.contains(mark)),
            )
        }
    }
}

fn default_output() -> windows::core::Result<IPropertyStore> {
    // SAFETY: COM is initialised on this thread.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices
            .GetDefaultAudioEndpoint(eRender, eConsole)?
            .OpenPropertyStore(STGM_READ)
    }
}

fn text(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: the store and the key are valid for the call.
    let mut value = unsafe { store.GetValue(key) }.ok()?;
    let mut text = [0_u16; 256];
    // SAFETY: `value` is a live property value and `text` bounds the write.
    let read = unsafe { PropVariantToString(&value, &mut text) };
    // SAFETY: the value came from `GetValue` and is not used again.
    let _ = unsafe { PropVariantClear(&mut value) };
    read.ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

/// COM for as long as this lives. A thread that already has it keeps its own kind.
struct Com(bool);

impl Com {
    fn enter() -> Self {
        // SAFETY: balanced by `drop` when it succeeds.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: `enter` initialised it on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bus_answers_first_and_then_the_name() {
        let cases = [
            ("BTHENUM", "Speakers", Some(true)),
            ("BTHHFENUM", "Headset", Some(true)),
            ("USB", "Bluetooth Dongle Speakers", Some(false)),
            ("INTELAUDIO", "Headphones (Bluetooth)", Some(true)),
            ("HDAUDIO", "Speakers (Realtek(R) Audio)", Some(false)),
        ];
        for (bus, name, expected) in cases {
            assert_eq!(on_bus(Some(bus), Some(name)), expected, "{bus} {name}");
        }
        assert_eq!(on_bus(None, None), None);
    }

    #[test]
    fn asking_the_system_and_playing_never_fail_the_caller() {
        // With or without a sound device.
        let _ = is_bluetooth();
        let sounds = crate::SystemSounds::new();
        loosetype_contracts::Sounds::play(&sounds, loosetype_contracts::Cue::Started);
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
}
