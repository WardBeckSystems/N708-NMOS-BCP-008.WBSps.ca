// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The GENERATOR's sampler: one reading of each receiver, sender and module of the Tap, before the BCP-008 rules.
//!
//! Why a separate file: the read of the Tap (flows, router, modules, link) is one job. The monitor set and the rules
//! (gen.rs, status.rs) are another. Used by gen.rs: its thread calls Sampler::gather each second while asked.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use wbs_plugin::services;

use crate::gen::{role, uuid};
use crate::status::{Class, Raw, Reading, HEALTHY, INACTIVE, PARTIAL, UNHEALTHY};

/// A flow has stopped when it is not written for this long (seconds).
const STOPPED_S: f64 = 1.0;
/// The interval (seconds) at which the sampler reads the flow labels and rates again.
const INFO_EVERY_S: f64 = 30.0;
/// The interval (seconds) at which the sampler lists the modules' devices again.
const MODULES_EVERY_S: f64 = 10.0;

/// The watched write head of one flow, and its stops.
///
/// Why: a flow that stops is Unhealthy, and its stops are the counters.
#[derive(Clone, Debug, Default)]
struct Seen {
    head: u64,
    moved: f64,
    ever: bool,
    stopped: bool,
    stops: u64,
    looked: bool,
}

/// One reading of one item, before the rules: (key, group, role, label, second line, touchpoint, class, raw).
///
/// Why: Gen::apply makes or steps one monitor from each entry.
pub(crate) type Entry = (String, &'static str, String, String, String, Option<(&'static str, String)>, Class, Raw);

/// Gives the name of the host's interface (the one with the Tap's address). It finds it once.
///
/// Why: the link domain reads the carrier of this interface. Linux only (`ip`); else no name.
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

/// Gives a time of day, UTC. Why: a message with a time does not change each second, as a count of seconds does.
fn clock(t: f64) -> String {
    let s = t.max(0.0) as u64 % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

/// Gives the link reading: the carrier of the host's interface. Why: each receiver and sender has a link domain.
fn link() -> Reading {
    let Some(n) = iface() else { return Reading::new(HEALTHY, None) };
    match std::fs::read_to_string(format!("/sys/class/net/{n}/operstate")).map(|s| s.trim().to_string()) {
        Ok(s) if s == "down" || s == "lowerlayerdown" => Reading::new(UNHEALTHY, Some(format!("{n} is down"))),
        _ => Reading::ok(),
    }
}

/// The facts of a flow that seldom change. Why: the sampler reads them each INFO_EVERY_S, not each second.
#[derive(Clone, Default)]
struct Info {
    label: String,
    rate: u32,
    channels: usize,
}

/// The sampler's memory between readings: the heads, the flow facts and the modules' devices.
///
/// Why: a stop shows only against the last head. The thread drops the memory when nobody asks.
#[derive(Default)]
pub(crate) struct Sampler {
    seen: HashMap<String, Seen>,
    info: HashMap<String, Option<Info>>,
    info_at: f64,
    modules: Vec<(String, Vec<wbs_plugin::Device>)>,
    modules_at: f64,
}

impl Sampler {
    /// Reads the head of each flow now, and marks the flows that stopped.
    ///
    /// Why: the connection, essence and module readings depend on which flows run.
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

    /// Tells if a flow was written and has not stopped. Why: each reading asks it for each flow.
    fn running(&self, id: &str) -> bool {
        self.seen.get(id).is_some_and(|s| s.ever && !s.stopped)
    }

    /// Gives the facts of a flow, from the cache or from the MXL pool. Why: the stream reading compares the rates.
    fn info(&mut self, id: &str) -> Option<Info> {
        if let Some(i) = self.info.get(id) {
            return i.clone();
        }
        let i = services::mxl().flow_info(id).map(|f| Info { label: f.label, rate: f.sample_rate, channels: f.channel_count });
        self.info.insert(id.to_string(), i.clone());
        i
    }

    /// Gives the label of a flow, or its id. Why: the messages and the rows name flows by their labels.
    fn label(&mut self, id: &str) -> String {
        self.info(id).map(|i| i.label).filter(|l| !l.is_empty()).unwrap_or_else(|| id.to_string())
    }

    /// Takes one reading of each receiver, sender and module.
    ///
    /// Why: the sampler thread gives this reading to Gen::apply each second.
    pub(crate) fn gather(&mut self, now: f64) -> Vec<Entry> {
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
        // The modules' devices. Some are slow to list, so list them only each MODULES_EVERY_S.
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
        // The flows that something reads: routed to a destination, or read by a device that is on. A generator that
        // nobody reads sleeps. That is idle, not unhealthy.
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

        // Receivers: the router's destinations.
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

        // Senders: each flow.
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

        // The dead transmitters (dead.rs): red, until the flow is written again or RESET.
        for (id, d) in crate::dead::watch().dead.iter().filter(|(id, _)| !ids.contains(id)) {
            let gone = Reading::new(UNHEALTHY, Some(format!("DEAD: writer gone since {}, flow cleared", clock(d.at))));
            out.push((
                format!("tx:{id}"), "senders", format!("tx-{}", role(id)), d.label.clone(), "dead".into(),
                Some(("sender", uuid(&format!("wbs-console-sender:{host}:{id}")))), Class::Sender,
                Raw { active: true, domains: [link.clone(), Reading::ok(), sync.clone(), gone], sync_source: Some("internal".into()), ..Default::default() },
            ));
        }

        // Modules.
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
