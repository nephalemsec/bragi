//! Whether the physical network may carry a bulk download.
//!
//! macOS: an `NWPathMonitor` that prohibits the `other` interface type, which
//! is where VPN tunnels (`utun*`) live. Its path is therefore the best
//! non-tunnel route, and its `isExpensive` (Personal Hotspot, cellular) and
//! `isConstrained` (Low Data Mode) flags describe the real link, not a tunnel
//! that declares itself unmetered. Other platforms report unmetered.

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    const NW_INTERFACE_TYPE_OTHER: i32 = 0;
    const NW_PATH_STATUS_SATISFIED: i32 = 1;

    #[link(name = "Network", kind = "framework")]
    unsafe extern "C" {
        fn nw_path_monitor_create() -> *mut c_void;
        fn nw_path_monitor_prohibit_interface_type(monitor: *mut c_void, interface_type: i32);
        fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: *const c_void);
        fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *mut c_void);
        fn nw_path_monitor_start(monitor: *mut c_void);
        fn nw_path_get_status(path: *mut c_void) -> i32;
        fn nw_path_is_expensive(path: *mut c_void) -> bool;
        fn nw_path_is_constrained(path: *mut c_void) -> bool;
        fn dispatch_queue_create(
            label: *const std::ffi::c_char,
            attr: *const c_void,
        ) -> *mut c_void;
    }

    static UNMETERED: AtomicBool = AtomicBool::new(true);
    static STARTED: OnceLock<()> = OnceLock::new();

    fn start() {
        let handler = block2::RcBlock::new(|path: *mut c_void| {
            // SAFETY: `path` is the live `nw_path_t` the framework passes to the handler.
            let ok = unsafe {
                nw_path_get_status(path) == NW_PATH_STATUS_SATISFIED
                    && !nw_path_is_expensive(path)
                    && !nw_path_is_constrained(path)
            };
            UNMETERED.store(ok, Ordering::Relaxed);
        });
        // SAFETY: plain Network.framework calls; the monitor, queue and handler
        // live for the process (leaked on purpose), and the framework copies the block.
        unsafe {
            let monitor = nw_path_monitor_create();
            nw_path_monitor_prohibit_interface_type(monitor, NW_INTERFACE_TYPE_OTHER);
            nw_path_monitor_set_update_handler(monitor, &*handler as *const _ as *const c_void);
            nw_path_monitor_set_queue(
                monitor,
                dispatch_queue_create(c"bragi.network-path".as_ptr(), std::ptr::null()),
            );
            nw_path_monitor_start(monitor);
        }
        std::mem::forget(handler);
    }

    pub fn is_unmetered() -> bool {
        STARTED.get_or_init(start);
        UNMETERED.load(Ordering::Relaxed)
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn is_unmetered() -> bool {
        true
    }
}

pub use imp::is_unmetered;
