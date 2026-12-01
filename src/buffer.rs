use core::cell::RefCell;
use critical_section::Mutex;
use heapless::Deque;

const BUFFER_SIZE: usize = 8192;

pub(crate) static TRANSMIT_BUFFER: Mutex<RefCell<TransmitBuffer>> =
    Mutex::new(RefCell::new(TransmitBuffer {
        bytes: Deque::new(),
        committed: 0,
        staged: 0,
        overflowed: false,
        dropped_frames: 0,
    }));

pub(crate) struct TransmitBuffer {
    bytes: Deque<u8, BUFFER_SIZE>,
    committed: usize,
    staged: usize,
    overflowed: bool,
    dropped_frames: u32,
}

impl TransmitBuffer {
    pub(crate) fn stage(&mut self, bytes: &[u8]) {
        if self.overflowed {
            return;
        }
        for &byte in bytes {
            if self.bytes.push_back(byte).is_err() {
                self.overflowed = true;
                break;
            }
            self.staged += 1;
        }
    }

    pub(crate) fn finish_frame(&mut self) {
        if self.overflowed {
            for _ in 0..self.staged {
                self.bytes.pop_back();
            }
            self.dropped_frames = self.dropped_frames.saturating_add(1);
        } else {
            self.committed += self.staged;
        }
        self.staged = 0;
        self.overflowed = false;
    }

    pub(crate) fn pending(&self) -> &[u8] {
        let (first, _) = self.bytes.as_slices();
        &first[..first.len().min(self.committed)]
    }

    pub(crate) fn consume(&mut self, count: usize) {
        assert!(count <= self.committed);
        for _ in 0..count {
            self.bytes.pop_front();
        }
        self.committed -= count;
    }
}

/// Number of frames dropped because the 1024-byte queue was full or a frame was
/// too large. Saturates at `u32::MAX`.
pub fn dropped_frames() -> u32 {
    critical_section::with(|cs| TRANSMIT_BUFFER.borrow_ref(cs).dropped_frames)
}
