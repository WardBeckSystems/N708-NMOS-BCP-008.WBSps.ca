// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The GENERATOR's sampler: one reading of each receiver, sender and module of the Tap, before the BCP-008 rules.
//!
//! Why a separate file: the read of the Tap (flows, router, modules, link) is one job. The monitor set and the rules
//! (generator.rs, status.rs) are another. Used by generator.rs: its thread calls Sampler::gather each second while
//! asked.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use wbs_plugin::services;

use crate::generator::{role, uuid};
use crate::status::{Class, Raw, Reading, HEALTHY, INACTIVE, PARTIAL, UNHEALTHY};

/// A flow has stopped when it is not written for this long (seconds).
const STOPPED_SECONDS: f64 = 1.0;
/// The interval (seconds) at which the sampler reads the flow labels and rates again.
const FACTS_EVERY_SECONDS: f64 = 30.0;
/// The interval (seconds) at which the sampler lists the modules' devices again.
const MODULES_EVERY_SECONDS: f64 = 10.0;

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
/// Why: Generator::apply makes or steps one monitor from each entry.
pub(crate) type Entry = (String, &'static str, String, String, String, Option<(&'static str, String)>, Class, Raw);

/// Gives the name of the host's interface (the one with the Tap's address). It finds it once.
///
/// Why: the link domain reads the carrier of this interface. Linux only (`ip`); else no name.
fn interface() -> Option<String> {
    static INTERFACE: OnceLock<Option<String>> = OnceLock::new();
    INTERFACE
        .get_or_init(|| {
            let want = wbs_net::host_ip_version_4().to_string();
            let output = wbs_common::run_command(&["ip", "-o", "-4", "addr", "show"], Duration::from_secs(3))?;
            output.lines().find_map(|line| {
                let words: Vec<&str> = line.split_whitespace().collect();
                let inet_index = words.iter().position(|word| *word == "inet")?;
                (words.get(inet_index + 1)?.split('/').next()? == want).then(|| words.get(1).map(|name| name.trim_end_matches(':').to_string()))?
            })
        })
        .clone()
}

