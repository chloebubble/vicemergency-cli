use std::env;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const INTERVAL: Duration = Duration::from_millis(80);
const ANSI_CYAN: &str = "\x1b[36m";
const ANSI_RESET: &str = "\x1b[0m";
const ANSI_CLEAR_LINE: &str = "\r\x1b[2K";

fn color_enabled_for(no_color: Option<&OsStr>) -> bool {
    no_color.is_none_or(OsStr::is_empty)
}

fn is_dumb_term(term: Option<&OsStr>) -> bool {
    term.is_some_and(|val| val == "dumb")
}

fn draw_frame<W: Write>(
    writer: &mut W,
    frame: &str,
    message: &str,
    styled: bool,
) -> io::Result<()> {
    if styled {
        write!(
            writer,
            "{ANSI_CLEAR_LINE}{ANSI_CYAN}{frame}{ANSI_RESET} {message}"
        )?;
    } else {
        write!(writer, "\r{frame} {message}")?;
    }
    writer.flush()
}

fn clear_line<W: Write>(writer: &mut W, message: &str, styled: bool) -> io::Result<()> {
    if styled {
        write!(writer, "{ANSI_CLEAR_LINE}")?;
    } else {
        let width = 2 + message.chars().count();
        write!(writer, "\r{}\r", " ".repeat(width))?;
    }
    writer.flush()
}

struct RunningSpinner {
    stop: Option<Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

pub struct Spinner {
    inner: Option<RunningSpinner>,
}

impl Spinner {
    pub fn start(enabled: bool, message: &'static str) -> Self {
        if !enabled || is_dumb_term(env::var_os("TERM").as_deref()) {
            return Self { inner: None };
        }
        let styled = color_enabled_for(env::var_os("NO_COLOR").as_deref());
        Self::start_with(io::stderr(), message, styled, INTERVAL)
    }

    fn start_with<W>(mut writer: W, message: &'static str, styled: bool, interval: Duration) -> Self
    where
        W: Write + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("spinner".into())
            .spawn(move || {
                let mut frame_idx = 0usize;
                let mut drawn = false;
                loop {
                    if !matches!(rx.try_recv(), Err(TryRecvError::Empty)) {
                        break;
                    }
                    let frame = FRAMES[frame_idx % FRAMES.len()];
                    if draw_frame(&mut writer, frame, message, styled).is_err() {
                        break;
                    }
                    drawn = true;
                    frame_idx = frame_idx.wrapping_add(1);

                    match rx.recv_timeout(interval) {
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                }
                if drawn {
                    let _ = clear_line(&mut writer, message, styled);
                }
            })
            .ok();

        let inner = handle.map(|handle| RunningSpinner {
            stop: Some(tx),
            handle: Some(handle),
        });
        Self { inner }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        if let Some(mut running) = self.inner.take() {
            drop(running.stop.take());
            if let Some(handle) = running.handle.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Condvar, Mutex};

    use super::*;

    #[derive(Default)]
    struct BufferState {
        bytes: Vec<u8>,
        flushes: usize,
    }

    #[derive(Clone, Default)]
    struct SharedBuffer {
        state: Arc<(Mutex<BufferState>, Condvar)>,
    }

    impl SharedBuffer {
        fn wait_for_flushes(&self, min_flushes: usize) {
            let (lock, cvar) = &*self.state;
            let guard = lock.lock().unwrap();
            let (guard, _) = cvar
                .wait_timeout_while(guard, Duration::from_secs(2), |state| {
                    state.flushes < min_flushes
                })
                .unwrap();
            assert!(
                guard.flushes >= min_flushes,
                "expected at least {min_flushes} flushes, got {}",
                guard.flushes
            );
        }

        fn contents(&self) -> String {
            let (lock, _) = &*self.state;
            let guard = lock.lock().unwrap();
            String::from_utf8(guard.bytes.clone()).unwrap()
        }
    }

    impl Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let (lock, _) = &*self.state;
            lock.lock().unwrap().bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            let (lock, cvar) = &*self.state;
            lock.lock().unwrap().flushes += 1;
            cvar.notify_all();
            Ok(())
        }
    }

    #[test]
    fn env_helpers_handle_no_color_and_dumb_term() {
        assert!(color_enabled_for(None));
        assert!(color_enabled_for(Some(OsStr::new(""))));
        assert!(!color_enabled_for(Some(OsStr::new("1"))));

        assert!(!is_dumb_term(None));
        assert!(!is_dumb_term(Some(OsStr::new("xterm-256color"))));
        assert!(is_dumb_term(Some(OsStr::new("dumb"))));
    }

    #[test]
    fn disabled_spinner_does_not_spawn() {
        let spinner = Spinner::start(false, "Fetching...");
        assert!(spinner.inner.is_none());
    }

    #[test]
    fn styled_spinner_animates_and_clears_on_drop() {
        let buf = SharedBuffer::default();
        let spinner =
            Spinner::start_with(buf.clone(), "Fetching...", true, Duration::from_millis(5));
        buf.wait_for_flushes(2);
        drop(spinner);

        let output = buf.contents();
        assert!(output.contains(&format!("{ANSI_CYAN}{}{ANSI_RESET} Fetching...", FRAMES[0])));
        assert!(output.contains(&format!("{ANSI_CYAN}{}{ANSI_RESET} Fetching...", FRAMES[1])));
        assert!(output.ends_with(ANSI_CLEAR_LINE));
    }

    #[test]
    fn plain_spinner_animates_without_ansi_and_clears_on_drop() {
        let buf = SharedBuffer::default();
        let spinner =
            Spinner::start_with(buf.clone(), "Fetching...", false, Duration::from_millis(5));
        buf.wait_for_flushes(2);
        drop(spinner);

        let output = buf.contents();
        assert!(!output.contains('\x1b'));
        assert!(output.contains(&format!("\r{} Fetching...", FRAMES[0])));
        assert!(output.contains(&format!("\r{} Fetching...", FRAMES[1])));
        let expected_clear = format!("\r{}\r", " ".repeat(2 + "Fetching...".len()));
        assert!(output.ends_with(&expected_clear));
    }
}
