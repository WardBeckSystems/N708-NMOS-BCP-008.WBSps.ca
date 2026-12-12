// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The GENERATOR: a BCP-008 status for every receiver, every transmitter, every Tap module and the rack on screen
//! (user, 2026-12-12: "this should recieve the status and generate a statuse for each reciver each transmitter",
//! "and each module", "also what rack is on screen"). Read only while asked (the face shows, or a controller has the
//! IS-12 device open): nothing runs off screen.
//!
//!   receivers     each router destination (Discovery's IS-04 receiver of that flow: its touchpoint). Active while
//!                 something is routed to it. connection: every input flow written (Healthy), some stopped
//!                 (PartiallyHealthy), none (Unhealthy); stream: every input flow there and at the destination's rate.
//!                 Lost packet counters: one per input, its stops.
//!   senders       each MXL flow (Discovery's IS-04 sender of that flow). Active once written. transmission: Healthy
//!                 (shared memory: nothing to lose); essence: written now (Healthy), stopped (Unhealthy). Transmission
//!                 error counter: its stops.
//!   modules       each Tap module (its IS-12 device the touchpoint): NcStatusMonitor, active while a device of it is
//!                 on; Unhealthy when every flow it writes has stopped, PartiallyHealthy when some have, or a flow it
//!                 reads.
//!   racks         the rack each XTM page has on screen (POST {"rack"}: its name, modules and the dot alarms showing):
//!                 NcStatusMonitor, Unhealthy with alarms on half its modules or more, PartiallyHealthy with fewer.
//!                 Inactive 30 s after the page last said.
//!
//! Link: the host's network interface up (AllUp) or down (AllDown). External sync: NotUsed (the MXL clock is the
//! house clock: this Tap is the source, "internal"). A FORCE (POST {"force"}) holds any domain of any monitor at a
//! status: the generator as a test source for controllers.

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use wbs_plugin::services;

use crate::status::{Class, Machine, Raw, Reading, HEALTHY, INACTIVE, PARTIAL, UNHEALTHY};

/// A flow stopped: not written for this long.
const STOPPED_S: f64 = 1.0;
/// A rack's page gone quiet: Inactive.
const RACK_STALE_S: f64 = 30.0;
/// Asked this long ago: still read.
const WANT_FOR: Duration = Duration::from_secs(20);
/// Flow labels and rates read again this often.
const INFO_EVERY_S: f64 = 30.0;
/// The modules' devices listed again this often.
const MODULES_EVERY_S: f64 = 10.0;

/// One flow's write head, watched.
#[derive(Clone, Debug, Default)]
struct Seen {
    head: u64,
    moved: f64,
    ever: bool,
    stopped: bool,
    stops: u64,
    looked: bool,
}

/// A rack an XTM page shows.
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub name: String,
    pub modules: usize,
    pub alarms: Vec<String>,
    pub at: f64,
}

/// One monitor generated: what it is and its machine.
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
    pub fn json(&self, forced: &[String]) -> Value {
        json!({
            "key": self.key, "group": self.group, "role": self.role, "label": self.label, "sub": self.sub, "classId": self.machine.class.id(),
            "touchpoints": self.touchpoints(), "props": self.machine.props(), "lights": self.machine.lights(), "active": self.machine.active(),
            "forced": forced,
        })
    }
    pub fn touchpoints(&self) -> Value {
        match &self.touchpoint {
            Some((t, id)) => json!([{"contextNamespace": "x-nmos", "resource": {"resourceType": t, "id": id}}]),
            None => json!([]),
        }
    }
}

/// One reading of one thing, before the rules: (key, group, role, label, second line, touchpoint, class, raw).
type Entry = (String, &'static str, String, String, String, Option<(&'static str, String)>, Class, Raw);

pub struct Gen {
    pub mons: BTreeMap<String, Mon>,
    pub racks: BTreeMap<String, Rack>,
    /// (key, domain) → the status held there, and why
    pub forced: BTreeMap<(String, String), Reading>,
    /// per monitor: statusReportingDelay, autoResetCountersAndMessages, kept over a restart
    pub delays: BTreeMap<String, u32>,
    pub auto_reset: BTreeMap<String, bool>,
    pub default_delay: u32,
    /// a reading has been taken
    pub ready: bool,
}

static G: OnceLock<Mutex<Gen>> = OnceLock::new();

/// The generator, if nobody is reading it now (for the cheap counts).
pub fn gen_try() -> Option<MutexGuard<'static, Gen>> {
    G.get()?.try_lock().ok()
}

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

