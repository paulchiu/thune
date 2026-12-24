//! Hears key presses through a listen-only event tap.
//!
//! A key's position picks its sound and is then forgotten. It is never stored, logged or turned
//! into a character.

use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{LazyLock, mpsc},
    thread::{self, JoinHandle},
};

use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopDefaultMode};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType, CGPreflightListenEventAccess, CGRequestListenEventAccess,
};
use thune_synth::{Key, Phase};

/// Key-down, key-up and modifier changes, as an event mask. Nothing else reaches the app.
pub const LISTENS_FOR: u64 =
    1 << CGEventType::KeyDown.0 | 1 << CGEventType::KeyUp.0 | 1 << CGEventType::FlagsChanged.0;

/// Whether Input Monitoring has been granted. Asking this never shows a dialog.
pub fn is_allowed() -> bool {
    CGPreflightListenEventAccess()
}

/// Puts Thune in the Input Monitoring list. macOS also prompts, the first time only.
pub fn ask() {
    CGRequestListenEventAccess();
}

/// Hears keys until it is dropped.
pub struct Listener {
    tap: Tap,
    thread: Option<JoinHandle<()>>,
}

/// An event tap and the run loop that serves it.
struct Tap {
    port: CFRetained<CFMachPort>,
    run_loop: CFRetained<CFRunLoop>,
}

// SAFETY: only used to end the tap, and both calls that do so are allowed from any thread.
unsafe impl Send for Tap {}

