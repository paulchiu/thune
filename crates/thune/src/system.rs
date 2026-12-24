//! Questions for macOS about what else is going on.

use std::{any::Any, ffi::c_void, mem::size_of, ptr};

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectPropertySelector,
    kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, kAudioProcessPropertyIsRunningInput,
};

use crate::{
    app::{Mac, OnKey},
    listener::{self, Deaf, Listener},
};

/// The Mac this is running on.
pub struct ThisMac;

impl Mac for ThisMac {
    fn may_listen(&self) -> bool {
        listener::is_allowed()
    }

    fn listen(&self, on_key: OnKey) -> Result<Box<dyn Any>, Deaf> {
        Ok(Box::new(Listener::start(on_key)?))
    }

    /// Whether any app is recording sound. Thune never does. Takes about 10 ms.
    fn is_microphone_in_use(&self) -> bool {
        numbers(
            kAudioObjectSystemObject as AudioObjectID,
            kAudioHardwarePropertyProcessObjectList,
        )
        .into_iter()
        .any(|process| numbers(process, kAudioProcessPropertyIsRunningInput) == [1])
    }

    /// Whether an app, usually for a password field, is keeping key presses from everyone else.
    fn is_secure_input_on(&self) -> bool {
        // SAFETY: takes nothing and only reads a flag.
        unsafe { IsSecureEventInputEnabled() != 0 }
    }
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Reads a Core Audio property made of 32-bit numbers. Empty if it can't be read.
fn numbers(object: AudioObjectID, property: AudioObjectPropertySelector) -> Vec<u32> {
    let address = AudioObjectPropertyAddress {
        mSelector: property,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut bytes = 0;
    // SAFETY: the address and size outlive the call, and no qualifier is passed.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            (&address).into(),
            0,
            ptr::null(),
            (&mut bytes).into(),
        )
    };
    let mut values = vec![0; bytes as usize / size_of::<u32>()];
    let Some(data) = ptr::NonNull::new(values.as_mut_ptr().cast::<c_void>()) else {
        return vec![];
    };
    if status != 0 || values.is_empty() {
        return vec![];
    }
    // SAFETY: `values` has room for the `bytes` that Core Audio is told it may write.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            (&address).into(),
            0,
            ptr::null(),
            (&mut bytes).into(),
            data,
        )
    };
    values.truncate(if status == 0 {
        bytes as usize / size_of::<u32>()
    } else {
        0
    });
    values
}
