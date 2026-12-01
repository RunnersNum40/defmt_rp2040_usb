#![no_std]
//! Buffered defmt output over a dedicated RP2040 USB CDC device.
//!
//! Normal logging never waits for USB capacity. The 1024-byte queue drops whole
//! new frames on overflow. USB resets can lose packets already submitted.
//! `defmt::flush()` polls synchronously until queued packets are acknowledged;
//! it can block forever before initialization or without a reading host.
//! Logging holds a multicore critical section for the entire frame.

mod global_logger;
mod global_usb_handler;
mod transmit_buffer;
mod usb_handler;

#[cfg(not(feature = "interrupt_poll"))]
pub use crate::global_usb_handler::poll;
pub use crate::global_usb_handler::{init, StringDescriptors, UsbVidPid};
pub use crate::transmit_buffer::dropped_frames;
