//! What is possible now, so that nobody is offered what the phone would refuse. The same rules as in `phone`.
use device_api::Device;
use phone_api::{Presence, ShownCall, ShownState, Snapshot};

fn is_here(shown: &Snapshot, device: Device) -> bool {
    shown.devices.get(device) == Presence::Here
}

fn any(shown: &Snapshot, state: impl Fn(ShownState) -> bool) -> bool {
    shown.calls.iter().any(|call| state(call.state))
}

fn is_ringing(state: ShownState) -> bool {
    state == ShownState::RingingHere
}

fn is_going_out(state: ShownState) -> bool {
    matches!(state, ShownState::Starting | ShownState::RingingThere)
}

fn is_active(state: ShownState) -> bool {
    matches!(state, ShownState::Active { .. })
}

fn is_on_hold(state: ShownState) -> bool {
    matches!(state, ShownState::OnHold { .. })
}

/// One active and one on hold is all a network can do.
fn is_full(shown: &Snapshot) -> bool {
    any(shown, is_active) && any(shown, is_on_hold)
}

/// Call somebody. This screen offers it only while there is no call.
pub fn dial(shown: &Snapshot) -> bool {
    is_here(shown, Device::Calls) && shown.calls.is_empty()
}

pub fn answer(shown: &Snapshot, call: &ShownCall) -> bool {
    is_ringing(call.state) && !any(shown, is_going_out) && !is_full(shown)
}

pub fn hold(shown: &Snapshot, call: &ShownCall) -> bool {
    is_active(call.state) && !any(shown, is_ringing) && !is_full(shown)
}

pub fn resume(shown: &Snapshot, call: &ShownCall) -> bool {
    is_on_hold(call.state) && !any(shown, is_ringing) && !any(shown, is_going_out)
}

pub fn tone(call: &ShownCall) -> bool {
    is_active(call.state)
}

/// Send a text, also once more.
pub fn send(shown: &Snapshot) -> bool {
    is_here(shown, Device::Texts)
}
