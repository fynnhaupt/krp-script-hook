//! What [`server_script!`](crate::server_script) puts between the hook and a server script.

use std::ffi::c_void;
use std::marker::PhantomData;

use super::abi::{
    self, Api, Call, Descriptor, Frame, Message, Question, ScriptId, ScriptMessage, Status, Str,
};
use super::{CommandCall, Context, Event, Script};
use crate::abi::{FAILED, OK};
use crate::runtime::{guard, log_panics};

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

/// # Safety
/// Only the hook may call this, with its functions and a place for the state.
unsafe extern "C" fn load<S: Script>(
    api: *const Api,
    id: ScriptId,
    state: *mut *mut c_void,
) -> Status {
    // SAFETY: the hook's functions stay as long as the server runs.
    let mut context = context(unsafe { &*api }, id, 0.0);
    let log = context.log();
    log_panics(log);
    guard(log, || match S::load(&mut context) {
        Ok(script) => {
            let api = context.api;
            let boxed = Box::new(State { script, api, id });
            // SAFETY: the hook passes a place for the pointer.
            unsafe { state.write(Box::into_raw(boxed).cast()) };
            OK
        }
        Err(error) => {
            log.error(error.to_string());
            FAILED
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
            context.elapsed = unsafe { &*data.cast::<Frame>() }.elapsed;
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
        } else if kind == Call::Message as u32 {
            // SAFETY: this kind comes with a message, whose parts are valid during the call.
            let (message, name, data) = unsafe {
                let message = &*data.cast::<Message>();
                (message, message.name.read(), message.data.read())
            };
            script.message(&mut context, &message.player, &name, &data);
        } else if kind == Call::Command as u32 {
            // SAFETY: this kind comes with a command, whose parts are valid during the call.
            let call = unsafe { read_command(&*data.cast()) };
            if let Err(error) = script.command(&mut context, &call) {
                let reason = error.to_string();
                // SAFETY: on the main thread, and the text lives until the call returns.
                unsafe { (api.refuse_command)(*id, call.player.id, Str::new(&reason)) };
            }
        } else if kind == Call::Applicant as u32 {
            // SAFETY: this kind comes with a question.
            let question = unsafe { &*data.cast::<Question>() };
            if let Some(refusal) = script.refuses(&context, &question.applicant) {
                // SAFETY: the hook has a place for the answer.
                unsafe { question.refusal.write(refusal) };
            }
        } else if kind == Call::ScriptMessage as u32 {
            // SAFETY: this kind comes with a message, whose parts are valid during the call.
            let (sender, name, data) = unsafe { (*data.cast::<ScriptMessage>()).read() };
            script.script_message(&mut context, &sender, &name, &data);
        }
        OK
    })
}

/// # Safety
/// The parts of the command must be valid.
unsafe fn read_command(call: &abi::CommandCall) -> CommandCall {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let values = std::slice::from_raw_parts(call.values, call.value_count);
        CommandCall {
            player: call.player,
            name: call.name.read(),
            values: values
                .iter()
                .map(|value| (value.name.read(), value.text.read()))
                .collect(),
        }
    }
}

fn context(api: &'static Api, script: ScriptId, elapsed: f32) -> Context {
    Context {
        api,
        script,
        elapsed,
        main_thread: PhantomData,
    }
}
