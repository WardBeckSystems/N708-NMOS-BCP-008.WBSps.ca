// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! AMWA (Advanced Media Workflow Association) NMOS (Networked Media Open Specifications) BCP-008 (Best Current
//! Practice 008) traffic-light status (BCP-008-01 receivers, BCP-008-02 senders).
//!
//! Why: the user asked for it (user, 2026-12-12: "under nmos I would like a NMOS BCP-008 Traffic-Light Status …
//! monitoring and status generator. two new modules").
//!
//! This file holds the API (Application Programming Interface), the event list, the devices list and the start. Other files:
//! - generator.rs: the GENERATOR. It keeps a status monitor for each receiver, transmitter, Tap module and rack on screen.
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
//! - GET  /api/bcp008/monitor?key=: one monitor: {`props` (the properties): {"3p1": …}, touchpoints}
//! - POST /api/bcp008: {"delay": s} (each monitor) | {"set": {key, id: "3p3"|"4p14", value}} | {"call": {key, method}}
//!   | {"reset": key | "*"} | {"force": {key, domain, status: 0-3 | null, message?}} | {"unforce": true}
//!   | {"rack": {slot, name, modules, alarms: [..]}} | {"remote_reset": {href, oid}}
//!
//! The Tap keeps the delays and the autoReset settings in bcp008.json beside the log. It does not keep the forces.

pub mod dead;
pub mod generator;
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
use wbs_common::now_seconds;

use status::Reading;
use store::save;

/// The last 60 events (time, text). Why: the face shows what changed, and the log has each event too.
static EVENTS: Mutex<VecDeque<(f64, String)>> = Mutex::new(VecDeque::new());

/// Adds an event to the list and to the log. Keeps the last 60.
///
/// Why: a change of delay, a reset or a force must show on the face.
pub(crate) fn event(message: String) {
    wbs_log::information("BCP-008", &message);
    let mut events = EVENTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    events.push_back((now_seconds(), message));
    while events.len() > 60 {
        events.pop_front();
    }
}

/// Gives the reply of GET /api/bcp008: the generator's monitors and counts, the monitor's devices and the events.
///
/// Why: the face polls it. The call also keeps the generator and the monitor reading for 20 s.
pub fn status() -> Value {
    let (delay, monitors, counts) = {
        generator::want();
        let generator = generator::generator();
        let mut counts = Map::new();
        for monitor in generator.monitors.values() {
            let group_count = counts.get(monitor.group).and_then(|count| count.as_u64()).unwrap_or(0) + 1;
            counts.insert(monitor.group.into(), json!(group_count));
        }
        (generator.default_delay, generator.list(), counts)
    };
    let ready = generator::generator().ready;
    let events: Vec<Value> =
        EVENTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().map(|(time, message)| json!({"t": time, "msg": message})).collect();
    json!({
        "generator": {"delay": delay, "ready": ready, "counts": counts, "monitors": monitors, "href": format!("ws://{}:{}/x-nmos/ncp/v1.0/bcp008", wbs_net::host_ip_version_4(), is12_port())},
        "monitor": watch::status(),
        "events": events,
    })
}

/// Gives the IS-12 node's port: WBS_IS12_PORT, else 9014. Why: the status gives the generator's IS-12 URL (Uniform
/// Resource Locator).
fn is12_port() -> u16 {
    std::env::var("WBS_IS12_PORT").ok().and_then(|port| port.trim().parse().ok()).unwrap_or(9014)
}

/// The most forced statuses at once.
const MOST_FORCED: usize = 256;
/// The most racks on screen at once: one for each slot of each page.
const MOST_RACKS: usize = 64;
/// The most characters of a key, a name or a message in a request.
const LONGEST_TEXT: usize = 200;

