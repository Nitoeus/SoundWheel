//! Shared memory block of the microphone module. Must match `native/SoundWheelApo/MixShared.h`.

use std::sync::atomic::{Ordering, fence};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Memory::{
    FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW,
    UnmapViewOfFile,
};
use windows::core::{HSTRING, Result};

use crate::com::Handle;

pub const MAPPING_NAME: &str = r"Global\SoundWheelMicMix_v1";
pub const MAGIC: u32 = 0x584D_5753;
pub const VERSION: u32 = 1;
pub const CHANNELS: usize = 2;
pub const CAPACITY_FRAMES: usize = 65_536;
pub const HEADER_BYTES: usize = 256;
pub const MAPPING_BYTES: usize = HEADER_BYTES + CAPACITY_FRAMES * CHANNELS * 4;

pub const FLAG_ENABLED: u32 = 1;
pub const FLAG_MUTE_MIC: u32 = 1 << 1;
pub const FLAG_NOISE_SUPPRESSION: u32 = 1 << 2;

pub const OFF_MAGIC: usize = 0;
pub const OFF_VERSION: usize = 4;
pub const OFF_SAMPLE_RATE: usize = 8;
pub const OFF_CHANNELS: usize = 12;
pub const OFF_CAPACITY: usize = 16;
pub const OFF_FLAGS: usize = 20;
pub const OFF_GAIN: usize = 24;
pub const OFF_WRITE_FRAME: usize = 32;
pub const OFF_APP_HEARTBEAT: usize = 40;
pub const OFF_MODULE_HEARTBEAT: usize = 48;
pub const OFF_NOISE_STRENGTH: usize = 84;
pub const OFF_GATE_THRESHOLD: usize = 92;
pub const OFF_MIC_PEAK: usize = 196;

/// The mapped memory. Both processes access it at the same time, hence volatile.
pub struct Mapping {
    address: MEMORY_MAPPED_VIEW_ADDRESS,
    _handle: Handle,
}

impl Mapping {
    /// Fails when no module is loaded, that is while no app records the microphone.
    pub fn open(name: &str) -> Result<Self> {
        unsafe {
            let access = FILE_MAP_READ | FILE_MAP_WRITE;
            let handle: HANDLE = OpenFileMappingW(access.0, false, &HSTRING::from(name))?;
            Self::map(Handle(handle))
        }
    }

    pub(super) fn map(handle: Handle) -> Result<Self> {
        let access = FILE_MAP_READ | FILE_MAP_WRITE;
        let address = unsafe { MapViewOfFile(handle.0, access, 0, 0, MAPPING_BYTES) };
        if address.Value.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(Self {
            address,
            _handle: handle,
        })
    }

    pub fn is_compatible(&self) -> bool {
        self.read::<u32>(OFF_MAGIC) == MAGIC
            && self.read::<u32>(OFF_VERSION) == VERSION
            && self.read::<u32>(OFF_SAMPLE_RATE) == crate::RATE
            && self.read::<u32>(OFF_CHANNELS) == CHANNELS as u32
            && self.read::<u32>(OFF_CAPACITY) == CAPACITY_FRAMES as u32
    }

    fn pointer<T>(&self, offset: usize) -> *mut T {
        assert!(offset + size_of::<T>() <= MAPPING_BYTES && offset.is_multiple_of(align_of::<T>()));
        unsafe { self.address.Value.cast::<u8>().add(offset).cast() }
    }

    pub fn read<T: Copy>(&self, offset: usize) -> T {
        unsafe { self.pointer::<T>(offset).read_volatile() }
    }

    pub fn write<T: Copy>(&self, offset: usize, value: T) {
        unsafe { self.pointer::<T>(offset).write_volatile(value) }
    }

    /// Writes interleaved samples at `write_frame` and returns the new write position,
    /// published only after the samples are visible.
    pub fn write_samples(&self, write_frame: i64, block: &[f32]) -> i64 {
        for (i, frame) in block.as_chunks::<CHANNELS>().0.iter().enumerate() {
            let slot = (write_frame as usize + i) & (CAPACITY_FRAMES - 1);
            for (channel, sample) in frame.iter().enumerate() {
                self.write(HEADER_BYTES + (slot * CHANNELS + channel) * 4, *sample);
            }
        }
        let next = write_frame + (block.len() / CHANNELS) as i64;
        fence(Ordering::Release);
        self.write(OFF_WRITE_FRAME, next);
        next
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        let _ = unsafe { UnmapViewOfFile(self.address) };
    }
}
