//! The bus, form factor and jack type Windows records for an audio endpoint.

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_EnumeratorName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    IMMDeviceEnumerator, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor,
    PKEY_AudioEndpoint_JackSubType,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToString, PropVariantToUInt32,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::HSTRING;

/// Whatever cannot be read is `None`.
pub fn read(id: &str) -> (Option<String>, Option<u32>, Option<String>) {
    let Some(endpoint) = id.strip_prefix("wasapi:") else {
        return (None, None, None);
    };
    let _com = Com::enter();
    let Ok(store) = store(endpoint) else {
        return (None, None, None);
    };
    let bus = value(&store, &PKEY_Device_EnumeratorName, text);
    let jack = value(&store, &PKEY_AudioEndpoint_JackSubType, text);
    let form = value(&store, &PKEY_AudioEndpoint_FormFactor, |value| {
        // SAFETY: `value` is a live property value.
        unsafe { PropVariantToUInt32(value) }.ok()
    });
    (bus, form, jack)
}

fn text(value: &PROPVARIANT) -> Option<String> {
    let mut text = [0_u16; 64];
    // SAFETY: `value` is a live property value and `text` bounds the write.
    unsafe { PropVariantToString(value, &mut text) }.ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

fn store(endpoint: &str) -> windows::core::Result<IPropertyStore> {
    // SAFETY: COM is initialised on this thread, and the string outlives the call.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices
            .GetDevice(&HSTRING::from(endpoint))?
            .OpenPropertyStore(STGM_READ)
    }
}

fn value<T>(
    store: &IPropertyStore,
    key: &PROPERTYKEY,
    read: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    // SAFETY: the store and the key are valid for the call.
    let mut value = unsafe { store.GetValue(key) }.ok()?;
    let result = read(&value);
    // SAFETY: the value came from `GetValue` and is not used again.
    let _ = unsafe { PropVariantClear(&mut value) };
    result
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
