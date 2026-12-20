// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The rules of one BCP-008 status monitor, as the specification gives them (BCP-008-01 receivers, BCP-008-02
//! senders). The rules apply to the raw readings that the generator takes:
//!
//! - Activation (the item becomes active): the statuses that can be Inactive go directly to Healthy. A less healthy
//!   status waits for statusReportingDelay (3 s, if not set). With autoResetCountersAndMessages (on by default), each
//!   counter and message is reset.
//! - After that, a status that becomes worse shows at once. A status that becomes better must stay better for the
//!   delay first.
//! - Deactivation: overall and the statuses that can be Inactive become Inactive at once.
//! - A transition counter counts each step to a less healthy status (not to or from Inactive / NotUsed).
//! - overallStatus is the least healthy domain (link AllUp/SomeDown/AllDown as Healthy/PartiallyHealthy/Unhealthy;
//!   Inactive and NotUsed do not count). Its message gives the cause, and "Previously: …" after the recovery.
//!
//! Why a separate file: the rules are one job, with no input or output, so that the tests can step them in time. Used by generator.rs
//! and sample.rs (the readings) and lib.rs (Set, the methods, the forces).

use serde_json::{json, Map, Value};

/// Status 0: Inactive in NcOverallStatus, NcConnectionStatus, NcTransmissionStatus, NcStreamStatus and NcEssenceStatus;
/// NotUsed in NcSynchronizationStatus. NcLinkStatus has no 0 (1 AllUp, 2 SomeDown, 3 AllDown).
///
/// Why: all BCP-008 status enums share these numbers.
pub const INACTIVE: u8 = 0;
/// Status 1: Healthy (AllUp for the link). Why: see INACTIVE.
pub const HEALTHY: u8 = 1;
/// Status 2: PartiallyHealthy (SomeDown for the link). Why: see INACTIVE.
pub const PARTIAL: u8 = 2;
/// Status 3: Unhealthy (AllDown for the link). Why: see INACTIVE.
pub const UNHEALTHY: u8 = 3;

/// The kind of monitor: the class that IS-12 serves it as. Why: the class sets the domains and the properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// NcReceiverMonitor [1, 2, 2, 1].
    Receiver,
    /// NcSenderMonitor [1, 2, 2, 2].
    Sender,
    /// NcStatusMonitor [1, 2, 2]: overall only (a Tap module, a rack).
    Status,
}

impl Class {
    /// Gives the class id as JSON (JavaScript Object Notation). Why: IS-12 and the face show the class id.
    pub fn id(self) -> Value {
        match self {
            Class::Receiver => json!([1, 2, 2, 1]),
            Class::Sender => json!([1, 2, 2, 2]),
            Class::Status => json!([1, 2, 2]),
        }
    }
    /// Gives the names of the domains, in property order (4p1 link, 4p4, 4p7 sync, 4p11).
    ///
    /// Why: a force names a domain, and the overall message names the domain at fault.
    pub fn domains(self) -> [&'static str; 4] {
        match self {
            Class::Sender => ["link", "transmission", "sync", "essence"],
            _ => ["link", "connection", "sync", "stream"],
        }
    }
}

/// How the numbers of a domain read. Why: Inactive and NotUsed are neutral, but a link has no neutral value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ladder {
    /// 0 Inactive … 3 Unhealthy.
    Activity,
    /// 1 AllUp … 3 AllDown (no Inactive).
    Link,
    /// 0 NotUsed … 3 Unhealthy.
    Sync,
}

/// The ladder of each domain, in property order. Why: step() reads each domain on its own ladder.
const LADDERS: [Ladder; 4] = [Ladder::Link, Ladder::Activity, Ladder::Sync, Ladder::Activity];

/// A reading: a status and its message. Why: the sampler and the forces give readings to the rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub status: u8,
    pub message: Option<String>,
}

impl Reading {
    /// Gives a reading. Why: a short form for the sampler and the forces.
    pub fn new(status: u8, message: impl Into<Option<String>>) -> Reading {
        Reading { status, message: message.into() }
    }
    /// Gives a Healthy reading with no message. Why: most domains are Healthy.
    pub fn ok() -> Reading {
        Reading::new(HEALTHY, None)
    }
}

/// What the generator read for one monitor at this moment. Why: Machine::step takes it.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    /// Active, as IS-05 master_enable (a receiver with something routed, a flow that is written, a module with a device on).
    pub active: bool,
    /// link, connection | transmission, sync, stream | essence (receiver / sender). For a Status monitor, only [1] counts.
    pub domains: [Reading; 4],
    pub sync_source: Option<String>,
    /// The lost / late packet counters (receiver) and transmission error counters (sender): totals since the Tap started.
    pub lost: Vec<(String, u64)>,
    pub late: Vec<(String, u64)>,
}