struct Handler<F> {
    on_key: F,
    port: Option<CFRetained<CFMachPort>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deaf {
    /// Input Monitoring has not been granted.
    NotAllowed,
    /// It has, but macOS would not create the event tap.
    Refused,
}

impl Listener {
    /// Starts listening on a thread of its own. Creates no event tap without Input Monitoring.
    pub fn start(on_key: impl FnMut(Key, Phase) + Send + 'static) -> Result<Self, Deaf> {
        if !is_allowed() {
            return Err(Deaf::NotAllowed);
        }
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || listen(on_key, &ready));
        let tap = started.recv().map_err(|_| Deaf::Refused)?;
        Ok(Self {
            tap,
            thread: Some(thread),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // Without its only source the run loop ends, even if it had not begun yet.
        self.tap.port.invalidate();
        self.tap.run_loop.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Serves one event tap until it is invalidated. Sends nothing if macOS refuses the tap.
fn listen<F: FnMut(Key, Phase)>(on_key: F, ready: &mpsc::Sender<Tap>) {
    // SAFETY: only changes how promptly this thread is scheduled.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0)
    };

    let mut handler = Handler { on_key, port: None };
    let handler_pointer: *mut Handler<F> = &mut handler;
    // SAFETY: the callback only runs inside `CFRunLoop::run` below, while `handler` is alive and
    // nothing else touches it.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::TailAppendEventTap,
            CGEventTapOptions::ListenOnly,
            LISTENS_FOR,
            Some(on_event::<F>),
            handler_pointer.cast(),
        )
    };
    let source = CFMachPort::new_run_loop_source(None, port.as_deref(), 0);
    let (Some(port), Some(source), Some(run_loop)) = (port, source, CFRunLoop::current()) else {
        return;
    };
    // SAFETY: as above, no event is delivered before the run loop runs.
    unsafe { (*handler_pointer).port = Some(port.clone()) };
    // SAFETY: a constant that Core Foundation sets before any code runs.
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
    if ready.send(Tap { port, run_loop }).is_ok() {
        CFRunLoop::run();
    }
}

unsafe extern "C-unwind" fn on_event<F: FnMut(Key, Phase)>(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    handler: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `listen` passes a handler that outlives the run loop that calls this.
    let handler = unsafe { &mut *handler.cast::<Handler<F>>() };
    if was_disabled(kind) {
        if let Some(port) = &handler.port {
            CGEvent::tap_enable(port, true);
        }
    // SAFETY: macOS passes a valid event for every kind except the two above.
    } else if let Some((key, phase)) = sound_of(kind, unsafe { event.as_ref() }) {
        (handler.on_key)(key, phase);
    }
    event.as_ptr()
}

/// Whether macOS has switched the tap off, as it does when a reply takes too long.
pub fn was_disabled(kind: CGEventType) -> bool {
    matches!(
        kind,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    )
}

/// Works out what a keyboard event should sound like, if anything.
pub fn sound_of(kind: CGEventType, event: &CGEvent) -> Option<(Key, Phase)> {
    let number = |field| CGEvent::integer_value_field(Some(event), field);
    let code = usize::try_from(number(CGEventField::KeyboardEventKeycode)).ok()?;
    let phase = match kind {
        CGEventType::KeyDown if number(CGEventField::KeyboardEventAutorepeat) != 0 => return None,
        CGEventType::KeyDown => Phase::Down,
        CGEventType::KeyUp => Phase::Up,
        CGEventType::FlagsChanged => modifier_phase(code, CGEvent::flags(Some(event)).0)?,
        _ => return None,
    };
    let code = match code {
        0xA0 => 0x63,        // Mission Control is on F3
        0x83 | 0xB1 => 0x76, // Launchpad or Spotlight is on F4
        0xB0 => 0x60,        // dictation is on F5
        0xB2 => 0x61,        // focus is on F6
        code => code,
    };
    KEYS.get(code).map(|&key| (key, phase))
}

/// Modifiers report every change the same way, so the flag for that one key says which it was.
fn modifier_phase(code: usize, flags: u64) -> Option<Phase> {
    let held = match *CODES.get(code)? {
        "control" => 0x1,
        "shift" => 0x2,
        "rshift" => 0x4,
        "command" => 0x8,
        "rcommand" => 0x10,
        "option" => 0x20,
        "roption" => 0x40,
        "rcontrol" => 0x2000,
        "fn" => 0x80_0000,
        // Caps lock reports once per press, on or off.
        "caps" => return Some(Phase::Down),
        _ => return None,
    };
    Some(if flags & held == 0 {
        Phase::Up
    } else {
        Phase::Down
    })
}

/// The key at each of Apple's virtual key codes. Codes past the end are functions, not keys.
static KEYS: LazyLock<[Key; 128]> = LazyLock::new(|| {
    CODES.map(|name| {
        let name = if name.is_empty() { "section" } else { name };
        Key::named(name).expect("every name in the table is on the board")
    })
});

/// Names by key code. The rare codes left blank sound like `section`.
#[rustfmt::skip]
const CODES: [&str; 128] = [
    /* 00 */ "a", "s", "d", "f", "h", "g", "z", "x",
    /* 08 */ "c", "v", "section", "b", "q", "w", "e", "r",
    /* 10 */ "y", "t", "1", "2", "3", "4", "6", "5",
    /* 18 */ "=", "9", "7", "-", "8", "0", "]", "o",
    /* 20 */ "u", "[", "i", "p", "enter", "l", "j", "'",
    /* 28 */ "k", ";", "\\", ",", "/", "n", "m", ".",
    /* 30 */ "tab", "space", "`", "backspace", "", "escape", "rcommand", "command",
    /* 38 */ "shift", "caps", "option", "control", "rshift", "roption", "rcontrol", "fn",
    /* 40 */ "f17", "pad.", "", "pad*", "", "pad+", "", "clear",
    /* 48 */ "", "", "", "pad/", "padenter", "", "pad-", "f18",
    /* 50 */ "f19", "pad=", "pad0", "pad1", "pad2", "pad3", "pad4", "pad5",
    /* 58 */ "pad6", "pad7", "f20", "pad8", "pad9", "", "", "",
    /* 60 */ "f5", "f6", "f7", "f3", "f8", "f9", "", "f11",
    /* 68 */ "", "f13", "f16", "f14", "", "f10", "", "f12",
    /* 70 */ "", "f15", "insert", "home", "pageup", "delete", "f4", "end",
    /* 78 */ "f2", "pagedown", "f1", "left", "right", "down", "up", "",
];
