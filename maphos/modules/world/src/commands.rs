//! What `sim` and the controls can do to the world.
use crate::{GOOD, Link, SLOW, World, calls, people};
use device_api::{DateTime, Device, Millis, Network, Report, WallTime};
use sim_api::{
    ClockMode, Coverage, Live, SetClock, Situation, WorldCommand, WorldDone, WorldProblem,
};

/// Time ends here, after about 3000 years. So nothing can become due beyond the last number.
pub(crate) const END: Millis = Millis(100_000_000_000_000);

impl World {
    pub(crate) fn command(
        &mut self,
        link: Link,
        command: WorldCommand,
    ) -> Result<WorldDone, WorldProblem> {
        match command {
            WorldCommand::CallFrom { who } => {
                let number = people::number_of(&who).map_err(calls::nobody)?;
                self.reachable(Device::Calls)?;
                self.call_from(number)
            }
            WorldCommand::TextFrom { who, body } => {
                let number = people::number_of(&who).map_err(calls::nobody)?;
                self.text_from(number.ok_or(WorldProblem::HiddenText)?, body)
            }
            WorldCommand::OtherSide { who, does } => {
                self.other_side(calls::whom(who.as_ref())?, does)
            }
            WorldCommand::Battery { level } => {
                self.battery.level = level;
                self.battery_changed()
            }
            WorldCommand::Charging { on } => {
                self.battery.charging = on;
                self.battery_changed()
            }
            WorldCommand::Network(coverage) => {
                self.network = match coverage {
                    Coverage::None => Network::None,
                    Coverage::Slow => SLOW,
                    Coverage::Good => GOOD,
                    Coverage::Exactly(network) => network,
                };
                self.report(Report::Network(self.network));
                if self.network == Network::None {
                    self.lose_calls();
                }
                self.deliver_again();
                Ok(WorldDone::Network(self.network))
            }
            WorldCommand::TimeBy { by } => self.go_to(self.at.plus(by)),
            WorldCommand::TimeTo { at } => self.go_to(at),
            WorldCommand::TimeSkip { by } => self.skip(by),
            WorldCommand::SetClock(to) => {
                self.clock = self.new_clock(to).ok_or(WorldProblem::NoSuchTime)?;
                self.set_at = self.at;
                self.report(Report::ClockSet(self.clock));
                Ok(WorldDone::Clock(self.clock))
            }
            WorldCommand::Device { device, here } => {
                self.set_device(device, here);
                Ok(WorldDone::Device { device, here })
            }
            WorldCommand::Fault(fault) => {
                self.faults.set(fault);
                Ok(WorldDone::Faults(self.faults.all()))
            }
            WorldCommand::NoFaults => {
                self.faults.clear();
                Ok(WorldDone::Faults(self.faults.all()))
            }
            WorldCommand::Situation => Ok(WorldDone::Situation(self.situation())),
            WorldCommand::Watch => {
                self.watchers.insert(link);
                Ok(WorldDone::Situation(self.situation()))
            }
        }
    }

    fn reachable(&self, device: Device) -> Result<(), WorldProblem> {
        if !self.here(device) {
            return Err(WorldProblem::Missing(device));
        }
        if self.network == Network::None {
            Err(WorldProblem::NoNetwork)
        } else {
            Ok(())
        }
    }

    fn battery_changed(&mut self) -> Result<WorldDone, WorldProblem> {
        self.report(Report::Battery(self.battery));
        Ok(WorldDone::Battery(self.battery))
    }

    fn go_to(&mut self, target: Millis) -> Result<WorldDone, WorldProblem> {
        if self.mode == ClockMode::Real {
            return Err(WorldProblem::ClockIsReal);
        }
        if target < self.at {
            return Err(WorldProblem::Passed { at: self.at });
        }
        if target > END {
            return Err(WorldProblem::NoSuchTime);
        }
        self.go_on(target);
        Ok(WorldDone::Time {
            at: self.at,
            target,
            clock: self.clock(),
        })
    }

    fn skip(&mut self, by: Millis) -> Result<WorldDone, WorldProblem> {
        let target = self.at.plus(by);
        if target > END {
            return Err(WorldProblem::NoSuchTime);
        }
        self.pass(target);
        if self.mode == ClockMode::Real {
            self.skipped = self.skipped.plus(by);
        }
        Ok(WorldDone::Time {
            at: target,
            target,
            clock: self.clock(),
        })
    }

    fn new_clock(&self, to: SetClock) -> Option<WallTime> {
        let now = self.clock();
        let local = match to {
            SetClock::Exactly(time) => return Some(time),
            SetClock::Local(local) => local,
            SetClock::TimeOfDay { hour, minute } => DateTime {
                hour,
                minute,
                second: 0,
                ..now.local()
            },
        };
        WallTime::from_local(local, now.offset_minutes()).ok()
    }

    fn set_device(&mut self, device: Device, here: bool) {
        if here == self.here(device) {
            self.ignore("the device was like this already");
        } else if here {
            self.missing.remove(&device);
            self.report(Report::Here(device));
        } else {
            match device {
                Device::Calls => self.lose_calls(),
                Device::Texts | Device::Battery | Device::Network | Device::Time => {}
            }
            self.missing.insert(device);
            self.report(Report::Gone(device));
        }
        self.deliver_again();
    }

    pub(crate) fn situation(&self) -> Situation {
        let live = |call: device_api::Call| Live {
            with: people::name_of(call.number.as_ref()),
            call,
        };
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Situation {
            at: self.at,
            mode: self.mode,
            clock: self.clock(),
            battery: self.battery,
            network: self.network,
            missing: self.missing.iter().copied().collect(),
            calls: self.calls.all().into_iter().map(live).collect(),
            texts_waiting: count(self.texts.on_their_way()),
            texts_sent: self.texts.latest_sent(),
            faults: self.faults.all(),
            phones: count(self.phones.len()),
            people: people::people(),
        }
    }
}
