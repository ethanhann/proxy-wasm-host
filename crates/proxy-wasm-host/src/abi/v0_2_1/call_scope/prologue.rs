//! The checks and the call every callback method shares.

use wasmtime::{WasmParams, WasmResults};

use crate::Error;
use crate::abi::v0_2_1::AbiAccess;
use crate::abi::v0_2_1::EntryFacts;
use crate::abi::v0_2_1::GuestError;
use crate::abi::v0_2_1::guest::Select;
use crate::abi::v0_2_1::{
    Callback, ContextId, ContextProblem, ContextState, ContextType, Guest, StreamKind,
};

fn problem(context: ContextId, problem: ContextProblem) -> GuestError {
    GuestError::Context {
        id: context,
        problem,
    }
}

pub(super) fn require(guest: &Guest, context: ContextId) -> Result<ContextType, GuestError> {
    guest
        .context_type(context)
        .ok_or_else(|| problem(context, ContextProblem::Unknown))
}

pub(super) fn require_root(guest: &Guest, context: ContextId) -> Result<(), GuestError> {
    match require(guest, context)? {
        ContextType::Root => Ok(()),
        ContextType::Stream => Err(problem(context, ContextProblem::NotRoot)),
    }
}

/// The facts of `context` from one search of the table, or `None` for a
/// context the table does not hold.
pub(super) fn lookup_facts(guest: &Guest, context: ContextId) -> Option<EntryFacts> {
    guest.instance().state().abi().contexts().facts(context)
}

/// The facts of a context the table holds, or [`ContextProblem::Unknown`]
/// when the table does not hold it.
pub(super) fn require_known(
    context: ContextId,
    facts: Option<EntryFacts>,
) -> Result<EntryFacts, GuestError> {
    facts.ok_or_else(|| problem(context, ContextProblem::Unknown))
}

/// Refuses a context that is not a stream context.
pub(super) fn require_stream(context: ContextId, facts: EntryFacts) -> Result<(), GuestError> {
    match facts.context_type {
        ContextType::Stream => Ok(()),
        ContextType::Root => Err(problem(context, ContextProblem::NotStream)),
    }
}

pub(super) fn require_done(context: ContextId, facts: EntryFacts) -> Result<(), GuestError> {
    match facts.state {
        ContextState::Done => Ok(()),
        _ => Err(problem(context, ContextProblem::NotDone)),
    }
}

pub(super) fn require_deletable(
    guest: &Guest,
    context: ContextId,
    facts: EntryFacts,
) -> Result<(), GuestError> {
    require_done(context, facts)?;
    if facts.context_type == ContextType::Root
        && guest
            .instance()
            .state()
            .abi()
            .contexts()
            .has_streams_under(context)
    {
        return Err(problem(context, ContextProblem::HasChildren));
    }
    Ok(())
}

/// Refuses a stream callback of the family that `context` does not serve.
///
/// A guest decides the family of a stream context inside its own SDK, and
/// both SDKs panic on a callback of the other family, so the crate refuses
/// the callback before the guest runs.
/// The family is recorded when a callback reaches the guest, which
/// [`run_stream`] does.
pub(super) fn require_stream_kind(
    context: ContextId,
    facts: EntryFacts,
    kind: StreamKind,
) -> Result<(), GuestError> {
    match facts.stream_kind {
        Some(recorded) if recorded != kind => Err(problem(
            context,
            ContextProblem::WrongStreamKind {
                recorded,
                attempted: kind,
            },
        )),
        _ => Ok(()),
    }
}

pub(super) fn accepted(guest: &Guest, context: ContextId) -> Result<(), GuestError> {
    let contexts = guest.instance().state().abi().contexts();
    match contexts.rejection_of(context) {
        None => Ok(()),
        Some(callback @ Callback::VmStart) => Err(GuestError::GuestRejected {
            callback,
            root: contexts.vm_rejected().unwrap_or(context),
        }),
        Some(callback) => Err(GuestError::GuestRejected {
            callback,
            root: contexts.root_of(context).unwrap_or(context),
        }),
    }
}

pub(super) fn vm_accepted(guest: &Guest) -> Result<(), GuestError> {
    match guest.instance().state().abi().contexts().vm_rejected() {
        Some(root) => Err(GuestError::GuestRejected {
            callback: Callback::VmStart,
            root,
        }),
        None => Ok(()),
    }
}

pub(super) fn wire_u32(value: u32) -> Result<i32, Error> {
    i32::try_from(value).map_err(|_| Error::ValueTooLarge {
        size: value as usize,
    })
}

/// A byte length in the form the ABI gives a guest.
pub(super) fn wire_size(len: usize) -> Result<i32, Error> {
    i32::try_from(len).map_err(|_| Error::ValueTooLarge { size: len })
}

pub(super) fn boolean(callback: Callback, value: i32) -> Result<bool, GuestError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        value => Err(GuestError::UnexpectedReturn { callback, value }),
    }
}

/// Sets the effective context and the current callback, calls the guest or
/// takes the default, and clears the current callback on return.
///
/// A panic inside the call leaves the current callback set, which is how
/// the scope knows that the callback did not return.
pub(super) fn run<P: WasmParams, R: WasmResults>(
    guest: &mut Guest,
    context: ContextId,
    callback: Callback,
    select: Select<P, R>,
    params: P,
    default: R,
) -> Result<R, Error> {
    guest
        .instance_mut()
        .state_mut()
        .abi_mut()
        .contexts_mut()
        .set_effective(context);
    call_with_callback(guest, callback, select, params, default)
}

/// Records the family of a stream context and then runs as [`run`] does.
///
/// The first callback that reaches the guest fills the family.
pub(super) fn run_stream<P: WasmParams, R: WasmResults>(
    guest: &mut Guest,
    context: ContextId,
    kind: StreamKind,
    callback: Callback,
    select: Select<P, R>,
    params: P,
    default: R,
) -> Result<R, Error> {
    guest
        .instance_mut()
        .state_mut()
        .abi_mut()
        .contexts_mut()
        .enter_stream(context, kind);
    call_with_callback(guest, callback, select, params, default)
}

fn call_with_callback<P: WasmParams, R: WasmResults>(
    guest: &mut Guest,
    callback: Callback,
    select: Select<P, R>,
    params: P,
    default: R,
) -> Result<R, Error> {
    guest
        .instance_mut()
        .state_mut()
        .abi_mut()
        .set_current_callback(Some(callback));
    let result = guest.call_callback(select, params, default);
    guest
        .instance_mut()
        .state_mut()
        .abi_mut()
        .set_current_callback(None);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_the_abi_can_carry_converts_to_the_wire_form() {
        // Arrange
        let lengths = [0, 6, usize::try_from(i32::MAX).unwrap()];

        // Act
        let results = lengths.map(wire_size);

        // Assert
        assert_eq!(results[0].as_ref().unwrap(), &0);
        assert_eq!(results[1].as_ref().unwrap(), &6);
        assert_eq!(results[2].as_ref().unwrap(), &i32::MAX);
    }

    #[test]
    fn a_length_above_the_wire_form_is_too_large() {
        // Arrange
        let length = usize::try_from(i32::MAX).unwrap() + 1;

        // Act
        let result = wire_size(length);

        // Assert
        assert!(matches!(result, Err(Error::ValueTooLarge { size }) if size == length));
    }
}