/// The state of one domain between readings. Why: a better status must wait for the delay.
#[derive(Clone, Debug, Default)]
struct Domain {
    status: u8,
    message: Option<String>,
    counter: u64,
    /// A better status that waits for the delay: (status, since).
    pending: Option<(u8, f64)>,
}

/// The state of one monitor between readings.
///
/// Why: the BCP-008 rules depend on the time since activation and on the last status.
#[derive(Clone, Debug)]
pub struct Machine {
    pub class: Class,
    pub delay: u32,
    pub auto_reset: bool,
    active: bool,
    activated: f64,
    overall: Domain,
    domains: [Domain; 4],
    sync_source: Option<String>,
    lost: Vec<(String, u64)>,
    late: Vec<(String, u64)>,
    /// The counters at the last reset. The served counters subtract them.
    base: Vec<(String, u64)>,
}

/// Tells if a status is neutral (Inactive or NotUsed) on its ladder. Why: a neutral status is not a fault.
fn neutral(status: u8, ladder: Ladder) -> bool {
    ladder != Ladder::Link && status == INACTIVE
}

/// Gives the message with "Previously: " in front, once. Why: BCP-008 keeps the cause after a recovery.
fn previously(message: &Option<String>) -> Option<String> {
    message.as_ref().map(|text| if text.starts_with("Previously: ") { text.clone() } else { format!("Previously: {text}") })
}

impl Machine {
    /// Gives a new, inactive monitor state. Why: the generator makes one for each new monitor.
    pub fn new(class: Class, delay: u32, auto_reset: bool) -> Machine {
        let mut domains: [Domain; 4] = Default::default();
        domains[0].status = HEALTHY;
        Machine { class, delay, auto_reset, active: false, activated: 0.0, overall: Domain::default(), domains, sync_source: None, lost: Vec::new(), late: Vec::new(), base: Vec::new() }
    }

    /// Tells if the monitor is active. Why: the face and IS-12 show it.
    pub fn active(&self) -> bool {
        self.active
    }

    /// Sets each counter and message back to nothing.
    ///
    /// Why: ResetCountersAndMessages, RESET on the face, and an activation with autoReset call it.
    pub fn reset(&mut self) {
        self.overall.message = None;
        self.overall.counter = 0;
        for domain in &mut self.domains {
            domain.message = None;
            domain.counter = 0;
        }
        self.base = self.lost.iter().chain(self.late.iter()).map(|(name, value)| (name.clone(), *value)).collect();
    }

    /// Moves one domain toward `reading` by the rules: worse at once, better after the delay, Healthy just after activation.
    ///
    /// Why: each domain and the overall status of a Status monitor follow the same rules.
    fn step_domain(domain: &mut Domain, reading: &Reading, ladder: Ladder, now: f64, delay: f64, grace: bool) {
        let (current, want) = (domain.status, reading.status);
        let apply = |domain: &mut Domain, status: u8| {
            let worse = status > domain.status;
            if worse && !neutral(domain.status, ladder) && !neutral(status, ladder) {
                domain.counter += 1;
            }
            if status == HEALTHY || neutral(status, ladder) {
                domain.message = previously(&domain.message);
            } else if reading.message.is_some() {
                domain.message = reading.message.clone();
            }
            domain.status = status;
            domain.pending = None;
        };
        if want == current {
            domain.pending = None;
            if want > HEALTHY && reading.message.is_some() && !neutral(want, ladder) {
                domain.message = reading.message.clone();
            }
            return;
        }
        // Just activated: a status that can be Inactive shows Healthy. A worse status waits.
        if grace && ladder == Ladder::Activity && want > HEALTHY {
            if current != HEALTHY {
                apply(domain, HEALTHY);
            }
            return;
        }
        let worse = neutral(current, ladder) && !neutral(want, ladder) || want > current && !neutral(want, ladder);
        if worse || delay <= 0.0 {
            apply(domain, want);
            return;
        }
        match domain.pending {
            Some((pending_status, since)) if pending_status == want => {
                if now - since >= delay {
                    apply(domain, want);
                }
            }
            _ => domain.pending = Some((want, now)),
        }
    }