/// Gives a time of day, UTC (Coordinated Universal Time). Why: a message with a time does not change each second, as a
/// count of seconds does.
fn clock(time: f64) -> String {
    let seconds = time.max(0.0) as u64 % 86_400;
    format!("{:02}:{:02}:{:02} UTC", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// Gives the external synchronization reading and its source, from the clock status of this node.
///
/// Why: BCP-008 tells a loss of lock in this domain. A node that was never locked to a PTP (Precision Time Protocol)
/// grandmaster uses no external synchronization: NotUsed, and the source is "internal".
fn synchronization(status: &Value) -> (Reading, String) {
    let grandmaster = || status["grandmaster"].as_str().unwrap_or("internal").to_string();
    let message = status["message"].as_str().unwrap_or("");
    match status["state"].as_str() {
        Some("locked") => (Reading::ok(), grandmaster()),
        Some("lost") => (Reading::new(UNHEALTHY, Some(format!("loss of lock: {message}"))), grandmaster()),
        _ => (Reading::new(INACTIVE, None), "internal".to_string()),
    }
}

/// Gives the link reading: the carrier of the host's interface. Why: each receiver and sender has a link domain.
fn link() -> Reading {
    let Some(name) = interface() else { return Reading::new(HEALTHY, None) };
    match std::fs::read_to_string(format!("/sys/class/net/{name}/operstate")).map(|state| state.trim().to_string()) {
        Ok(state) if state == "down" || state == "lowerlayerdown" => Reading::new(UNHEALTHY, Some(format!("{name} is down"))),
        _ => Reading::ok(),
    }
}

/// The facts of a flow that seldom change. Why: the sampler reads them each FACTS_EVERY_SECONDS, not each second.
#[derive(Clone, Default)]
struct FlowFacts {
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
    facts: HashMap<String, Option<FlowFacts>>,
    facts_at: f64,
    modules: Vec<(String, Vec<wbs_plugin::Device>)>,
    modules_at: f64,
}

impl Sampler {
    /// Reads the head of each flow now, and marks the flows that stopped.
    ///
    /// Why: the connection, essence and module readings depend on which flows run.
    fn heads(&mut self, ids: &[String], now: f64) {
        let media_exchange = services::mxl();
        for id in ids {
            // A look only: a monitor of every flow wants no ring and keeps no writer at work. A plain read here made
            // each listed flow and started each place (Ward-Beck-Audio-Tap#38).
            let head = wbs_mxl::facts_only(|| media_exchange.write_head(id).map(|write_head| write_head as u64).or_else(|| media_exchange.write_index(id)));
            let seen = self.seen.entry(id.clone()).or_insert_with(|| Seen { moved: now, ..Default::default() });
            let first = !std::mem::replace(&mut seen.looked, true);
            match head {
                Some(head) if first => seen.head = head,
                Some(head) if head != seen.head => {
                    seen.ever = true;
                    seen.head = head;
                    seen.moved = now;
                    seen.stopped = false;
                }
                _ => {
                    if seen.ever && !seen.stopped && now - seen.moved > STOPPED_SECONDS {
                        seen.stopped = true;
                        seen.stops += 1;
                    }
                }
            }
        }
    }

    /// Tells if a flow was written and has not stopped. Why: each reading asks it for each flow.
    fn running(&self, id: &str) -> bool {
        self.seen.get(id).is_some_and(|seen| seen.ever && !seen.stopped)
    }

    /// Gives the facts of a flow, from the cache or from the MXL (Media eXchange Layer) pool. Why: the stream reading
    /// compares the rates.
    fn facts(&mut self, id: &str) -> Option<FlowFacts> {
        if let Some(facts) = self.facts.get(id) {
            return facts.clone();
        }
        let facts = services::mxl().flow_information(id).map(|flow| FlowFacts { label: flow.label, rate: flow.sample_rate, channels: flow.channel_count });
        self.facts.insert(id.to_string(), facts.clone());
        facts
    }

    /// Gives the label of a flow, or its id. Why: the messages and the rows name flows by their labels.
    fn label(&mut self, id: &str) -> String {
        self.facts(id).map(|facts| facts.label).filter(|label| !label.is_empty()).unwrap_or_else(|| id.to_string())
    }

    /// Takes one reading of each receiver, sender and module.
    ///
    /// Why: the sampler thread gives this reading to Generator::apply each second.
    pub(crate) fn gather(&mut self, now: f64) -> Vec<Entry> {
        let host = wbs_sdp::host_name();
        let media_exchange = services::mxl();
        if now - self.facts_at > FACTS_EVERY_SECONDS {
            self.facts.clear();
            self.facts_at = now;
        }
        let router = services::router().status();
        let outputs: Vec<Value> = router["outputs"].as_array().cloned().unwrap_or_default();
        let mut ids = media_exchange.flow_ids();
        ids.sort();
        ids.dedup();
        let mut flows: Vec<String> = ids.clone();
        for output in &outputs {
            for flow_value in std::iter::once(&output["flow"]).chain(output["inputs"].as_array().into_iter().flatten()) {
                if let Some(flow) = flow_value.as_str().filter(|flow| !flow.is_empty()) {
                    if !flows.iter().any(|known| known == flow) {
                        flows.push(flow.to_string());
                    }
                }
            }
        }
        // The modules' devices. Some are slow to list, so list them only each MODULES_EVERY_SECONDS.
        if self.modules.is_empty() || now - self.modules_at > MODULES_EVERY_SECONDS {
            self.modules_at = now;
            self.modules = wbs_plugin::plugins()
                .into_iter()
                .filter(|plugin| !plugin.name().contains(['/', '.', ' ']) && plugin.name() != "params")
                .map(|plugin| (plugin.name().to_string(), if plugin.name() == "bcp008" { Vec::new() } else { plugin.devices() }))
                .collect();
        }
        for (_, devices) in &self.modules {
            for device in devices.iter().filter(|device| device.on) {
                for flow in device.writes.iter().chain(device.reads.iter()) {
                    if !flows.contains(flow) && ids.binary_search(flow).is_ok() {
                        flows.push(flow.clone());
                    }
                }
            }
        }
        self.heads(&flows, now);
        // The flows that something reads: routed to a destination, or read by a device that is on. A generator that
        // nobody reads sleeps. That is idle, not unhealthy.
        let mut read: std::collections::HashSet<String> = outputs
            .iter()
            .flat_map(|output| output["inputs"].as_array().into_iter().flatten())
            .filter_map(|input| input.as_str().map(String::from))
            .collect();
        for (_, devices) in &self.modules {
            for device in devices.iter().filter(|device| device.on) {
                read.extend(device.reads.iter().cloned());
            }
        }
        self.seen.retain(|flow, _| flows.contains(flow));
        let link = link();
        let (sync, sync_source) = synchronization(&services::aoip().clock_status());
        let mut entries: Vec<Entry> = Vec::new();
        // The clock of the node: a monitor of its own, so that a loss of lock shows with no flow at all.
        entries.push((
            "clock:node".into(), "modules", "node-clock".into(), "CLOCK".into(), sync_source.clone(),
            Some(("node", uuid(&format!("wbs-tap-node:{host}")))), Class::Status,
            Raw { active: sync.status != INACTIVE, domains: [Reading::ok(), sync.clone(), Reading::new(INACTIVE, None), Reading::ok()], ..Default::default() },
        ));

        // Receivers: the router's destinations.
        for output in &outputs {
            let Some(flow) = output["flow"].as_str().filter(|flow| !flow.is_empty()) else { continue };
            let inputs: Vec<String> = output["inputs"].as_array().into_iter().flatten().filter_map(|input| input.as_str().map(String::from)).collect();
            let rate = self.facts(flow).map(|facts| facts.rate).unwrap_or(0);
            let names: Vec<String> = inputs.iter().map(|input| self.label(input)).collect();
            let down: Vec<String> = inputs.iter().zip(&names).filter(|(input, _)| !self.running(input)).map(|(_, name)| name.clone()).collect();
            let connection = if inputs.is_empty() {
                Reading::new(INACTIVE, None)
            } else if down.is_empty() {
                Reading::ok()
            } else if down.len() < inputs.len() {
                Reading::new(PARTIAL, Some(format!("lost: {}", down.join(", "))))
            } else {
                Reading::new(UNHEALTHY, Some(format!("no packets: {}", down.join(", "))))
            };
            let mut stream = Reading::ok();
            for (input, name) in inputs.iter().zip(&names) {
                match self.facts(input) {
                    None => {
                        stream = Reading::new(UNHEALTHY, Some(format!("cannot decode: no flow {input}")));
                        break;
                    }
                    Some(facts) if rate != 0 && facts.rate != 0 && rate != facts.rate => {
                        stream = Reading::new(PARTIAL, Some(format!("{name} at {} Hz into {rate} Hz", facts.rate)));
                    }
                    _ => {}
                }
            }
            let label = output["label"].as_str().filter(|label| !label.is_empty()).map(String::from).unwrap_or_else(|| self.label(flow));
            let lost = inputs.iter().zip(&names).map(|(input, name)| (name.clone(), self.seen.get(input).map(|seen| seen.stops).unwrap_or(0))).collect();
            let sub = if inputs.is_empty() { "nothing routed".to_string() } else { names.join(" + ") };
            entries.push((
                format!("rx:{flow}"), "receivers", format!("rx-{}", role(flow)), label, sub,
                Some(("receiver", uuid(&format!("wbs-console-receiver:{host}:{flow}")))), Class::Receiver,
                Raw { active: !inputs.is_empty(), domains: [link.clone(), connection, sync.clone(), stream], sync_source: Some(sync_source.clone()), lost, late: Vec::new() },
            ));
        }

        // Senders: each flow.
        for flow in &ids {
            let seen = self.seen.get(flow).cloned().unwrap_or_default();
            let wanted = read.contains(flow);
            let active = seen.ever && (!seen.stopped || wanted);
            let essence = if !active {
                Reading::new(INACTIVE, None)
            } else if seen.stopped {
                Reading::new(UNHEALTHY, Some(format!("not written since {}, and it is read", clock(seen.moved))))
            } else {
                Reading::ok()
            };
            let facts = self.facts(flow);
            let sub = facts.as_ref().map(|facts| format!("{} ch · {} Hz", facts.channels, facts.rate)).unwrap_or_default();
            entries.push((
                format!("tx:{flow}"), "senders", format!("tx-{}", role(flow)), self.label(flow), sub,
                Some(("sender", uuid(&format!("wbs-console-sender:{host}:{flow}")))), Class::Sender,
                Raw { active, domains: [link.clone(), Reading::ok(), sync.clone(), essence], sync_source: Some(sync_source.clone()),
                      lost: vec![("stops".into(), seen.stops)], late: Vec::new() },
            ));
        }

        // The dead transmitters (dead.rs): red, until the flow is written again or RESET.
        for (id, dead) in crate::dead::watch().dead.iter().filter(|(id, _)| !ids.contains(id)) {
            let gone = Reading::new(UNHEALTHY, Some(format!("DEAD: writer gone since {}, flow cleared", clock(dead.at))));
            entries.push((
                format!("tx:{id}"), "senders", format!("tx-{}", role(id)), dead.label.clone(), "dead".into(),
                Some(("sender", uuid(&format!("wbs-console-sender:{host}:{id}")))), Class::Sender,
                Raw { active: true, domains: [link.clone(), Reading::ok(), sync.clone(), gone], sync_source: Some(sync_source.clone()), ..Default::default() },
            ));
        }

        // Modules.
        let modules = std::mem::take(&mut self.modules);
        for (name, devices) in &modules {
            let on: Vec<&wbs_plugin::Device> = devices.iter().filter(|device| device.on).collect();
            let writes: Vec<String> = on.iter().flat_map(|device| device.writes.iter()).filter(|flow| self.seen.contains_key(*flow)).cloned().collect();
            let reads: Vec<String> = on.iter().flat_map(|device| device.reads.iter()).filter(|flow| self.seen.contains_key(*flow)).cloned().collect();
            let writes_down: Vec<String> = writes
                .iter()
                .filter(|flow| !self.running(flow) && read.contains(*flow))
                .cloned()
                .collect::<Vec<_>>()
                .iter()
                .map(|flow| self.label(flow))
                .collect();
            let reads_down: Vec<String> = reads.iter().filter(|flow| !self.running(flow)).cloned().collect::<Vec<_>>().iter().map(|flow| self.label(flow)).collect();
            let few = |labels: &[String]| if labels.len() > 3 { format!("{} and {} more", labels[..3].join(", "), labels.len() - 3) } else { labels.join(", ") };
            let reading = if !writes.is_empty() && writes_down.len() == writes.len() {
                Reading::new(UNHEALTHY, Some(format!("not writing: {}", few(&writes_down))))
            } else if !writes_down.is_empty() {
                Reading::new(PARTIAL, Some(format!("not writing: {}", few(&writes_down))))
            } else if !reads_down.is_empty() {
                Reading::new(PARTIAL, Some(format!("input stopped: {}", few(&reads_down))))
            } else {
                Reading::ok()
            };
            entries.push((
                format!("mod:{name}"), "modules", role(name), name.to_uppercase(), format!("{}/{} on", on.len(), devices.len()),
                Some(("device", uuid(&format!("wbs-is12-device:{host}:{name}")))), Class::Status,
                Raw { active: !on.is_empty(), domains: [Reading::ok(), reading, Reading::new(INACTIVE, None), Reading::ok()], ..Default::default() },
            ));
        }
        self.modules = modules;
        entries
    }
}

/// The unit test of the synchronization reading.
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_loss_of_lock_is_unhealthy() {
        let reading = |state: &str| synchronization(&json!({"state": state, "grandmaster": "aa-bb", "message": "grandmaster aa-bb is not heard"}));
        assert_eq!(reading("locked"), (Reading::ok(), "aa-bb".to_string()));
        assert_eq!(reading("lost").0.status, UNHEALTHY);
        assert_eq!(reading("lost").0.message.as_deref(), Some("loss of lock: grandmaster aa-bb is not heard"));
        assert_eq!(reading("unlocked"), (Reading::new(INACTIVE, None), "internal".to_string()));
        assert_eq!(synchronization(&Value::Null).0.status, INACTIVE);
    }
}
