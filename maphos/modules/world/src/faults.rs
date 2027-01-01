//! Which requests go wrong.
use alloc::vec::Vec;
use device_api::Request;
use sim_api::{Fault, FaultKind, FaultOn};

/// At most one fault for each device and each kind of request.
#[derive(Clone, Debug, Default)]
pub(crate) struct Faults(Vec<Fault>);

impl Faults {
    pub fn all(&self) -> Vec<Fault> {
        self.0.clone()
    }

    pub fn set(&mut self, fault: Fault) {
        self.0.retain(|old| old.on != fault.on);
        if fault.times != Some(0) {
            self.0.push(fault);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The fault that this request runs into. Counts it.
    pub fn meets(&mut self, request: &Request) -> Option<FaultKind> {
        let single = FaultOn::Request(request.kind());
        let all = request.device().map(FaultOn::Device);
        let place = self
            .0
            .iter()
            .position(|f| f.on == single)
            .or_else(|| self.0.iter().position(|f| Some(f.on) == all))?;
        let fault = self.0.get_mut(place)?;
        let kind = fault.kind;
        if let Some(times) = &mut fault.times {
            *times = times.saturating_sub(1);
            if *times == 0 {
                self.0.remove(place);
            }
        }
        Some(kind)
    }
}