    /// Takes a reading at `now` (seconds): activation, deactivation, each domain, then the overall status.
    ///
    /// Why: the generator calls it for each monitor after each reading.
    pub fn step(&mut self, raw: &Raw, now: f64) {
        let delay = self.delay as f64;
        if raw.active && !self.active {
            // Activation.
            self.active = true;
            self.activated = now;
            if self.auto_reset {
                self.lost = raw.lost.clone();
                self.late = raw.late.clone();
                self.reset();
            }
            for (domain, ladder) in self.domains.iter_mut().zip(LADDERS) {
                if ladder == Ladder::Activity {
                    domain.status = HEALTHY;
                    domain.pending = None;
                }
            }
            self.overall.status = HEALTHY;
            self.overall.pending = None;
        } else if !raw.active && self.active {
            // Deactivation: at once, with no delay.
            self.active = false;
            for (domain, ladder) in self.domains.iter_mut().zip(LADDERS) {
                if ladder == Ladder::Activity {
                    domain.status = INACTIVE;
                    domain.pending = None;
                }
            }
            self.overall.status = INACTIVE;
            self.overall.pending = None;
        }
        self.lost = raw.lost.clone();
        self.late = raw.late.clone();
        self.sync_source = raw.sync_source.clone();
        let grace = self.active && now - self.activated < delay;
        if self.class == Class::Status {
            if self.active {
                Self::step_domain(&mut self.overall, &raw.domains[1], Ladder::Activity, now, delay, grace);
            }
            return;
        }
        for (domain_index, ladder) in LADDERS.iter().enumerate() {
            // Link and sync are read when active and when not active. The others only while active.
            if *ladder == Ladder::Activity && !self.active {
                continue;
            }
            Self::step_domain(&mut self.domains[domain_index], &raw.domains[domain_index], *ladder, now, delay, grace);
        }
        if !self.active {
            return;
        }
        // Overall: the least healthy domain.
        let worst = self.domains.iter().zip(LADDERS).filter(|(domain, ladder)| !neutral(domain.status, *ladder)).map(|(domain, _)| domain.status).max().unwrap_or(HEALTHY);
        let why: Vec<String> = self
            .domains
            .iter()
            .zip(self.class.domains())
            .filter(|(domain, _)| domain.status == worst && worst > HEALTHY)
            .map(|(domain, name)| format!("{name}: {}", domain.message.clone().unwrap_or_else(|| "unhealthy".into())))
            .collect();
        let overall = &mut self.overall;
        if worst > overall.status && overall.status != INACTIVE {
            overall.counter += 1;
        }
        if worst > HEALTHY {
            overall.message = Some(why.join("; "));
        } else if overall.status > HEALTHY {
            overall.message = previously(&overall.message);
        }
        overall.status = worst;
    }

    /// Gives the counters as NcCounter JSON, less the values at the last reset. Why: the counter methods give them.
    fn counters(&self, list: &[(String, u64)]) -> Value {
        json!(list
            .iter()
            .map(|(name, value)| {
                let base_value = self.base.iter().find(|(base_name, _)| base_name == name).map(|(_, base_value)| *base_value).unwrap_or(0);
                json!({"name": name, "value": value.saturating_sub(base_value), "description": null})
            })
            .collect::<Vec<_>>())
    }

    /// Gives the lost packet counters (receiver) or transmission error counters (sender).
    ///
    /// Why: GetLostPacketCounters and GetTransmissionErrorCounters.
    pub fn lost_counters(&self) -> Value {
        self.counters(&self.lost)
    }
    /// Gives the late packet counters. Why: GetLatePacketCounters.
    pub fn late_counters(&self) -> Value {
        self.counters(&self.late)
    }

    /// Gives the properties by id ("3p1" …), as IS-12 serves them. Why: IS-12 Get and the monitor rows read them.
    pub fn properties(&self) -> Map<String, Value> {
        let mut properties = Map::new();
        properties.insert("3p1".into(), json!(self.overall.status));
        properties.insert("3p2".into(), json!(self.overall.message));
        properties.insert("3p3".into(), json!(self.delay));
        if self.class == Class::Status {
            return properties;
        }
        for (domain_index, domain) in self.domains.iter().enumerate() {
            let base = [1, 4, 7, 11][domain_index];
            properties.insert(format!("4p{base}"), json!(domain.status));
            properties.insert(format!("4p{}", base + 1), json!(domain.message));
            properties.insert(format!("4p{}", base + 2), json!(domain.counter));
        }
        properties.insert("4p10".into(), json!(self.sync_source));
        properties.insert("4p14".into(), json!(self.auto_reset));
        properties
    }

