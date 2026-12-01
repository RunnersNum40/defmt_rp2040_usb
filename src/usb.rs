use crate::buffer::{TransmitBuffer, TRANSMIT_BUFFER};
use core::cell::RefCell;
use critical_section::Mutex;
use rp2040_hal as hal;
use rp2040_hal::usb::UsbBus;
use static_cell::StaticCell;
use usb_device::{class_prelude::*, prelude::*};
pub use usb_device::{prelude::StringDescriptors, prelude::UsbVidPid};
use usbd_serial::CdcAcmClass;

static USB_BUS_ALLOCATOR: StaticCell<UsbBusAllocator<UsbBus>> = StaticCell::new();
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

    critical_section::with(|cs| {
        USB_HANDLER.replace(
            cs,
            Some(UsbHandler::new(usb_bus_allocator, vid_pid, descriptors)),
        );
    });

    #[cfg(feature = "interrupt_poll")]
    {
        // The handler is fully published before its interrupt is enabled.
        unsafe { cortex_m::peripheral::NVIC::unmask(hal::pac::Interrupt::USBCTRL_IRQ) }
    }
    poll();
}

/// Services USB and transmits at most one packet. Call at least every 10 ms
/// on the initializing core when `interrupt_poll` is disabled.
pub fn poll() {
    poll_and_check_idle();
}

pub(crate) fn poll_and_check_idle() -> bool {
    critical_section::with(|cs| {
        if let Some(usb_handler) = USB_HANDLER.borrow_ref_mut(cs).as_mut() {
            usb_handler.poll_and_check_idle(&mut TRANSMIT_BUFFER.borrow_ref_mut(cs))
        } else {
            false
        }
    })
}

#[cfg(feature = "interrupt_poll")]
use rp2040_hal::pac::interrupt;
#[cfg(feature = "interrupt_poll")]
#[interrupt]
fn USBCTRL_IRQ() {
    poll();
}

const PACKET_SIZE: usize = 64;

struct UsbHandler<'a> {
    usb_device: UsbDevice<'a, UsbBus>,
    serial: SerialClass<'a>,
}

struct SerialClass<'a> {
    inner: CdcAcmClass<'a, UsbBus>,
    in_flight: bool,
    needs_short_packet: bool,
}

impl<'a> UsbHandler<'a> {
    fn new(
        allocator: &'a UsbBusAllocator<UsbBus>,
        vid_pid: UsbVidPid,
        descriptors: StringDescriptors<'static>,
    ) -> Self {
        let serial = SerialClass {
            inner: CdcAcmClass::new(allocator, PACKET_SIZE as u16),
            in_flight: false,
            needs_short_packet: false,
        };
        let usb_device = UsbDeviceBuilder::new(allocator, vid_pid)
            .strings(&[descriptors])
            .expect("invalid USB string descriptors")
            .device_class(usbd_serial::USB_CLASS_CDC)
            .build();
        Self { usb_device, serial }
    }

    fn poll_and_check_idle(&mut self, buffer: &mut TransmitBuffer) -> bool {
        self.usb_device.poll(&mut [&mut self.serial]);
        if self.usb_device.state() != UsbDeviceState::Configured {
            return false;
        }

        let mut discarded_input = [0; PACKET_SIZE];
        match self.serial.inner.read_packet(&mut discarded_input) {
            Ok(_) | Err(UsbError::WouldBlock) => {}
            Err(_) => return false,
        }

        if !self.serial.inner.dtr() || self.serial.in_flight {
            return false;
        }
        let pending = buffer.pending();
        if pending.is_empty() && !self.serial.needs_short_packet {
            return true;
        }
        let packet = &pending[..pending.len().min(PACKET_SIZE)];
        match self.serial.inner.write_packet(packet) {
            Ok(count) => {
                self.serial.in_flight = true;
                self.serial.needs_short_packet = count == PACKET_SIZE;
                buffer.consume(count);
            }
            Err(UsbError::WouldBlock) => {}
            // Defmt transport errors are best-effort; retain unsent bytes.
            Err(_) => {}
        }
        false
    }
}

impl UsbClass<UsbBus> for SerialClass<'_> {
    fn get_configuration_descriptors(
        &self,
        writer: &mut DescriptorWriter,
    ) -> usb_device::Result<()> {
        self.inner.get_configuration_descriptors(writer)
    }

    fn control_in(&mut self, transfer: ControlIn<UsbBus>) {
        self.inner.control_in(transfer);
    }

    fn control_out(&mut self, transfer: ControlOut<UsbBus>) {
        self.inner.control_out(transfer);
    }

    fn reset(&mut self) {
        self.inner.reset();
        self.in_flight = false;
        self.needs_short_packet = false;
    }

    fn endpoint_in_complete(&mut self, address: EndpointAddress) {
        if address == self.inner.write_ep().address() {
            self.in_flight = false;
        }
    }
}
