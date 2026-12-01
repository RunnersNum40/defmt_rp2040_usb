use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{buffer::TRANSMIT_BUFFER, usb};

static USB_LOGGER: UsbLogger = UsbLogger {
    taken: AtomicBool::new(false),
    restore: UnsafeCell::new(critical_section::RestoreState::invalid()),
    encoder: UnsafeCell::new(defmt::Encoder::new()),
};

struct UsbLogger {
    taken: AtomicBool,
    restore: UnsafeCell<critical_section::RestoreState>,
    encoder: UnsafeCell<defmt::Encoder>,
}

fn stage(bytes: &[u8]) {
    critical_section::with(|cs| TRANSMIT_BUFFER.borrow_ref_mut(cs).stage(bytes));
}

// All cell accesses occur between acquire and release on the owning core.
unsafe impl Sync for UsbLogger {}

#[defmt::global_logger]
struct Logger;

// A critical section excludes other cores and interrupts for the entire frame.
unsafe impl defmt::Logger for Logger {
    fn acquire() {
        // Paired with release after all writes for this frame.
        let restore = unsafe { critical_section::acquire() };
        if USB_LOGGER.taken.load(Ordering::Relaxed) {
            panic!("defmt logger taken reentrantly");
        }
        USB_LOGGER.taken.store(true, Ordering::Relaxed);
        // Exclusion is established before creating mutable references.
        unsafe {
            USB_LOGGER.restore.get().write(restore);
            (&mut *USB_LOGGER.encoder.get()).start_frame(stage);
        }
    }

    unsafe fn write(bytes: &[u8]) {
        // Logger's contract requires this context to own the critical section.
        unsafe { (&mut *USB_LOGGER.encoder.get()).write(bytes, stage) };
    }

    unsafe fn release() {
        // Logger's contract pairs this with acquire in the same context.
        unsafe {
            (&mut *USB_LOGGER.encoder.get()).end_frame(stage);
            critical_section::with(|cs| TRANSMIT_BUFFER.borrow_ref_mut(cs).finish_frame());
            USB_LOGGER.taken.store(false, Ordering::Relaxed);
            critical_section::release(USB_LOGGER.restore.get().read());
        }
        usb::poll();
    }

    unsafe fn flush() {
        while !usb::poll_and_check_idle() {
            core::hint::spin_loop();
        }
    }
}
