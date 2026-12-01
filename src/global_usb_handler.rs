use crate::transmit_buffer::TRANSMIT_BUFFER;
use crate::usb_handler::UsbHandler;
use core::cell::RefCell;
use critical_section::Mutex;
use rp2040_hal as hal;
use rp2040_hal::usb::UsbBus;
use static_cell::StaticCell;
use usb_device::class_prelude::*;
pub use usb_device::{prelude::StringDescriptors, prelude::UsbVidPid};

static USB_BUS_ALLOCATOR: StaticCell<UsbBusAllocator<UsbBus>> = StaticCell::new();
static STRING_DESCRIPTORS: StaticCell<StringDescriptors<'static>> = StaticCell::new();
static USB_HANDLER: Mutex<RefCell<Option<UsbHandler<'static>>>> = Mutex::new(RefCell::new(None));

/// Initializes a dedicated RP2040 USB CDC device once.
///
/// Logging before initialization is buffered. With `interrupt_poll` (the
/// default), call this on core 0; this crate owns `USBCTRL_IRQ`. Otherwise call
/// `poll()` on the initializing core at least every 10 ms.
///
/// # Panics
///
/// Panics if called twice, or on core 1 with `interrupt_poll` enabled.
pub fn init(
    registers: hal::pac::USBCTRL_REGS,
    dpram: hal::pac::USBCTRL_DPRAM,
    clocks: hal::clocks::UsbClock,
    force_vbus_detect_bit: bool,
    resets: &mut hal::pac::RESETS,
    vid_pid: UsbVidPid,
    descriptors: StringDescriptors<'static>,
) {
    #[cfg(feature = "interrupt_poll")]
    assert_eq!(
        hal::Sio::core(),
        hal::sio::CoreId::Core0,
        "USB interrupts must be owned by core 0"
    );

    let usb_bus_allocator = USB_BUS_ALLOCATOR.init(UsbBusAllocator::new(UsbBus::new(
        registers,
        dpram,
        clocks,
        force_vbus_detect_bit,
        resets,
    )));

    let string_descriptors = STRING_DESCRIPTORS.init(descriptors);

    critical_section::with(|cs| {
        USB_HANDLER.replace(
            cs,
            Some(UsbHandler::new(
                usb_bus_allocator,
                vid_pid,
                string_descriptors,
            )),
        );
    });

    #[cfg(feature = "interrupt_poll")]
    {
        // The handler is fully published before its interrupt is enabled.
        unsafe { cortex_m::peripheral::NVIC::unmask(hal::pac::Interrupt::USBCTRL_IRQ) }
    }
    kick();
}

/// Services USB and transmits at most one packet. Call at least every 10 ms
/// on the initializing core when `interrupt_poll` is disabled.
pub fn poll() {
    poll_complete();
}

pub(crate) fn poll_complete() -> bool {
    critical_section::with(|cs| {
        if let Some(usb_handler) = USB_HANDLER.borrow_ref_mut(cs).as_mut() {
            usb_handler.poll(&mut TRANSMIT_BUFFER.borrow_ref_mut(cs))
        } else {
            false
        }
    })
}

pub(crate) fn kick() {
    // Polling synchronously also starts transfers from logs produced on core 1.
    poll();
}

#[cfg(feature = "interrupt_poll")]
use rp2040_hal::pac::interrupt;
#[cfg(feature = "interrupt_poll")]
#[interrupt]
fn USBCTRL_IRQ() {
    poll();
}
