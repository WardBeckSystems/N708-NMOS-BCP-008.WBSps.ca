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
//! - senders: each MXL flow. The touchpoint is Discovery's IS-04 sender of that flow. Active after the first write.
//!   transmission: Healthy (shared memory loses nothing). essence: written now (Healthy), stopped (Unhealthy). The
//!   transmission error counter counts its stops.
//! - modules: each Tap module, an NcStatusMonitor. The touchpoint is its IS-12 device. Active while a device of it is
//!   on. Unhealthy when each flow that it writes has stopped. PartiallyHealthy when some have, or when a flow that it
//!   reads has stopped.
//! - racks: the rack that each XTM page has on screen (POST {"rack"}: its name, modules and the dot alarms that show),
//!   an NcStatusMonitor. Unhealthy with alarms on half its modules or more, PartiallyHealthy with fewer. Inactive 30 s
//!   after the last report of the page.
//!
//! Link: the host's network interface is up (AllUp) or down (AllDown). External sync: NotUsed (the MXL clock is the
//! house clock: this Tap is the source, "internal"). A FORCE (POST {"force"}) holds any domain of any monitor at a
//! status, so that the generator is a test source for controllers.
//!
//! This file holds the monitor set and the rules' input. sample.rs reads the Tap. Used by lib.rs (the API), store.rs
//! (the settings), sample.rs (role, uuid) and NMOS IS-12 (through GET /api/bcp008/monitors).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::sample::{Entry, Sampler};
use crate::status::{Class, Machine, Raw, Reading, INACTIVE, PARTIAL, UNHEALTHY};

/// A rack whose page sent no report for this long (seconds) becomes Inactive.
const RACK_STALE_S: f64 = 30.0;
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
/// Why: NMOS IS-12 serves each Mon as an object, and the face shows it as a row.
pub struct Mon {
    pub key: String,
    pub group: &'static str,
    pub role: String,
    pub label: String,
    pub sub: String,
    pub touchpoint: Option<(&'static str, String)>,
    pub machine: Machine,
}

impl Mon {
    /// Gives the monitor as JSON: key, group, role, label, classId, touchpoints, props, lights, active, forced.
    ///
    /// Why: NMOS IS-12 builds its objects from it, and the face draws the rows from it.
    pub fn json(&self, forced: &[String]) -> Value {
        json!({
            "key": self.key, "group": self.group, "role": self.role, "label": self.label, "sub": self.sub, "classId": self.machine.class.id(),
            "touchpoints": self.touchpoints(), "props": self.machine.props(), "lights": self.machine.lights(), "active": self.machine.active(),
            "forced": forced,
        })
    }
    /// Gives the BCP-008 touchpoints: the IS-04 resource that the monitor watches, or none.
    ///
    /// Why: a controller finds the receiver, sender or device of a monitor through its touchpoint.
    pub fn touchpoints(&self) -> Value {
        match &self.touchpoint {
            Some((t, id)) => json!([{"contextNamespace": "x-nmos", "resource": {"resourceType": t, "id": id}}]),
            None => json!([]),
        }
    }
}


/// The generator: its monitors, the racks, the forces and the settings.
///
/// Why: the sampler thread, the API and NMOS IS-12 share this state through one mutex.
pub struct Gen {
    pub mons: BTreeMap<String, Mon>,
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
static G: OnceLock<Mutex<Gen>> = OnceLock::new();

/// Gives the generator, but only when no other thread holds it.
///
/// Why: the devices list must not wait for a reading. It needs only the counts.
pub fn gen_try() -> Option<MutexGuard<'static, Gen>> {
    G.get()?.try_lock().ok()
}

/// Gives the generator, locked. On the first call, it loads the saved settings.
///
/// Why: each reader and writer of the generator goes through this lock.
pub fn gen() -> MutexGuard<'static, Gen> {
    G.get_or_init(|| {
        let s = crate::saved();
        let map_u = |k: &str| s[k].as_object().map(|m| m.iter().filter_map(|(a, b)| Some((a.clone(), b.as_u64()? as u32))).collect()).unwrap_or_default();
        let map_b = |k: &str| s[k].as_object().map(|m| m.iter().filter_map(|(a, b)| Some((a.clone(), b.as_bool()?))).collect()).unwrap_or_default();
        Mutex::new(Gen {
            mons: BTreeMap::new(),
            racks: BTreeMap::new(),
            forced: BTreeMap::new(),
            delays: map_u("delays"),
            auto_reset: map_b("autoReset"),
            default_delay: s["delay"].as_u64().map(|v| v as u32).unwrap_or(3),
            ready: false,
        })
    })
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}

/// Gives a stable UUID (version 5 layout) from a name.
///
/// Why: Discovery and IS-12 make their ids the same way, so that the touchpoints are their ids.
pub fn uuid(name: &str) -> String {
    let h = |seed: u64| name.bytes().fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    let (a, b) = (h(0xcbf2_9ce4_8422_2325), h(0x8422_2325_cbf2_9ce4 ^ 0x5bd1_e995));
    let mut x = [0u8; 16];
    x[..8].copy_from_slice(&a.to_be_bytes());
    x[8..].copy_from_slice(&b.to_be_bytes());
    x[6] = (x[6] & 0x0f) | 0x50;
    x[8] = (x[8] & 0x3f) | 0x80;
    let s: String = x.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32])
}