/// Applies POST /api/bcp008: a delay, a Set, a method, a reset, a force, a rack report or a reset of a remote monitor.
///
/// Why: the face, the pages' rack reports and NMOS IS-12 (Set and Invoke on the objects) all change the generator here.
pub fn control(body: &Map<String, Value>) -> Result<Value, String> {
    let short = |given: &str| given.chars().take(LONGEST_TEXT).collect::<String>();
    let text = |object: &Value, key: &str| object.get(key).and_then(|field| field.as_str()).map(short);
    if let Some(delay) = body.get("delay") {
        let delay = delay.as_u64().filter(|seconds| *seconds <= 3600).ok_or("delay: seconds, 0 … 3600")? as u32;
        let mut generator = generator::generator();
        generator.default_delay = delay;
        generator.delays.clear();
        for monitor in generator.monitors.values_mut() {
            monitor.machine.delay = delay;
        }
        save(&generator);
        drop(generator);
        event(format!("statusReportingDelay {delay} s on every monitor"));
    } else if let Some(request) = body.get("set") {
        let key = text(request, "key").ok_or("set needs key")?;
        let id = text(request, "id").ok_or("set needs id")?;
        let value = request.get("value").cloned().unwrap_or(Value::Null);
        let mut generator_guard = generator::generator();
        let generator = &mut *generator_guard;
        let monitor = generator.monitors.get_mut(&key).ok_or_else(|| format!("no monitor {key}"))?;
        match id.as_str() {
            "3p3" => {
                let delay = value.as_u64().filter(|seconds| *seconds <= u32::MAX as u64).ok_or("statusReportingDelay: seconds")? as u32;
                monitor.machine.delay = delay;
                generator.delays.insert(key.clone(), delay);
            }
            "4p14" => {
                let auto_reset = value.as_bool().ok_or("autoResetCountersAndMessages: true | false")?;
                monitor.machine.auto_reset = auto_reset;
                generator.auto_reset.insert(key.clone(), auto_reset);
            }
            _ => return Err(format!("{id} is read only")),
        }
        save(generator);
        return Ok(json!({"ok": true}));
    } else if let Some(request) = body.get("call") {
        let key = text(request, "key").ok_or("call needs key")?;
        let method = text(request, "method").ok_or("call needs method")?;
        let mut generator = generator::generator();
        let monitor = generator.monitors.get_mut(&key).ok_or_else(|| format!("no monitor {key}"))?;
        let value = match method.as_str() {
            "GetLostPacketCounters" | "GetTransmissionErrorCounters" => monitor.machine.lost_counters(),
            "GetLatePacketCounters" => monitor.machine.late_counters(),
            "ResetCountersAndMessages" => {
                monitor.machine.reset();
                Value::Null
            }
            _ => return Err(format!("no method {method}")),
        };
        return Ok(json!({"value": value}));
    } else if let Some(reset_key) = body.get("reset").and_then(|value| value.as_str()) {
        let mut generator = generator::generator();
        for (key, monitor) in generator.monitors.iter_mut() {
            if reset_key == "*" || key == reset_key {
                monitor.machine.reset();
            }
        }
        drop(generator);
        // The red light of a dead transmitter goes out too.
        dead::reset(reset_key.strip_prefix("tx:").unwrap_or(reset_key));
        event(format!("counters and messages reset: {}", if reset_key == "*" { "every monitor" } else { reset_key }));
    } else if let Some(request) = body.get("force") {
        let key = text(request, "key").ok_or("force needs key")?;
        let domain = text(request, "domain").unwrap_or_else(|| "overall".into());
        let mut generator = generator::generator();
        match request.get("status").and_then(|value| value.as_u64()) {
            Some(status) if status <= 3 => {
                let message = text(request, "message").or_else(|| (status > 1).then(|| "forced by the BCP-008 generator".to_string()));
                let place = (key.clone(), domain.clone());
                if generator.forced.len() >= MOST_FORCED && !generator.forced.contains_key(&place) {
                    return Err(format!("{MOST_FORCED} statuses are held: release one first"));
                }
                generator.forced.insert(place, Reading::new(status as u8, message));
                drop(generator);
                event(format!("{key} {domain} held at {status}"));
            }
            Some(_) => return Err("status: 0 … 3".into()),
            None => {
                generator.forced.remove(&(key.clone(), domain.clone()));
                drop(generator);
                event(format!("{key} {domain} back to its reading"));
            }
        }
    } else if body.get("unforce").is_some() {
        generator::generator().forced.clear();
        event("every forced status back to its reading".into());
    } else if let Some(request) = body.get("rack") {
        let slot = text(request, "slot").unwrap_or_else(|| "A".into()).to_uppercase();
        let rack = generator::Rack {
            name: text(request, "name").unwrap_or_default().to_uppercase(),
            modules: request.get("modules").and_then(|value| value.as_u64()).unwrap_or(0) as usize,
            alarms: request
                .get("alarms")
                .and_then(|value| value.as_array())
                .map(|alarms| alarms.iter().filter_map(|alarm| alarm.as_str().map(short)).take(32).collect())
                .unwrap_or_default(),
            at: now_seconds(),
        };
        let mut generator = generator::generator();
        if generator.racks.len() >= MOST_RACKS && !generator.racks.contains_key(&slot) {
            // the rack that was not told for the longest time goes
            let oldest = generator.racks.iter().min_by(|first, second| first.1.at.total_cmp(&second.1.at)).map(|(slot, _)| slot.clone());
            oldest.and_then(|oldest| generator.racks.remove(&oldest));
        }
        generator.racks.insert(slot, rack);
        return Ok(json!({"ok": true}));
    } else if let Some(request) = body.get("remote_reset") {
        let href = text(request, "href").ok_or("remote_reset needs href")?;
        let oid = request.get("oid").and_then(|value| value.as_u64()).ok_or("remote_reset needs oid")? as u32;
        return watch::reset(&href, oid).map(|result| json!({"result": result}));
    } else {
        return Err("expected delay, set, call, reset, force, unforce, rack or remote_reset".into());
    }
    Ok(status())
}

