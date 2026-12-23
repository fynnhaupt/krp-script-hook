//! What [`script!`](crate::script) puts between the hook and a script.

use std::any::Any;
use std::cell::Cell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::panic::{self, AssertUnwindSafe};

use crate::abi::{self, Api, Call, Descriptor, ScriptId, Status};
use crate::{Context, ControllerInput, Event, Hotkey, Log, Script, Telemetry};

struct State<S> {
    script: S,
    api: &'static Api,
    id: ScriptId,
}

pub const fn descriptor<S: Script>() -> Descriptor {
    Descriptor {
        version: abi::VERSION,
        load: load::<S>,
        call: call::<S>,
    }
}

thread_local! {
    /// Set once the panic hook has logged a panic, which has the place it came from
    static LOGGED: Cell<bool> = const { Cell::new(false) };
}

fn message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown panic")
}

/// Each script's DLL has a Rust runtime of its own, so this catches only the script's panics.
pub(crate) fn log_panics(log: Log) {
    panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map(|place| format!(" at {place}"))
            .unwrap_or_default();
        log.error(format!("panicked{place}: {}", message(info.payload())));
        LOGGED.set(true);
    }));
}

/// # Safety
/// Only the hook may call this, with its functions and a place for the state.
unsafe extern "C" fn load<S: Script>(
    api: *const Api,
    id: ScriptId,
    state: *mut *mut c_void,
) -> Status {
    // SAFETY: the hook's functions stay as long as the game runs.
    let api = unsafe { &*api };
    let mut context = context(api, id, 0.0);
    let log = context.log();
    log_panics(log);
    guard(log, || match S::load(&mut context) {
        Ok(script) => {
            let boxed = Box::new(State { script, api, id });
            // SAFETY: the hook passes a place for the pointer.
            unsafe { state.write(Box::into_raw(boxed).cast()) };
            abi::OK
        }
        Err(error) => {
            log.error(error.to_string());
            abi::FAILED
        }
    })
}

/// # Safety
/// Only the hook may call this, with the state from [`load`] and the data for the kind.
unsafe extern "C" fn call<S: Script>(state: *mut c_void, kind: u32, data: *const c_void) -> Status {
    let state = state.cast::<State<S>>();
    // SAFETY: `load` made the state, and the hook calls a script only once at a time.
    let State { script, api, id } = unsafe { &mut *state };
    let mut context = context(api, *id, 0.0);
    guard(context.log(), || {
        if kind == Call::Unload as u32 {
            script.unload(&mut context);
            // SAFETY: this is the last call, and `load` made the box.
            drop(unsafe { Box::from_raw(state) });
        } else if kind == Call::Frame as u32 {
            // SAFETY: this kind comes with a frame.
            context.elapsed = unsafe { &*data.cast::<abi::Frame>() }.elapsed;
            script.frame(&mut context);
        } else if kind == Call::Event as u32 {
            // SAFETY: this kind comes with an event, which starts with its number. A newer hook may
            // send some that this version doesn't know.
            let event = unsafe {
                (data.cast::<u32>().read() < Event::COUNT).then(|| &*data.cast::<Event>())
            };
            if let Some(event) = event {
                script.event(&mut context, event);
            }
        } else if kind == Call::Hotkey as u32 {
            // SAFETY: this kind comes with a hotkey.
            script.hotkey(&mut context, unsafe { *data.cast::<Hotkey>() });
        } else if kind == Call::ControllerHotkey as u32 {
            // SAFETY: this kind comes with an input.
            script.controller_hotkey(&mut context, unsafe { &*data.cast::<ControllerInput>() });
        } else if kind == Call::Telemetry as u32 {
            // SAFETY: this kind comes with telemetry.
            script.telemetry(&mut context, unsafe { &*data.cast::<Telemetry>() });
        } else if kind == Call::Message as u32 {
            // SAFETY: this kind comes with a message, whose parts are valid during the call.
            let (name, data) = unsafe {
                let message = &*data.cast::<abi::Message>();
                (message.name.read(), message.data.read())
            };
            script.message(&mut context, &name, &data);
        } else if kind == Call::ScriptMessage as u32 {
            // SAFETY: this kind comes with a message, whose parts are valid during the call.
            let (sender, name, data) = unsafe { (*data.cast::<abi::ScriptMessage>()).read() };
            script.script_message(&mut context, &sender, &name, &data);
        }
        abi::OK
    })
}

fn context(api: &'static Api, script: ScriptId, elapsed: f32) -> Context {
    Context {
        api,
        script,
        elapsed,
        main_thread: PhantomData,
    }
}

/// Only the runtime a panic came from can catch it, so this can't be left to the hook.
pub(crate) fn guard(log: Log, run: impl FnOnce() -> Status) -> Status {
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|payload| {
        if !LOGGED.replace(false) {
            log.error(format!("panicked: {}", message(&*payload)));
        }
        // Dropping a payload may panic again
        std::mem::forget(payload);
        abi::PANICKED
    })
}
