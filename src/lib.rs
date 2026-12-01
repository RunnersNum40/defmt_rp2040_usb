#![no_std]

mod global_logger;
mod global_usb_handler;
mod usb_handler;

#[cfg(not(feature = "interrupt_poll"))]
pub use crate::global_usb_handler::poll;
pub use crate::global_usb_handler::{init, StringDescriptors, UsbVidPid};
