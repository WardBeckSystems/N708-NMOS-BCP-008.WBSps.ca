// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! AMWA NMOS BCP-008 traffic-light status (BCP-008-01 receivers, BCP-008-02 senders).
//!
//! Why: the user asked for it (user, 2026-12-12: "under nmos I would like a NMOS BCP-008 Traffic-Light Status …
//! monitoring and status generator. two new modules").
//!
//! This file holds the API, the event list, the devices list and the start. Other files:
//! - gen.rs: the GENERATOR. It keeps a status monitor for each receiver, transmitter, Tap module and rack on screen.
//! - sample.rs: the generator's readings of the Tap (flows, router, modules).
//! - status.rs: the BCP-008 rules of one monitor.
//! - watch.rs: the MONITOR. It subscribes to each BCP-008 monitor on the IS-12 controls that NMOS IS-12 finds.
//! - store.rs: the settings in bcp008.json.
//! - plugin.rs: the plugin that connects the crate to the Tap host.
//!
//! NMOS IS-12 serves the generator's monitors as objects of this module's device on its node (:9014,
//! ws://<host>:9014/x-nmos/ncp/v1.0/bcp008). The classes are NcReceiverMonitor, NcSenderMonitor and NcStatusMonitor.
//! There is one block each for receivers, senders, modules and racks. The touchpoints are the IS-04 receiver, sender or
//! device that each monitor watches.
//!
//! API:
//! - GET  /api/bcp008: {generator: {delay, monitors}, monitor: {devices, looked, states}, events}
//! - GET  /api/bcp008/monitors: the generator's monitors (NMOS IS-12 builds its objects from them)
//! - GET  /api/bcp008/monitor?key=: one monitor: {props: {"3p1": …}, touchpoints}
//! - POST /api/bcp008: {"delay": s} (each monitor) | {"set": {key, id: "3p3"|"4p14", value}} | {"call": {key, method}}
//!   | {"reset": key | "*"} | {"force": {key, domain, status: 0-3 | null, message?}} | {"unforce": true}
//!   | {"rack": {slot, name, modules, alarms: [..]}} | {"remote_reset": {href, oid}}
//!
//! The Tap keeps the delays and the autoReset settings in bcp008.json beside the log. It does not keep the forces.

pub mod dead;
pub mod gen;
pub mod plugin;
mod sample;
pub mod status;
mod store;
pub mod watch;
pub use plugin::plug;
pub(crate) use store::saved;

use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::Mutex;
use wbs_common::now_f64;

use status::Reading;
use store::save;

/// The last 60 events (time, text). Why: the face shows what changed, and the log has each event too.
static EVENTS: Mutex<VecDeque<(f64, String)>> = Mutex::new(VecDeque::new());

/// Adds an event to the list and to the log. Keeps the last 60.
///
/// Why: a change of delay, a reset or a force must show on the face.
pub(crate) fn event(msg: String) {
    wbs_log::info("BCP-008", &msg);
    let mut e = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    e.push_back((now_f64(), msg));
    while e.len() > 60 {
        e.pop_front();
    }
}

/// Gives the reply of GET /api/bcp008: the generator's monitors and counts, the monitor's devices and the events.
///
/// Why: the face polls it. The call also keeps the generator and the monitor reading for 20 s.
pub fn status() -> Value {
    let (delay, monitors, counts) = {
        gen::want();
        let g = gen::gen();
        let mut counts = Map::new();
        for m in g.mons.values() {
            let n = counts.get(m.group).and_then(|v| v.as_u64()).unwrap_or(0) + 1;
            counts.insert(m.group.into(), json!(n));
        }
        (g.default_delay, g.list(), counts)
    };
    let ready = gen::gen().ready;
    let events: Vec<Value> = EVENTS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(t, m)| json!({"t": t, "msg": m})).collect();
    json!({
        "generator": {"delay": delay, "ready": ready, "counts": counts, "monitors": monitors, "href": format!("ws://{}:{}/x-nmos/ncp/v1.0/bcp008", wbs_net::host_v4(), is12_port())},
        "monitor": watch::status(),
        "events": events,
    })
}

/// Gives the IS-12 node's port: WBS_IS12_PORT, else 9014. Why: the status gives the generator's IS-12 URL.
fn is12_port() -> u16 {
    std::env::var("WBS_IS12_PORT").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(9014)
}

