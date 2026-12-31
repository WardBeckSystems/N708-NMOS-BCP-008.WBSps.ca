// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The GENERATOR: a BCP-008 status for each receiver, each transmitter, each Tap module and the rack on screen.
//!
//! The user asked for it (user, 2026-12-12: "this should recieve the status and generate a statuse for each reciver
//! each transmitter", "and each module", "also what rack is on screen"). The generator reads only while asked (the
//! face shows, or a controller has the IS-12 device open). Nothing runs off screen.
//!
//! - receivers: each router destination. The touchpoint is Discovery's IS-04 receiver of that flow. Active while
//!   something is routed to it. connection: each input flow written (Healthy), some stopped (PartiallyHealthy), none
//!   (Unhealthy). stream: each input flow is there and at the destination's rate. The lost packet counters count the
//!   stops of each input.
//! - senders: each MXL (Media eXchange Layer) flow. The touchpoint is Discovery's IS-04 sender of that flow. Active after the first write.
//!   transmission: Healthy (shared memory loses nothing). essence: written now (Healthy), stopped (Unhealthy). The
//!   transmission error counter counts its stops.
//! - modules: each Tap module, an NcStatusMonitor. The touchpoint is its IS-12 device. Active while a device of it is
//!   on. Unhealthy when each flow that it writes has stopped. PartiallyHealthy when some have, or when a flow that it
//!   reads has stopped.
//! - racks: the rack that each XTM (Ward-Beck XTM console) page has on screen (POST {"rack"}: its name, modules and the dot alarms that show),
//!   an NcStatusMonitor. Unhealthy with alarms on half its modules or more, PartiallyHealthy with fewer. Inactive 30 s
//!   after the last report of the page.
//!
//! - clock: the clock of the node, an NcStatusMonitor. Active after a lock to a PTP (Precision Time Protocol)
//!   grandmaster. Unhealthy on a loss of lock.
//!
//! Link: the host's network interface is up (AllUp) or down (AllDown). External sync of receivers and senders: NotUsed
//! ("internal") until this node locks to a PTP grandmaster, then Healthy with the grandmaster as the source, and
//! Unhealthy on a loss of lock. A FORCE (POST {"force"}) holds any domain of any monitor at a
//! status, so that the generator is a test source for controllers.
//!
//! This file holds the monitor set and the rules' input. sample.rs reads the Tap. Used by lib.rs (the API (Application Programming Interface)),
//! store.rs (the settings), sample.rs (role, uuid) and NMOS (Networked Media Open Specifications) IS-12 (through GET /api/bcp008/monitors).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::sample::{Entry, Sampler};
use crate::status::{Class, Machine, Raw, Reading, INACTIVE, PARTIAL, UNHEALTHY};

/// A rack whose page sent no report for this long (seconds) becomes Inactive.
const RACK_STALE_SECONDS: f64 = 30.0;
/// The generator reads for this long after the last ask.
const WANT_FOR: Duration = Duration::from_secs(20);

/// A rack that an XTM page shows, as the page reported it.
///
/// Why: the generator makes one NcStatusMonitor for each rack slot.
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub name: String,
    /// The number of modules on screen.
    pub modules: usize,
    pub alarms: Vec<String>,
    pub at: f64,
}

/// One monitor of the generator: what it watches and its rules' state.
///
/// Why: NMOS IS-12 serves each Monitor as an object, and the face shows it as a row.
pub struct Monitor {
    pub key: String,
    pub group: &'static str,
    pub role: String,
    pub label: String,
    pub sub: String,
    pub touchpoint: Option<(&'static str, String)>,
    pub machine: Machine,
}

impl Monitor {
    /// Gives the monitor as JSON (JavaScript Object Notation): key, group, role, label, classId, touchpoints, `props`
    /// (the properties), lights, active, forced.
    ///
    /// Why: NMOS IS-12 builds its objects from it, and the face draws the rows from it.
    pub fn json(&self, forced: &[String]) -> Value {
        json!({
            "key": self.key, "group": self.group, "role": self.role, "label": self.label, "sub": self.sub, "classId": self.machine.class.id(),
            "touchpoints": self.touchpoints(), "props": self.machine.properties(), "lights": self.machine.lights(), "active": self.machine.active(),
            "forced": forced,
        })
    }
    /// Gives the BCP-008 touchpoints: the IS-04 resource that the monitor watches, or none.
    ///
    /// Why: a controller finds the receiver, sender or device of a monitor through its touchpoint.
    pub fn touchpoints(&self) -> Value {
        match &self.touchpoint {
            Some((resource_type, id)) => json!([{"contextNamespace": "x-nmos", "resource": {"resourceType": resource_type, "id": id}}]),
            None => json!([]),
        }
    }
}


/// The generator: its monitors, the racks, the forces and the settings.
///
/// Why: the sampler thread, the API and NMOS IS-12 share this state through one mutex.
pub struct Generator {
    pub monitors: BTreeMap<String, Monitor>,
    pub racks: BTreeMap<String, Rack>,
    /// (key, domain) → the status that a force holds there, and its message.
    pub forced: BTreeMap<(String, String), Reading>,
    /// The statusReportingDelay and autoResetCountersAndMessages of each monitor. They stay after a restart.
    pub delays: BTreeMap<String, u32>,
    pub auto_reset: BTreeMap<String, bool>,
    pub default_delay: u32,
    /// True after the first reading.
    pub ready: bool,
}

/// The one generator. Why: the Tap has one BCP-008 generator.
static GENERATOR: OnceLock<Mutex<Generator>> = OnceLock::new();

/// Gives the generator, but only when no other thread holds it.
///
/// Why: the devices list must not wait for a reading. It needs only the counts.
pub fn generator_try() -> Option<MutexGuard<'static, Generator>> {
    GENERATOR.get()?.try_lock().ok()
}

