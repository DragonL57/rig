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
        (State::Plan, Action::Finish) => {
            Err("a change outside the workspace is not allowed while planning")
        }
        (State::Act, Action::Read | Action::Change | Action::Other) => Ok(State::Act),
        (State::Act, Action::Check) => Ok(State::Check),
        (State::Act, Action::Finish) => Err("a change outside the workspace needs a check first"),
        (State::Check, Action::Read | Action::Check | Action::Other) => Ok(State::Check),
        (State::Check, Action::Change) => Ok(State::Act),
        (State::Check, Action::Finish) => Ok(State::Done),
        (
            State::AwaitPerson,
            Action::Read | Action::Change | Action::Check | Action::Finish | Action::Other,
        ) => Err("waiting for a person: nothing may run"),
        (
            State::Done,
            Action::Read | Action::Change | Action::Check | Action::Finish | Action::Other,
        ) => Err("the task has ended: nothing may run"),
    }
}