/// Applies POST /api/bcp008: a delay, a Set, a method, a reset, a force, a rack report or a reset of a remote monitor.
///
/// Why: the face, the pages' rack reports and NMOS IS-12 (Set and Invoke on the objects) all change the generator here.
pub fn control(body: &Map<String, Value>) -> Result<Value, String> {
    let s = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from);
    if let Some(d) = body.get("delay") {
        let d = d.as_u64().filter(|d| *d <= 3600).ok_or("delay: seconds, 0 … 3600")? as u32;
        let mut g = gen::gen();
        g.default_delay = d;
        g.delays.clear();
        for m in g.mons.values_mut() {
            m.machine.delay = d;
        }
        save(&g);
        drop(g);
        event(format!("statusReportingDelay {d} s on every monitor"));
    } else if let Some(x) = body.get("set") {
        let key = s(x, "key").ok_or("set needs key")?;
        let id = s(x, "id").ok_or("set needs id")?;
        let v = x.get("value").cloned().unwrap_or(Value::Null);
        let mut g = gen::gen();
        let g = &mut *g;
        let m = g.mons.get_mut(&key).ok_or_else(|| format!("no monitor {key}"))?;
        match id.as_str() {
            "3p3" => {
                let d = v.as_u64().filter(|d| *d <= u32::MAX as u64).ok_or("statusReportingDelay: seconds")? as u32;
                m.machine.delay = d;
                g.delays.insert(key.clone(), d);
            }
            "4p14" => {
                let b = v.as_bool().ok_or("autoResetCountersAndMessages: true | false")?;
                m.machine.auto_reset = b;
                g.auto_reset.insert(key.clone(), b);
            }
            _ => return Err(format!("{id} is read only")),
        }
        save(g);
        return Ok(json!({"ok": true}));
    } else if let Some(x) = body.get("call") {
        let key = s(x, "key").ok_or("call needs key")?;
        let method = s(x, "method").ok_or("call needs method")?;
        let mut g = gen::gen();
        let m = g.mons.get_mut(&key).ok_or_else(|| format!("no monitor {key}"))?;
        let value = match method.as_str() {
            "GetLostPacketCounters" | "GetTransmissionErrorCounters" => m.machine.lost_counters(),
            "GetLatePacketCounters" => m.machine.late_counters(),
            "ResetCountersAndMessages" => {
                m.machine.reset();
                Value::Null
            }
            _ => return Err(format!("no method {method}")),
        };
        return Ok(json!({"value": value}));
    } else if let Some(k) = body.get("reset").and_then(|v| v.as_str()) {
        let mut g = gen::gen();
        for (key, m) in g.mons.iter_mut() {
            if k == "*" || key == k {
                m.machine.reset();
            }
        }
        drop(g);
        // The red light of a dead transmitter goes out too.
        dead::reset(k.strip_prefix("tx:").unwrap_or(k));
        event(format!("counters and messages reset: {}", if k == "*" { "every monitor" } else { k }));
    } else if let Some(x) = body.get("force") {
        let key = s(x, "key").ok_or("force needs key")?;
        let domain = s(x, "domain").unwrap_or_else(|| "overall".into());
        let mut g = gen::gen();
        match x.get("status").and_then(|v| v.as_u64()) {
            Some(st) if st <= 3 => {
                let msg = s(x, "message").or_else(|| (st > 1).then(|| "forced by the BCP-008 generator".to_string()));
                g.forced.insert((key.clone(), domain.clone()), Reading::new(st as u8, msg));
                drop(g);
                event(format!("{key} {domain} held at {st}"));
            }
            Some(_) => return Err("status: 0 … 3".into()),
            None => {
                g.forced.remove(&(key.clone(), domain.clone()));
                drop(g);
                event(format!("{key} {domain} back to its reading"));
            }
        }
    } else if body.get("unforce").is_some() {
        gen::gen().forced.clear();
        event("every forced status back to its reading".into());
    } else if let Some(x) = body.get("rack") {
        let slot = s(x, "slot").unwrap_or_else(|| "A".into()).to_uppercase();
        let rack = gen::Rack {
            name: s(x, "name").unwrap_or_default().to_uppercase(),
            modules: x.get("modules").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
            alarms: x.get("alarms").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).take(32).collect()).unwrap_or_default(),
            at: now_f64(),
        };
        gen::gen().racks.insert(slot, rack);
        return Ok(json!({"ok": true}));
    } else if let Some(x) = body.get("remote_reset") {
        let href = s(x, "href").ok_or("remote_reset needs href")?;
        let oid = x.get("oid").and_then(|v| v.as_u64()).ok_or("remote_reset needs oid")? as u32;
        return watch::reset(&href, oid).map(|r| json!({"result": r}));
    } else {
        return Err("expected delay, set, call, reset, force, unforce, rack or remote_reset".into());
    }
    Ok(status())
}

/// Gives the plugin's devices: the generator and the monitor. It reads only counts, and does not start a reading.
///
/// Why: the Tap's plugin list and the NMOS modules show each device of each plugin.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let (n, delay) = gen::gen_try().map(|g| (g.mons.len(), g.default_delay)).unwrap_or((0, 3));
    let (looked, live, heard) = watch::facts();
    vec![
        wbs_plugin::Device {
            id: "generator".into(),
            label: "BCP-008 GENERATOR".into(),
            kind: "nmos-status-generator".into(),
            on: n > 0,
            endpoints: vec!["/api/bcp008#force".into(), "/api/bcp008#delay".into()],
            extra: json!({"monitors": n, "delay": delay}),
            ..Default::default()
        },
        wbs_plugin::Device {
            id: "monitor".into(),
            label: "BCP-008 MONITOR".into(),
            kind: "nmos-status-monitor".into(),
            on: live > 0,
            endpoints: vec!["/api/bcp008#remote_reset".into()],
            extra: json!({"looked": looked, "open": live, "monitors": heard}),
            ..Default::default()
        },
    ]
}

/// Starts the generator's sampler thread and the monitor's looker thread.
///
/// Why: the plugin calls it once when the Tap starts. Both threads read only while asked.
pub fn start() {
    gen::start();
    watch::start();
    dead::start();
}