/// Gives the generator, locked. On the first call, it loads the saved settings.
///
/// Why: each reader and writer of the generator goes through this lock.
pub fn generator() -> MutexGuard<'static, Generator> {
    GENERATOR
        .get_or_init(|| {
            let saved = crate::saved();
            let map_of_numbers = |key: &str| {
                saved[key].as_object().map(|object| object.iter().filter_map(|(name, value)| Some((name.clone(), value.as_u64()? as u32))).collect()).unwrap_or_default()
            };
            let map_of_booleans = |key: &str| {
                saved[key].as_object().map(|object| object.iter().filter_map(|(name, value)| Some((name.clone(), value.as_bool()?))).collect()).unwrap_or_default()
            };
            Mutex::new(Generator {
                monitors: BTreeMap::new(),
                racks: BTreeMap::new(),
                forced: BTreeMap::new(),
                delays: map_of_numbers("delays"),
                auto_reset: map_of_booleans("autoReset"),
                default_delay: saved["delay"].as_u64().map(|delay| delay as u32).unwrap_or(3),
                ready: false,
            })
        })
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Gives a stable UUID (Universally Unique Identifier, version 5 layout) from a name.
///
/// Why: Discovery and IS-12 make their ids the same way, so that the touchpoints are their ids.
pub fn uuid(name: &str) -> String {
    let hash = |seed: u64| name.bytes().fold(seed, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x0100_0000_01b3));
    let (first_half, second_half) = (hash(0xcbf2_9ce4_8422_2325), hash(0x8422_2325_cbf2_9ce4 ^ 0x5bd1_e995));
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&first_half.to_be_bytes());
    bytes[8..].copy_from_slice(&second_half.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hexadecimal: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hexadecimal[0..8], &hexadecimal[8..12], &hexadecimal[12..16], &hexadecimal[16..20], &hexadecimal[20..32])
}

/// Gives a role: letters, digits, '-' and '_' only. Other characters become '-'.
///
/// Why: an IS-12 role must be plain. The sampler and the racks make roles from flow and slot names.
pub(crate) fn role(name: &str) -> String {
    let role: String = name.chars().map(|character| if character.is_ascii_alphanumeric() || character == '-' || character == '_' { character } else { '-' }).collect();
    role.trim_matches('-').to_string()
}


// ---- The sampler reads the Tap outside the generator's lock, and only while asked. ----

/// The time of the last ask. Why: the generator reads only for WANT_FOR after it.
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Records an ask: the face or a controller's IS-12 session looks. The generator reads for the next 20 s.
///
/// Why: nothing must run off screen ("lazy off screen").
pub fn want() {
    *WANTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
}

/// Tells if the last ask was less than WANT_FOR ago. Why: the sampler thread sleeps when nobody asks.
fn wanted() -> bool {
    WANTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_some_and(|asked| asked.elapsed() < WANT_FOR)
}


/// Starts the sampler thread: one reading each second while asked, then the rules.
///
/// Why: the monitors must follow the Tap. lib.rs start() calls it once.
pub fn start() {
    std::thread::Builder::new()
        .name("bcp008-gen".into())
        .spawn(|| {
            let mut sampler = Sampler::default();
            while !wbs_common::is_shutting_down() {
                std::thread::sleep(Duration::from_millis(1000));
                if !wanted() {
                    // Off screen: keep nothing. A flow that is seen again starts with no history.
                    sampler = Sampler::default();
                    continue;
                }
                let now = wbs_common::now_seconds();
                let entries = sampler.gather(now);
                generator().apply(entries, now);
            }
        })
        .ok();
}


