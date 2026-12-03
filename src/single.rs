//! Single instance. A second launch asks the first to show its window and exits.

/// Returns false if another instance is running (it has been asked to show its window).
/// Otherwise `on_show` is called (from a helper thread) whenever a later launch asks.
pub fn claim(on_show: impl Fn() + Send + 'static) -> bool {
    imp::claim(Box::new(on_show))
}

#[cfg(windows)]
mod imp {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE};

    pub fn claim(on_show: Box<dyn Fn() + Send>) -> bool {
        unsafe {
            let event = match CreateEventW(None, false, false, w!(r"Local\Unlinked.Show")) {
                Ok(e) => e,
                Err(_) => return true,
            };
            let mutex = CreateMutexW(None, true, w!(r"Local\Unlinked.Instance"));
            if mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = SetEvent(event);
                return false;
            }
            // keep both handles for the life of the process
            std::mem::forget(mutex);
            let raw = event.0 as usize;
            std::thread::spawn(move || loop {
                WaitForSingleObject(HANDLE(raw as *mut _), INFINITE);
                on_show();
            });
            true
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::io::Read;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    fn path() -> PathBuf {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let user = std::env::var("USER").unwrap_or_default();
        dir.join(format!("unlinked-{user}.sock"))
    }

    pub fn claim(on_show: Box<dyn Fn() + Send>) -> bool {
        let p = path();
        if UnixStream::connect(&p).is_ok() {
            return false;
        }
        let _ = std::fs::remove_file(&p);
        let Ok(listener) = UnixListener::bind(&p) else { return true };
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let mut b = [0u8; 1];
                let _ = s.read(&mut b);
                on_show();
            }
        });
        true
    }
}
