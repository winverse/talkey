//! System-wide microphone mute, like the Mic Drop menu bar app.
//!
//! Muting sets the CoreAudio input mute and turns the input volume to 0 on
//! every input device. Both are needed: on macOS 27 the mute property accepts
//! writes but keeps reading 0, while the volume change takes effect (checked
//! on 2026-11-01 with a USB microphone and the built-in microphone). Unmuting
//! restores the saved volume, or UNKNOWN_RESTORE_VOLUME when Talkey did not
//! mute that device itself (for example after a restart) or the saved volume
//! was 0. Unmuting never leaves a microphone silent.
//!
//! Saved volumes are keyed by device UID, not by AudioObjectID: macOS gives a
//! microphone a new ID when it reconnects (USB replug, KVM switch, sleep), and
//! brings it back at the 0 Talkey set. Keyed by ID, the re-mute on hotplug
//! saved that 0 as the original volume and unmuting restored 0 (2026-12-08).
//! A microphone unplugged while muted and plugged back after unmuting gets its
//! volume back from `restore_reconnected`. Devices with neither control (some
//! virtual devices) cannot be muted. Other platforms do not support this yet.

/// Whether this platform can mute the microphone system-wide.
pub const SUPPORTED: bool = cfg!(target_os = "macos");

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr};
    use std::sync::Mutex;

    type AudioObjectId = u32;
    type OsStatus = i32;

    #[repr(C)]
    struct PropertyAddress {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectHasProperty(id: AudioObjectId, address: *const PropertyAddress) -> u8;
        fn AudioObjectIsPropertySettable(
            id: AudioObjectId,
            address: *const PropertyAddress,
            settable: *mut u8,
        ) -> OsStatus;
        fn AudioObjectGetPropertyDataSize(
            id: AudioObjectId,
            address: *const PropertyAddress,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> OsStatus;
        fn AudioObjectGetPropertyData(
            id: AudioObjectId,
            address: *const PropertyAddress,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> OsStatus;
        fn AudioObjectSetPropertyData(
            id: AudioObjectId,
            address: *const PropertyAddress,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            data: *const c_void,
        ) -> OsStatus;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(
            string: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(object: *const c_void);
    }

    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    const fn code(name: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*name)
    }

    const SYSTEM_OBJECT: AudioObjectId = 1;
    const DEVICES: u32 = code(b"dev#");
    const DEFAULT_INPUT_DEVICE: u32 = code(b"dIn ");
    const DEVICE_UID: u32 = code(b"uid ");
    const STREAMS: u32 = code(b"stm#");
    const MUTE: u32 = code(b"mute");
    const VOLUME: u32 = code(b"volm");
    const SCOPE_GLOBAL: u32 = code(b"glob");
    const SCOPE_INPUT: u32 = code(b"inpt");
    const ELEMENT_MAIN: u32 = 0;
    /// Channel elements tried when a device has no main (master) control.
    const MAX_CHANNEL: u32 = 8;
    /// Input volume treated as "off".
    const SILENT_VOLUME: f32 = 0.001;
    /// Volume used on unmute when the volume before muting is unknown.
    const UNKNOWN_RESTORE_VOLUME: f32 = 0.75;

    /// Device UID (or `#<id>` when it has none) and volume element.
    type VolumeKey = (String, u32);

    /// Volumes saved by `set_muted(true)`, restored when unmuting.
    static SAVED_VOLUMES: Mutex<Option<HashMap<VolumeKey, f32>>> = Mutex::new(None);

    fn address(selector: u32, scope: u32, element: u32) -> PropertyAddress {
        PropertyAddress {
            selector,
            scope,
            element,
        }
    }

    fn has(id: AudioObjectId, address: &PropertyAddress) -> bool {
        unsafe { AudioObjectHasProperty(id, address) != 0 }
    }

    fn settable(id: AudioObjectId, address: &PropertyAddress) -> bool {
        let mut value = 0u8;
        has(id, address)
            && unsafe { AudioObjectIsPropertySettable(id, address, &mut value) } == 0
            && value != 0
    }

    fn get<T: Copy + Default>(id: AudioObjectId, address: &PropertyAddress) -> Option<T> {
        if !has(id, address) {
            return None;
        }
        let mut value = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                id,
                address,
                0,
                std::ptr::null(),
                &mut size,
                (&mut value as *mut T).cast(),
            )
        };
        (status == 0).then_some(value)
    }

    fn set<T: Copy>(id: AudioObjectId, address: &PropertyAddress, value: T) -> bool {
        let status = unsafe {
            AudioObjectSetPropertyData(
                id,
                address,
                0,
                std::ptr::null(),
                std::mem::size_of::<T>() as u32,
                (&value as *const T).cast(),
            )
        };
        status == 0
    }

    fn input_devices() -> Vec<AudioObjectId> {
        let devices_address = address(DEVICES, SCOPE_GLOBAL, ELEMENT_MAIN);
        let mut size = 0u32;
        if unsafe {
            AudioObjectGetPropertyDataSize(
                SYSTEM_OBJECT,
                &devices_address,
                0,
                std::ptr::null(),
                &mut size,
            )
        } != 0
        {
            return Vec::new();
        }
        let mut ids =
            vec![0 as AudioObjectId; size as usize / std::mem::size_of::<AudioObjectId>()];
        if unsafe {
            AudioObjectGetPropertyData(
                SYSTEM_OBJECT,
                &devices_address,
                0,
                std::ptr::null(),
                &mut size,
                ids.as_mut_ptr().cast(),
            )
        } != 0
        {
            return Vec::new();
        }
        ids.into_iter()
            .filter(|&id| {
                let streams = address(STREAMS, SCOPE_INPUT, ELEMENT_MAIN);
                let mut size = 0u32;
                let status = unsafe {
                    AudioObjectGetPropertyDataSize(id, &streams, 0, std::ptr::null(), &mut size)
                };
                status == 0 && size > 0
            })
            .collect()
    }

    /// The device's persistent UID, which stays the same when it reconnects.
    fn device_uid(id: AudioObjectId) -> Option<String> {
        // The property is a CFStringRef the caller must release.
        let uid = get::<usize>(id, &address(DEVICE_UID, SCOPE_GLOBAL, ELEMENT_MAIN))
            .filter(|&uid| uid != 0)? as *const c_void;
        let mut buffer = [0 as c_char; 512];
        let copied = unsafe {
            CFStringGetCString(
                uid,
                buffer.as_mut_ptr(),
                buffer.len() as isize,
                CF_STRING_ENCODING_UTF8,
            )
        } != 0;
        unsafe { CFRelease(uid) };
        copied.then(|| {
            unsafe { CStr::from_ptr(buffer.as_ptr()) }
                .to_string_lossy()
                .into_owned()
        })
    }

    fn device_key(id: AudioObjectId) -> String {
        device_uid(id).unwrap_or_else(|| format!("#{id}"))
    }

    /// Volume to set when unmuting, or `None` to leave the device alone.
    /// A saved 0 means Talkey saw the device already silent, which is how
    /// macOS brings back a microphone that reconnected while muted, so it is
    /// treated like an unknown volume instead of being restored.
    fn unmute_volume(saved: Option<f32>, current: Option<f32>) -> Option<f32> {
        match saved {
            Some(volume) if volume > SILENT_VOLUME => Some(volume),
            _ => current
                .is_some_and(|volume| volume <= SILENT_VOLUME)
                .then_some(UNKNOWN_RESTORE_VOLUME),
        }
    }

    /// Clears the mute and restores the volume of one device.
    fn unmute_device(id: AudioObjectId, key: &str, saved: &mut HashMap<VolumeKey, f32>) -> bool {
        let mut ok = false;
        // Every channel must be set, so no short-circuiting `any`.
        for element in control_elements(id, MUTE) {
            ok |= set(id, &address(MUTE, SCOPE_INPUT, element), 0u32);
        }
        for element in control_elements(id, VOLUME) {
            let volume_address = address(VOLUME, SCOPE_INPUT, element);
            let current = get::<f32>(id, &volume_address);
            if let Some(volume) = unmute_volume(saved.remove(&(key.to_string(), element)), current)
            {
                ok |= set(id, &volume_address, volume);
            }
        }
        ok
    }

    /// Elements that carry `selector` on the input side: the main element if
    /// it is settable, otherwise every settable channel.
    fn control_elements(id: AudioObjectId, selector: u32) -> Vec<u32> {
        if settable(id, &address(selector, SCOPE_INPUT, ELEMENT_MAIN)) {
            return vec![ELEMENT_MAIN];
        }
        (1..=MAX_CHANNEL)
            .filter(|&element| settable(id, &address(selector, SCOPE_INPUT, element)))
            .collect()
    }

    /// Mutes or unmutes every input device. Returns how many devices changed.
    pub fn set_muted(muted: bool) -> usize {
        let mut saved = SAVED_VOLUMES.lock().unwrap_or_else(|e| e.into_inner());
        let saved = saved.get_or_insert_with(HashMap::new);
        let mut changed = 0;
        for id in input_devices() {
            let key = device_key(id);
            if !muted {
                changed += usize::from(unmute_device(id, &key, saved));
                continue;
            }
            let mut ok = false;
            // Every channel must be set, so no short-circuiting `any`.
            for element in control_elements(id, MUTE) {
                ok |= set(id, &address(MUTE, SCOPE_INPUT, element), 1u32);
            }
            for element in control_elements(id, VOLUME) {
                let volume_address = address(VOLUME, SCOPE_INPUT, element);
                // Keep the first saved value: muting again (a device was
                // plugged in or reconnected while muted) must not overwrite
                // it with the 0 Talkey set.
                if let Some(volume) = get::<f32>(id, &volume_address) {
                    saved.entry((key.clone(), element)).or_insert(volume);
                }
                ok |= set(id, &volume_address, 0.0f32);
            }
            changed += usize::from(ok);
        }
        changed
    }

    /// Restores microphones that were unplugged while muted and came back
    /// after unmuting: macOS brings them back at the 0 Talkey set. Call only
    /// while unmuted. Returns how many devices changed.
    pub fn restore_reconnected() -> usize {
        let mut saved = SAVED_VOLUMES.lock().unwrap_or_else(|e| e.into_inner());
        let Some(saved) = saved.as_mut().filter(|saved| !saved.is_empty()) else {
            return 0;
        };
        let mut changed = 0;
        for id in input_devices() {
            let key = device_key(id);
            if saved.keys().any(|(uid, _)| *uid == key) {
                changed += usize::from(unmute_device(id, &key, saved));
            }
        }
        changed
    }

    /// Whether the default input device is muted or at volume 0.
    pub fn is_muted() -> bool {
        let Some(id) = get::<AudioObjectId>(
            SYSTEM_OBJECT,
            &address(DEFAULT_INPUT_DEVICE, SCOPE_GLOBAL, ELEMENT_MAIN),
        )
        .filter(|&id| id != 0) else {
            return false;
        };
        let muted = control_elements(id, MUTE).first().is_some_and(|&element| {
            get::<u32>(id, &address(MUTE, SCOPE_INPUT, element)) == Some(1)
        });
        let silent = control_elements(id, VOLUME)
            .first()
            .and_then(|&element| get::<f32>(id, &address(VOLUME, SCOPE_INPUT, element)))
            .is_some_and(|volume| volume <= SILENT_VOLUME);
        muted || silent
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn restores_saved_volume() {
            assert_eq!(unmute_volume(Some(0.6), Some(0.0)), Some(0.6));
        }

        #[test]
        fn saved_zero_from_reconnect_does_not_stay_silent() {
            // 2026-12-08: the fifine reconnected while muted, came back at 0,
            // and unmuting restored that 0.
            assert_eq!(
                unmute_volume(Some(0.0), Some(0.0)),
                Some(UNKNOWN_RESTORE_VOLUME)
            );
        }

        #[test]
        fn unknown_silent_device_gets_default_volume() {
            assert_eq!(unmute_volume(None, Some(0.0)), Some(UNKNOWN_RESTORE_VOLUME));
        }

        #[test]
        fn leaves_audible_device_alone_when_nothing_useful_was_saved() {
            assert_eq!(unmute_volume(None, Some(0.4)), None);
            assert_eq!(unmute_volume(Some(0.0), Some(0.4)), None);
            assert_eq!(unmute_volume(None, None), None);
        }

        /// Needs real audio hardware: `cargo test --lib -- --ignored real_input_devices`.
        #[test]
        #[ignore]
        fn real_input_devices_have_uids() {
            let devices = input_devices();
            assert!(!devices.is_empty());
            for id in devices {
                let uid = device_uid(id);
                println!("{id}: {uid:?}");
                assert!(uid.is_some_and(|uid| !uid.is_empty()));
            }
        }
    }
}

/// Mutes or unmutes the microphone system-wide. Returns how many input
/// devices changed (always 0 where unsupported).
pub fn set_muted(muted: bool) -> usize {
    #[cfg(target_os = "macos")]
    {
        macos::set_muted(muted)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = muted;
        0
    }
}

/// Restores the volume of microphones that were unplugged while muted and
/// plugged back in after unmuting. Returns how many devices changed.
pub fn restore_reconnected() -> usize {
    #[cfg(target_os = "macos")]
    {
        macos::restore_reconnected()
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}

/// Whether the system default microphone is muted.
pub fn is_muted() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::is_muted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}