/// Gives a role: letters, digits, '-' and '_' only. Other characters become '-'.
///
/// Why: an IS-12 role must be plain. The sampler and the racks make roles from flow and slot names.
pub(crate) fn role(s: &str) -> String {
    let r: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    r.trim_matches('-').to_string()
}


// ---- The sampler reads the Tap outside the generator's lock, and only while asked. ----

/// The time of the last ask. Why: the generator reads only for WANT_FOR after it.
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Records an ask: the face or a controller's IS-12 session looks. The generator reads for the next 20 s.
///
/// Why: nothing must run off screen ("lazy off screen").
pub fn want() {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// Tells if the last ask was less than WANT_FOR ago. Why: the sampler thread sleeps when nobody asks.
fn wanted() -> bool {
    WANTED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < WANT_FOR)
}


/// Starts the sampler thread: one reading each second while asked, then the rules.
///
/// Why: the monitors must follow the Tap. lib.rs start() calls it once.
pub fn start() {
    std::thread::Builder::new()
        .name("bcp008-gen".into())
        .spawn(|| {
            let mut s = Sampler::default();
            while !wbs_common::is_shutting_down() {
                std::thread::sleep(Duration::from_millis(1000));
                if !wanted() {
                    // Off screen: keep nothing. A flow that is seen again starts with no history.
                    s = Sampler::default();
                    continue;
                }
                let now = wbs_common::now_f64();
                let entries = s.gather(now);
                gen().apply(entries, now);
            }
        })
        .ok();
}


impl Gen {
    /// Gives a new rules' state for a monitor, with its saved delay and autoReset. Why: a new monitor starts here.
    fn machine(&self, key: &str, class: Class) -> Machine {
        Machine::new(class, self.delays.get(key).copied().unwrap_or(self.default_delay), self.auto_reset.get(key).copied().unwrap_or(true))
    }

    /// Applies a reading: adds the racks on screen, puts the forced statuses over the readings and steps the rules.
    /// A monitor that is not in the reading goes.
    ///
    /// Why: the sampler thread calls it after each reading.
    fn apply(&mut self, mut raws: Vec<Entry>, now: f64) {
        for (slot, rk) in &self.racks {
            let fresh = now - rk.at < RACK_STALE_S;
            let r = if rk.alarms.is_empty() {
                Reading::ok()
            } else if rk.alarms.len() * 2 >= rk.modules.max(1) {
                Reading::new(UNHEALTHY, Some(rk.alarms.join("; ")))
            } else {
                Reading::new(PARTIAL, Some(rk.alarms.join("; ")))
            };
            raws.push((
                format!("rack:{slot}"), "racks", format!("rack-{}", role(&slot.to_lowercase())), if fresh { rk.name.clone() } else { format!("BUCKET {slot}") },
                if fresh { format!("{} modules", rk.modules) } else { "not on screen".into() }, None, Class::Status,
                Raw { active: fresh, domains: [Reading::ok(), r, Reading::new(INACTIVE, None), Reading::ok()], ..Default::default() },
            ));
        }
        let keys: Vec<String> = raws.iter().map(|r| r.0.clone()).collect();
        for (key, group, rl, lb, sub, tp, class, mut raw) in raws {
            let dn = class.domains();
            for ((k, dom), rd) in &self.forced {
                if *k != key {
                    continue;
                }
                if dom == "active" {
                    raw.active = rd.status != INACTIVE;
                } else if dom == "overall" && class == Class::Status {
                    raw.domains[1] = rd.clone();
                } else if let Some(i) = dn.iter().position(|d| d == dom) {
                    raw.domains[i] = rd.clone();
                }
            }
            let machine = match self.mons.remove(&key) {
                Some(m) if m.machine.class == class => m.machine,
                _ => self.machine(&key, class),
            };
            let mut m = Mon { key: key.clone(), group, role: rl, label: lb, sub, touchpoint: tp, machine };
            m.machine.step(&raw, now);
            self.mons.insert(key, m);
        }
        self.mons.retain(|k, _| keys.contains(k));
        self.ready = true;
    }

    /// Gives the forced domains of a monitor. Why: the face marks them FORCED.
    pub fn forced_of(&self, key: &str) -> Vec<String> {
        self.forced.keys().filter(|(k, _)| k == key).map(|(_, d)| d.clone()).collect()
    }

    /// Gives each monitor as JSON. Why: IS-12 and the face read the monitors in this form.
    pub fn list(&self) -> Vec<Value> {
        self.mons.values().map(|m| m.json(&self.forced_of(&m.key))).collect()
    }
}

/// Gives each monitor now (the last reading). The call is an ask, so the readings continue.
///
/// Why: GET /api/bcp008/monitors, which NMOS IS-12 reads to build its objects.
pub fn monitors() -> Vec<Value> {
    want();
    gen().list()
}

/// Gives one monitor's properties and touchpoints, or null. Why: GET /api/bcp008/monitor, for an IS-12 Get.
pub fn monitor(key: &str) -> Value {
    want();
    gen().mons.get(key).map(|m| json!({"props": m.machine.props(), "touchpoints": m.touchpoints()})).unwrap_or(Value::Null)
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