    /// Gives the traffic lights by name: {overall, link, connection|transmission, sync, stream|essence}, each
    /// {status, message, counter}.
    ///
    /// Why: the face reads names, not property ids.
    pub fn lights(&self) -> Value {
        let mut lights = Map::new();
        lights.insert("overall".into(), json!({"status": self.overall.status, "message": self.overall.message, "counter": self.overall.counter}));
        if self.class != Class::Status {
            for (domain, name) in self.domains.iter().zip(self.class.domains()) {
                lights.insert(name.into(), json!({"status": domain.status, "message": domain.message, "counter": domain.counter, "waiting": domain.pending.map(|pending| pending.0)}));
            }
            lights.insert("syncSource".into(), json!(self.sync_source));
        }
        Value::Object(lights)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(active: bool, connection: u8) -> Raw {
        Raw { active, domains: [Reading::new(1, None), Reading::new(connection, Some("lost: A".into())), Reading::new(0, None), Reading::ok()], ..Default::default() }
    }

    #[test]
    fn activation_grace_then_worse_at_once_better_after_the_delay() {
        let mut machine = Machine::new(Class::Receiver, 3, true);
        machine.step(&raw(false, 1), 0.0);
        assert_eq!(machine.properties()["3p1"], 0);
        // Activated Unhealthy: Healthy for the delay.
        machine.step(&raw(true, 3), 10.0);
        assert_eq!(machine.properties()["4p4"], 1);
        machine.step(&raw(true, 3), 12.9);
        assert_eq!(machine.properties()["4p4"], 1);
        // After the delay: worse at once.
        machine.step(&raw(true, 3), 13.1);
        assert_eq!((machine.properties()["4p4"].clone(), machine.properties()["3p1"].clone()), (json!(3), json!(3)));
        assert_eq!(machine.properties()["4p6"], 1);
        assert_eq!(machine.properties()["3p2"], "connection: lost: A");
        // Better: held for 3 status_machine.
        machine.step(&raw(true, 1), 20.0);
        assert_eq!(machine.properties()["4p4"], 3);
        machine.step(&raw(true, 1), 23.0);
        assert_eq!(machine.properties()["4p4"], 1);
        assert_eq!(machine.properties()["4p5"], "Previously: lost: A");
        assert_eq!(machine.properties()["3p1"], 1);
        assert_eq!(machine.properties()["3p2"], "Previously: connection: lost: A");
        // Deactivation: Inactive at once. The counter does not change.
        machine.step(&raw(false, 3), 24.0);
        assert_eq!((machine.properties()["3p1"].clone(), machine.properties()["4p4"].clone(), machine.properties()["4p6"].clone()), (json!(0), json!(0), json!(1)));
        // Activation again: autoReset clears the counters and the messages.
        machine.step(&raw(true, 1), 30.0);
        assert_eq!((machine.properties()["4p6"].clone(), machine.properties()["4p5"].clone()), (json!(0), Value::Null));
    }

    #[test]
    fn delay_zero_and_link_and_status_class() {
        let mut machine = Machine::new(Class::Sender, 0, false);
        let mut raw_reading = raw(true, 1);
        machine.step(&raw_reading, 0.0);
        raw_reading.domains[0] = Reading::new(3, Some("eth0 down".into()));
        machine.step(&raw_reading, 1.0);
        assert_eq!((machine.properties()["4p1"].clone(), machine.properties()["3p1"].clone()), (json!(3), json!(3)));
        raw_reading.domains[0] = Reading::new(1, None);
        machine.step(&raw_reading, 1.5);
        assert_eq!(machine.properties()["4p1"], 1);
        assert_eq!(machine.properties()["4p14"], false);
        let mut status_machine = Machine::new(Class::Status, 3, true);
        let mut raw_reading = Raw { active: true, ..Default::default() };
        raw_reading.domains[1] = Reading::new(2, Some("2 alarms".into()));
        status_machine.step(&raw_reading, 0.0);
        assert_eq!(status_machine.properties()["3p1"], 1);
        status_machine.step(&raw_reading, 3.5);
        assert_eq!(status_machine.properties()["3p1"], 2);
        assert!(status_machine.properties().get("4p1").is_none());
    }

    #[test]
    fn counters_reset() {
        let mut machine = Machine::new(Class::Receiver, 3, true);
        let mut raw_reading = raw(true, 1);
        raw_reading.lost = vec![("A".into(), 5)];
        machine.step(&raw_reading, 0.0);
        assert_eq!(machine.lost_counters()[0]["value"], 0);
        raw_reading.lost = vec![("A".into(), 7)];
        machine.step(&raw_reading, 1.0);
        assert_eq!(machine.lost_counters()[0]["value"], 2);
        machine.reset();
        assert_eq!(machine.lost_counters()[0]["value"], 0);
    }
}
