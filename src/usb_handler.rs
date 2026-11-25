use rp2040_hal::usb::UsbBus;
use usb_device::{class_prelude::*, prelude::*};
use usbd_serial::SerialPort;

/// USB I/O Handler
pub(crate) struct UsbHandler<'a> {
    usb_device: UsbDevice<'a, UsbBus>,
    serial_port: SerialPort<'a, UsbBus>,
}

impl<'a> UsbHandler<'a> {
    pub(crate) fn new(
        usb_bus_allocator: &'a UsbBusAllocator<UsbBus>,
        vid_pid: UsbVidPid,
        descriptors: &'a StringDescriptors,
    ) -> Self {
        let serial_port = SerialPort::new(usb_bus_allocator);
        let usb_device = UsbDeviceBuilder::new(usb_bus_allocator, vid_pid)
            .strings(&[*descriptors])
            .unwrap()
            .device_class(usbd_serial::USB_CLASS_CDC)
            .build();

        Self {
            usb_device,
            serial_port,
        }
    }

    /// Must be called every 10 ms to stay within spec
    pub(crate) fn poll(&mut self) {
        self.usb_device.poll(&mut [&mut self.serial_port]);
    }

    pub(crate) fn write(&mut self, data: &[u8]) -> Result<usize, UsbError> {
        self.serial_port.write(data)
    }

    pub(crate) fn read(&mut self, data: &mut [u8]) -> Result<usize, UsbError> {
        self.serial_port.read(data)
    }

    pub(crate) fn flush(&mut self) -> Result<(), UsbError> {
        self.serial_port.flush()
    }
}
