#![no_std]
//! Buffered defmt output over a dedicated RP2040 USB CDC device.
//!
//! Normal logging never waits for USB capacity; the 1024-byte queue drops whole
//! new frames on overflow, and USB resets can lose submitted packets.
//! Logs stay queued until the host asserts DTR; USB control requests remain serviced.
//! Use `defmt-print -e <firmware.elf> serial --path /dev/ttyACM0 --dtr`.
//! `defmt::flush()` polls until queued packets are acknowledged and can block
//! forever before initialization, without DTR, or without a reading host.
//! Logging holds a multicore critical section for each frame and may service USB
//! synchronously afterward.

mod buffer;
mod logger;
mod usb;

pub use crate::buffer::dropped_frames;
#[cfg(not(feature = "interrupt_poll"))]
pub use crate::usb::poll;
pub use crate::usb::{init, StringDescriptors, UsbVidPid};
