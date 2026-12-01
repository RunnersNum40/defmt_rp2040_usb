use rp2040_hal::usb::UsbBus;
use usb_device::{class_prelude::*, prelude::*};
use usbd_serial::CdcAcmClass;

use crate::transmit_buffer::TransmitBuffer;

const PACKET_SIZE: usize = 64;

pub(crate) struct UsbHandler<'a> {
    usb_device: UsbDevice<'a, UsbBus>,
    serial: SerialClass<'a>,
}

struct SerialClass<'a> {
    inner: CdcAcmClass<'a, UsbBus>,
    in_flight: bool,
    needs_short_packet: bool,
}

impl<'a> UsbHandler<'a> {
    pub(crate) fn new(
        allocator: &'a UsbBusAllocator<UsbBus>,
        vid_pid: UsbVidPid,
        descriptors: &'a StringDescriptors<'a>,
    ) -> Self {
        let serial = SerialClass {
            inner: CdcAcmClass::new(allocator, PACKET_SIZE as u16),
            in_flight: false,
            needs_short_packet: false,
        };
        let usb_device = UsbDeviceBuilder::new(allocator, vid_pid)
            .strings(&[*descriptors])
            .expect("invalid USB string descriptors")
            .device_class(usbd_serial::USB_CLASS_CDC)
            .build();
        Self { usb_device, serial }
    }

    pub(crate) fn poll(&mut self, buffer: &mut TransmitBuffer) -> bool {
        self.usb_device.poll(&mut [&mut self.serial]);
        if self.usb_device.state() != UsbDeviceState::Configured {
            return false;
        }

        let mut discarded_input = [0; PACKET_SIZE];
        match self.serial.inner.read_packet(&mut discarded_input) {
            Ok(_) | Err(UsbError::WouldBlock) => {}
            Err(_) => return false,
        }

        if self.serial.in_flight {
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
