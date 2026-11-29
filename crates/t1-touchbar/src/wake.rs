//! Wakes the renderer's loop when a worker thread has published new state.
//!
//! The loop blocks in `poll()` on the hardware socket and on the receiving end
//! of this pair, so a worker that sends on its channel follows that with
//! [`Wake::wake`] and the loop picks the value up at once instead of polling
//! the channel on a timer.

use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::sync::Arc;

/// Sending end, shared by every worker thread.
#[derive(Clone, Debug)]
pub struct Wake(Arc<UnixStream>);

/// Receiving end, polled by the renderer's loop.
#[derive(Debug)]
pub struct WakeReceiver(UnixStream);

/// Creates a connected, nonblocking pair.
///
/// # Errors
///
/// Returns the OS error if the socket pair cannot be created.
pub fn pair() -> io::Result<(Wake, WakeReceiver)> {
    let (sender, receiver) = UnixStream::pair()?;
    sender.set_nonblocking(true)?;
    receiver.set_nonblocking(true)?;
    Ok((Wake(Arc::new(sender)), WakeReceiver(receiver)))
}

impl Wake {
    /// Makes the receiving end readable. A full socket buffer already holds a
    /// pending wake, so a failed write loses nothing.
    pub fn wake(&self) {
        let _ = (&*self.0).write(&[0]);
    }
}

impl WakeReceiver {
    #[must_use]
    pub fn descriptor(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }

    /// Consumes every pending wake.
    pub fn drain(&self) {
        let mut buffer = [0_u8; 64];
        while matches!((&self.0).read(&mut buffer), Ok(length) if length > 0) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakes_accumulate_and_drain_without_blocking() {
        let (wake, receiver) = pair().expect("create wake pair");
        receiver.drain();
        wake.wake();
        wake.clone().wake();
        let mut buffer = [0_u8; 4];
        assert_eq!((&receiver.0).read(&mut buffer).expect("read wakes"), 2);
        wake.wake();
        receiver.drain();
        assert_eq!(
            (&receiver.0)
                .read(&mut buffer)
                .map_err(|error| error.kind()),
            Err(io::ErrorKind::WouldBlock)
        );
    }
}