/// Gives the plugin's devices: the generator and the monitor. It reads only counts, and does not start a reading.
///
/// Why: the Tap's plugin list and the NMOS modules show each device of each plugin.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let (monitor_count, delay) = generator::generator_try().map(|generator| (generator.monitors.len(), generator.default_delay)).unwrap_or((0, 3));
    let (looked, live, heard) = watch::facts();
    vec![
        wbs_plugin::Device {
            id: "generator".into(),
            label: "BCP-008 GENERATOR".into(),
            kind: "nmos-status-generator".into(),
            on: monitor_count > 0,
            endpoints: vec!["/api/bcp008#force".into(), "/api/bcp008#delay".into()],
            extra: json!({"monitors": monitor_count, "delay": delay}),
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
    generator::start();
    watch::start();
    dead::start();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_racks_and_the_forced_statuses_have_a_limit() {
        let send = |body: Value| control(body.as_object().unwrap());
        let long = "n".repeat(5000);
        for number in 0..MOST_RACKS + 10 {
            send(json!({"rack": {"slot": format!("slot {number}"), "name": long, "modules": 3, "alarms": [long]}})).unwrap();
        }
        let refused = (0..MOST_FORCED + 10).filter(|number| send(json!({"force": {"key": format!("test {number}"), "status": 3, "message": long}})).is_err()).count();
        assert_eq!(refused, 10);
        assert!(send(json!({"force": {"key": "test 1", "status": 2}})).is_ok(), "one that is held can change");
        let mut generator = generator::generator();
        assert_eq!((generator.racks.len(), generator.forced.len()), (MOST_RACKS, MOST_FORCED));
        let rack = &generator.racks[&format!("SLOT {}", MOST_RACKS + 9)];
        assert_eq!((rack.name.len(), rack.alarms[0].len()), (LONGEST_TEXT, LONGEST_TEXT));
        generator.racks.clear();
        generator.forced.clear();
    }
}