/// A stable UUID (version 5 layout) from a name: the same as Discovery's and IS-12's, so the touchpoints are their ids.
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

/// A role: letters, digits and '-' only.
fn role(s: &str) -> String {
    let r: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    r.trim_matches('-').to_string()
}

/// The host's interface (the one with the Tap's address): its name, once.
fn iface() -> Option<String> {
    static I: OnceLock<Option<String>> = OnceLock::new();
    I.get_or_init(|| {
        let want = wbs_net::host_v4().to_string();
        let out = wbs_common::run_cmd(&["ip", "-o", "-4", "addr", "show"], Duration::from_secs(3))?;
        out.lines().find_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let i = w.iter().position(|x| *x == "inet")?;
            (w.get(i + 1)?.split('/').next()? == want).then(|| w.get(1).map(|n| n.trim_end_matches(':').to_string()))?
        })
    })
    .clone()
}

/// A time of day, UTC (a message that does not change every second).
fn clock(t: f64) -> String {
    let s = t.max(0.0) as u64 % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

/// The link: the host interface's carrier.
fn link() -> Reading {
    let Some(n) = iface() else { return Reading::new(HEALTHY, None) };
    match std::fs::read_to_string(format!("/sys/class/net/{n}/operstate")).map(|s| s.trim().to_string()) {
        Ok(s) if s == "down" || s == "lowerlayerdown" => Reading::new(UNHEALTHY, Some(format!("{n} is down"))),
        _ => Reading::ok(),
    }
}

// ---- the sampler: reads the Tap outside the generator's lock, only while asked ----

static WANTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Someone looks (the face, a controller's IS-12 session): read for the next 20 s.
pub fn want() {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

fn wanted() -> bool {
    WANTED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < WANT_FOR)
}

/// A flow's facts that seldom change.
#[derive(Clone, Default)]
struct Info {
    label: String,
    rate: u32,
    channels: usize,
}

#[derive(Default)]
struct Sampler {
    seen: HashMap<String, Seen>,
    info: HashMap<String, Option<Info>>,
    info_at: f64,
    modules: Vec<(String, Vec<wbs_plugin::Device>)>,
    modules_at: f64,
}

pub fn start() {
    std::thread::Builder::new()
        .name("bcp008-gen".into())
        .spawn(|| {
            let mut s = Sampler::default();
            while !wbs_common::is_shutting_down() {
                std::thread::sleep(Duration::from_millis(1000));
                if !wanted() {
                    // off screen: nothing kept warm (a flow seen again starts fresh)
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

impl Sampler {
    /// Every flow's head now, marking the ones stopped.
    fn heads(&mut self, ids: &[String], now: f64) {
        let mx = services::mxl();
        for id in ids {
            let head = mx.write_head(id).map(|h| h as u64).or_else(|| mx.write_index(id));
            let s = self.seen.entry(id.clone()).or_insert_with(|| Seen { moved: now, ..Default::default() });
            let first = !std::mem::replace(&mut s.looked, true);
            match head {
                Some(h) if first => s.head = h,
                Some(h) if h != s.head => {
                    s.ever = true;
                    s.head = h;
                    s.moved = now;
                    s.stopped = false;
                }
                _ => {
                    if s.ever && !s.stopped && now - s.moved > STOPPED_S {
                        s.stopped = true;
                        s.stops += 1;
                    }
                }
            }
        }
    }

    fn running(&self, id: &str) -> bool {
        self.seen.get(id).is_some_and(|s| s.ever && !s.stopped)
    }

    fn info(&mut self, id: &str) -> Option<Info> {
        if let Some(i) = self.info.get(id) {
            return i.clone();
        }
        let i = services::mxl().flow_info(id).map(|f| Info { label: f.label, rate: f.sample_rate, channels: f.channel_count });
        self.info.insert(id.to_string(), i.clone());
        i
    }

    fn label(&mut self, id: &str) -> String {
        self.info(id).map(|i| i.label).filter(|l| !l.is_empty()).unwrap_or_else(|| id.to_string())
    }

    /// One reading of every receiver, sender and module.
    fn gather(&mut self, now: f64) -> Vec<Entry> {
        let host = wbs_sdp::host_name();
        let mx = services::mxl();
        if now - self.info_at > INFO_EVERY_S {
            self.info.clear();
            self.info_at = now;
        }
        let router = services::router().status();
        let outputs: Vec<Value> = router["outputs"].as_array().cloned().unwrap_or_default();
        let mut ids = mx.flow_ids();
        ids.sort();
        ids.dedup();
        let mut flows: Vec<String> = ids.clone();
        for o in &outputs {
            for f in std::iter::once(&o["flow"]).chain(o["inputs"].as_array().into_iter().flatten()) {
                if let Some(f) = f.as_str().filter(|f| !f.is_empty()) {
                    if !flows.iter().any(|x| x == f) {
                        flows.push(f.to_string());
                    }
                }
            }
        }
        // the modules' devices (some are slow to list: every MODULES_EVERY_S)
        if self.modules.is_empty() || now - self.modules_at > MODULES_EVERY_S {
            self.modules_at = now;
            self.modules = wbs_plugin::plugins()
                .into_iter()
                .filter(|p| !p.name().contains(['/', '.', ' ']) && p.name() != "params")
                .map(|p| (p.name().to_string(), if p.name() == "bcp008" { Vec::new() } else { p.devices() }))
                .collect();
        }
        for (_, devs) in &self.modules {
            for d in devs.iter().filter(|d| d.on) {
                for f in d.writes.iter().chain(d.reads.iter()) {
                    if !flows.contains(f) && ids.binary_search(f).is_ok() {
                        flows.push(f.clone());
                    }
                }
            }
        }
        self.heads(&flows, now);
        // the flows something reads: routed to a destination, or read by a device that is on (a generator nobody reads
        // sleeps: that is idle, not unhealthy)
        let mut read: std::collections::HashSet<String> = outputs.iter().flat_map(|o| o["inputs"].as_array().into_iter().flatten())
            .filter_map(|v| v.as_str().map(String::from)).collect();
        for (_, devs) in &self.modules {
            for d in devs.iter().filter(|d| d.on) {
                read.extend(d.reads.iter().cloned());
            }
        }
        self.seen.retain(|k, _| flows.contains(k));
        let link = link();
        let sync = Reading::new(INACTIVE, None);
        let mut out: Vec<Entry> = Vec::new();

        // receivers: the router's destinations
        for o in &outputs {
            let Some(flow) = o["flow"].as_str().filter(|f| !f.is_empty()) else { continue };
            let inputs: Vec<String> = o["inputs"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
            let rate = self.info(flow).map(|i| i.rate).unwrap_or(0);
            let names: Vec<String> = inputs.iter().map(|i| self.label(i)).collect();
            let down: Vec<String> = inputs.iter().zip(&names).filter(|(i, _)| !self.running(i)).map(|(_, n)| n.clone()).collect();
            let conn = if inputs.is_empty() {
                Reading::new(INACTIVE, None)
            } else if down.is_empty() {
                Reading::ok()
            } else if down.len() < inputs.len() {
                Reading::new(PARTIAL, Some(format!("lost: {}", down.join(", "))))
            } else {
                Reading::new(UNHEALTHY, Some(format!("no packets: {}", down.join(", "))))
            };
            let mut stream = Reading::ok();
            for (i, n) in inputs.iter().zip(&names) {
                match self.info(i) {
                    None => {
                        stream = Reading::new(UNHEALTHY, Some(format!("cannot decode: no flow {i}")));
                        break;
                    }
                    Some(f) if rate != 0 && f.rate != 0 && rate != f.rate => {
                        stream = Reading::new(PARTIAL, Some(format!("{n} at {} Hz into {rate} Hz", f.rate)));
                    }
                    _ => {}
                }
            }
            let lname = o["label"].as_str().filter(|l| !l.is_empty()).map(String::from).unwrap_or_else(|| self.label(flow));
            let lost = inputs.iter().zip(&names).map(|(i, n)| (n.clone(), self.seen.get(i).map(|s| s.stops).unwrap_or(0))).collect();
            let sub = if inputs.is_empty() { "nothing routed".to_string() } else { names.join(" + ") };
            out.push((
                format!("rx:{flow}"), "receivers", format!("rx-{}", role(flow)), lname, sub,
                Some(("receiver", uuid(&format!("wbs-console-receiver:{host}:{flow}")))), Class::Receiver,
                Raw { active: !inputs.is_empty(), domains: [link.clone(), conn, sync.clone(), stream], sync_source: Some("internal".into()), lost, late: Vec::new() },
            ));
        }

        // senders: every flow
        for f in &ids {
            let s = self.seen.get(f).cloned().unwrap_or_default();
            let wanted = read.contains(f);
            let active = s.ever && (!s.stopped || wanted);
            let essence = if !active {
                Reading::new(INACTIVE, None)
            } else if s.stopped {
                Reading::new(UNHEALTHY, Some(format!("not written since {}, and it is read", clock(s.moved))))
            } else {
                Reading::ok()
            };
            let info = self.info(f);
            let sub = info.as_ref().map(|i| format!("{} ch · {} Hz", i.channels, i.rate)).unwrap_or_default();
            out.push((
                format!("tx:{f}"), "senders", format!("tx-{}", role(f)), self.label(f), sub,
                Some(("sender", uuid(&format!("wbs-console-sender:{host}:{f}")))), Class::Sender,
                Raw { active, domains: [link.clone(), Reading::ok(), sync.clone(), essence], sync_source: Some("internal".into()),
                      lost: vec![("stops".into(), s.stops)], late: Vec::new() },
            ));
        }

        // modules
        let modules = std::mem::take(&mut self.modules);
        for (name, devs) in &modules {
            let on: Vec<&wbs_plugin::Device> = devs.iter().filter(|d| d.on).collect();
            let writes: Vec<String> = on.iter().flat_map(|d| d.writes.iter()).filter(|f| self.seen.contains_key(*f)).cloned().collect();
            let reads: Vec<String> = on.iter().flat_map(|d| d.reads.iter()).filter(|f| self.seen.contains_key(*f)).cloned().collect();
            let wdown: Vec<String> = writes.iter().filter(|f| !self.running(f) && read.contains(*f)).cloned().collect::<Vec<_>>().iter().map(|f| self.label(f)).collect();
            let rdown: Vec<String> = reads.iter().filter(|f| !self.running(f)).cloned().collect::<Vec<_>>().iter().map(|f| self.label(f)).collect();
            let few = |v: &[String]| if v.len() > 3 { format!("{} and {} more", v[..3].join(", "), v.len() - 3) } else { v.join(", ") };
            let r = if !writes.is_empty() && wdown.len() == writes.len() {
                Reading::new(UNHEALTHY, Some(format!("not writing: {}", few(&wdown))))
            } else if !wdown.is_empty() {
                Reading::new(PARTIAL, Some(format!("not writing: {}", few(&wdown))))
            } else if !rdown.is_empty() {
                Reading::new(PARTIAL, Some(format!("input stopped: {}", few(&rdown))))
            } else {
                Reading::ok()
            };
            out.push((
                format!("mod:{name}"), "modules", role(name), name.to_uppercase(), format!("{}/{} on", on.len(), devs.len()),
                Some(("device", uuid(&format!("wbs-is12-device:{host}:{name}")))), Class::Status,
                Raw { active: !on.is_empty(), domains: [Reading::ok(), r, sync.clone(), Reading::ok()], ..Default::default() },
            ));
        }
        self.modules = modules;
        out
    }
}

impl Gen {
    fn machine(&self, key: &str, class: Class) -> Machine {
        Machine::new(class, self.delays.get(key).copied().unwrap_or(self.default_delay), self.auto_reset.get(key).copied().unwrap_or(true))
    }

    /// A reading taken: the racks on screen added, the forced statuses laid over, the rules stepped.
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
                format!("rack:{slot}"), "racks", format!("rack-{}", role(&slot.to_lowercase())), if fresh { rk.name.clone() } else { format!("RACK {slot}") },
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

    /// The forced domains of a monitor.
    pub fn forced_of(&self, key: &str) -> Vec<String> {
        self.forced.keys().filter(|(k, _)| k == key).map(|(_, d)| d.clone()).collect()
    }

    /// Every monitor, as IS-12 and the face read them.
    pub fn list(&self) -> Vec<Value> {
        self.mons.values().map(|m| m.json(&self.forced_of(&m.key))).collect()
    }
}

/// Every monitor now (the last reading; asking keeps the readings going).
pub fn monitors() -> Vec<Value> {
    want();
    gen().list()
}

/// One monitor, for an IS-12 Get.
pub fn monitor(key: &str) -> Value {
    want();
    gen().mons.get(key).map(|m| json!({"props": m.machine.props(), "touchpoints": m.touchpoints()})).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_is_discoverys() {
        // the same stable id Discovery gives its console receiver of that flow
        assert_eq!(uuid("wbs-console-receiver:h:f").len(), 36);
        assert_eq!(uuid("x"), uuid("x"));
        assert_eq!(&uuid("x")[14..15], "5");
    }

    #[test]
    fn roles_are_plain() {
        assert_eq!(role("wbs-ltc-timer.a/1"), "wbs-ltc-timer-a-1");
    }
}
