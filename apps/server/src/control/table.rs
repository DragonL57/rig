//! The arrows of the state table: which actions admit which next state, and why the rest are
//! refused. The model suggests; this table decides.

use super::{Action, State};

/// The next state after `action` from `state`, or the reason the arrow does not exist.
pub(super) fn admit(state: State, action: Action) -> Result<State, &'static str> {
    match (state, action) {
        (State::Plan, Action::Read | Action::Other) => Ok(State::Plan),
        (State::Plan, Action::Change) => Ok(State::Act),
        // A baseline check is allowed while planning; changes still need to go through `Act`.
        (State::Plan, Action::Check) => Ok(State::Check),
        (State::Act, Action::Read | Action::Change | Action::Other) => Ok(State::Act),
        (State::Act, Action::Check) => Ok(State::Check),
        (State::Check, Action::Read | Action::Check | Action::Other) => Ok(State::Check),
        (State::Check, Action::Change) => Ok(State::Act),
        (State::AwaitPerson, Action::Read | Action::Change | Action::Check | Action::Other) => {
            Err("waiting for a person: nothing may run")
        }
    }
}
