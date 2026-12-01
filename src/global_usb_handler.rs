use crate::usb_handler::UsbHandler;
use core::cell::RefCell;
use critical_section::Mutex;
use rp2040_hal as hal;
use rp2040_hal::usb::UsbBus;
use static_cell::StaticCell;
use usb_device::class_prelude::*;
pub use usb_device::{prelude::StringDescriptors, prelude::UsbVidPid};

static USB_BUS_ALLOCATOR: StaticCell<UsbBusAllocator<UsbBus>> = StaticCell::new();
static STRING_DESCRIPTORS: StaticCell<StringDescriptors> = StaticCell::new();
pub(crate) static USB_HANDLER: Mutex<RefCell<Option<UsbHandler<'static>>>> =
    Mutex::new(RefCell::new(None));

/// Initialize the USB Bus
///
/// Must be called once before any logging
///
/// # Panics
///
/// If called twice this will panic.
/// Ownership of the peripherals should prevent double calling.
/// hal::pac::Peripherals::steal() for example could be used to cause a panic.
pub fn init(
    registers: hal::pac::USBCTRL_REGS,
    dpram: hal::pac::USBCTRL_DPRAM,
    clocks: hal::clocks::UsbClock,
    force_vbus_detect_bit: bool,
    resets: &mut hal::pac::RESETS,
    vid_pid: UsbVidPid,
    descriptors: StringDescriptors<'static>,
) {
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
        unsafe { cortex_m::peripheral::NVIC::unmask(hal::pac::Interrupt::USBCTRL_IRQ) }
    }
}

pub fn poll() {
    critical_section::with(|cs| {
        if let Some(usb_handler) = USB_HANDLER.borrow_ref_mut(cs).as_mut() {
            usb_handler.poll();
        }
    });
}

#[cfg(feature = "interrupt_poll")]
use rp2040_hal::pac::interrupt;
#[cfg(feature = "interrupt_poll")]
#[interrupt]
fn USBCTRL_IRQ() {
    poll();
}