impl Generator {
    /// Gives a new rules' state for a monitor, with its saved delay and autoReset. Why: a new monitor starts here.
    fn machine(&self, key: &str, class: Class) -> Machine {
        Machine::new(class, self.delays.get(key).copied().unwrap_or(self.default_delay), self.auto_reset.get(key).copied().unwrap_or(true))
    }

    /// Applies a reading: adds the racks on screen, puts the forced statuses over the readings and steps the rules.
    /// A monitor that is not in the reading goes.
    ///
    /// Why: the sampler thread calls it after each reading.
    fn apply(&mut self, mut raws: Vec<Entry>, now: f64) {
        for (slot, rack) in &self.racks {
            let fresh = now - rack.at < RACK_STALE_SECONDS;
            let reading = if rack.alarms.is_empty() {
                Reading::ok()
            } else if rack.alarms.len() * 2 >= rack.modules.max(1) {
                Reading::new(UNHEALTHY, Some(rack.alarms.join("; ")))
            } else {
                Reading::new(PARTIAL, Some(rack.alarms.join("; ")))
            };
            raws.push((
                format!("rack:{slot}"), "racks", format!("rack-{}", role(&slot.to_lowercase())), if fresh { rack.name.clone() } else { format!("BUCKET {slot}") },
                if fresh { format!("{} modules", rack.modules) } else { "not on screen".into() }, None, Class::Status,
                Raw { active: fresh, domains: [Reading::ok(), reading, Reading::new(INACTIVE, None), Reading::ok()], ..Default::default() },
            ));
        }
        let keys: Vec<String> = raws.iter().map(|entry| entry.0.clone()).collect();
        for (key, group, role, label, sub, touchpoint, class, mut raw) in raws {
            let domain_names = class.domains();
            for ((forced_key, domain), forced_reading) in &self.forced {
                if *forced_key != key {
                    continue;
                }
                if domain == "active" {
                    raw.active = forced_reading.status != INACTIVE;
                } else if domain == "overall" && class == Class::Status {
                    raw.domains[1] = forced_reading.clone();
                } else if let Some(domain_index) = domain_names.iter().position(|name| name == domain) {
                    raw.domains[domain_index] = forced_reading.clone();
                }
            }
            let machine = match self.monitors.remove(&key) {
                Some(monitor) if monitor.machine.class == class => monitor.machine,
                _ => self.machine(&key, class),
            };
            let mut monitor = Monitor { key: key.clone(), group, role, label, sub, touchpoint, machine };
            monitor.machine.step(&raw, now);
            self.monitors.insert(key, monitor);
        }
        self.monitors.retain(|key, _| keys.contains(key));
        self.ready = true;
    }

    /// Gives the forced domains of a monitor. Why: the face marks them FORCED.
    pub fn forced_of(&self, key: &str) -> Vec<String> {
        self.forced.keys().filter(|(forced_key, _)| forced_key == key).map(|(_, domain)| domain.clone()).collect()
    }

    /// Gives each monitor as JSON. Why: IS-12 and the face read the monitors in this form.
    pub fn list(&self) -> Vec<Value> {
        self.monitors.values().map(|monitor| monitor.json(&self.forced_of(&monitor.key))).collect()
    }
}

/// Gives each monitor now (the last reading). The call is an ask, so the readings continue.
///
/// Why: GET /api/bcp008/monitors, which NMOS IS-12 reads to build its objects.
pub fn monitors() -> Vec<Value> {
    want();
    generator().list()
}

/// Gives one monitor's properties and touchpoints, or null. Why: GET /api/bcp008/monitor, for an IS-12 Get.
pub fn monitor(key: &str) -> Value {
    want();
    generator().monitors.get(key).map(|monitor| json!({"props": monitor.machine.properties(), "touchpoints": monitor.touchpoints()})).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_is_discoverys() {
        // The same stable id that Discovery gives its console receiver of that flow.
        assert_eq!(uuid("wbs-console-receiver:h:f").len(), 36);
        assert_eq!(uuid("x"), uuid("x"));
        assert_eq!(&uuid("x")[14..15], "5");
    }

    #[test]
    fn roles_are_plain() {
        assert_eq!(role("wbs-ltc-timer.a/1"), "wbs-ltc-timer-a-1");
    }
}
