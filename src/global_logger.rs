use crate::global_usb_handler::{init, poll, USB_HANDLER};
use core::{
    cell::UnsafeCell,
    panic,
    sync::atomic::{AtomicBool, Ordering},
};
use heapless::Deque;

const BUFFER_SIZE: usize = 1024;
static mut USB_LOGGER: UsbLogger = UsbLogger::new();

struct UsbLogger {
    buffer: Deque<u8, BUFFER_SIZE>,
    taken: AtomicBool,
    cs_restore: UnsafeCell<critical_section::RestoreState>,
    encoder: UnsafeCell<defmt::Encoder>,
}

impl UsbLogger {
    const fn new() -> Self {
        Self {
            buffer: Deque::new(),
            taken: AtomicBool::new(false),
            cs_restore: UnsafeCell::new(critical_section::RestoreState::invalid()),
            encoder: UnsafeCell::new(defmt::Encoder::new()),
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            match self.buffer.push_front(*byte) {
                Ok(_) => {}
                Err(_) => {
                    unsafe {
                        self.buffer.pop_back_unchecked();
                    }
                    let _ = self.buffer.push_front(*byte);
                }
            }
        }
    }

    fn lock(&self) {
        let restore = unsafe { critical_section::acquire() };

        if self.taken.load(Ordering::Relaxed) {
            panic!("defmt logger taken reentrantly");
        }

        self.taken.store(true, Ordering::Relaxed);

        unsafe {
            self.cs_restore.get().write(restore);
        }
    }

    fn unlock(&self) {
        if !self.taken.load(Ordering::Relaxed) {
            panic!("defmt release out of context");
        }

        unsafe {
            let restore = self.cs_restore.get().read();
            self.taken.store(false, Ordering::Relaxed);
            critical_section::release(restore);
        }
    }

    pub fn acquire(&mut self) {
        self.lock();

        let mut encoder = unsafe { self.encoder.get().read() };
        encoder.start_frame(|b| self.write(b));
    }

    pub fn release(&mut self) {
        let mut encoder = unsafe { self.encoder.get().read() };
        encoder.end_frame(|b| self.write(b));

        self.unlock();
    }
}

unsafe impl Sync for UsbLogger {}

#[defmt::global_logger]
struct Logger;

unsafe impl defmt::Logger for Logger {
    fn acquire() {
        unsafe {
            USB_LOGGER.acquire();
        }
    }

    unsafe fn flush() {
        poll();
    }

    unsafe fn release() {
        USB_LOGGER.release();
    }

    unsafe fn write(bytes: &[u8]) {
        USB_LOGGER.write(bytes);
    }
}
