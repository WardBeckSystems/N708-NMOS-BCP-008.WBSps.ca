// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The MONITOR: each BCP-008 status monitor that the Tap hears, with its live traffic lights (user, 2026-12-12: "this
//! should recieve the status").
//!
//! The IS-12 controls are the ones that NMOS (Networked Media Open Specifications) IS-12 hears (GET /api/is12 →
//! receive.endpoints: Bonjour nodes, query APIs (Application Programming Interfaces), URLs (Uniform Resource Locators)
//! added by hand, this Tap's own). The monitor opens and walks each one (GetMemberDescriptors, recurse). It keeps
//! a control open only if it holds an NcStatusMonitor or a class derived from it (class [1, 2, 2, …]). Then it reads
//! each property, subscribes to each monitor and keeps the property-changed notifications. (BCP-008: controllers
//! subscribe, they do not poll.) It closes a device with no monitors and looks at it again a minute later. It runs only
//! while asked (the face shows). 20 seconds after the last ask, each connection closes.
//!
//! Why a separate file: the monitor is one job, apart from the generator. Used by lib.rs (the status, the devices,
//! remote_reset and the start).

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

/// The connections stay open for this long after the last ask.
const KEEP_OPEN: Duration = Duration::from_secs(20);
/// A device with no monitors, or with an error, is looked at again after this time (seconds).
const AGAIN_SECONDS: f64 = 60.0;
/// The maximum number of devices open or opening at the same time. Why: many nodes must not use all the threads.
const MAXIMUM_OPEN: usize = 48;

/// A command to an open device: (oid, methodId, arguments, reply). Why: remote_reset sends it to the client thread.
type Command = (u32, Value, Value, Sender<Value>);

/// One IS-12 control that the monitor heard: its state and its monitors.
///
/// Why: the face lists each device with monitors, and the looker opens each one again when it is time.
#[derive(Default)]
pub struct Remote {
    pub label: String,
    pub node: String,
    pub mine: bool,
    /// connecting | walking | live | none (no monitors) | error | closed.
    pub state: String,
    pub error: Option<String>,
    pub tried: f64,
    /// oid → {oid, role, classId, label, `props` (the properties): {"3p1": …}}.
    pub monitors: BTreeMap<u32, Value>,
    pub notifications: u64,
    commands: Option<Sender<Command>>,
}

impl Remote {
    /// True when no client thread works on it.
    fn idle(&self) -> bool {
        matches!(self.state.as_str(), "" | "none" | "error" | "closed")
    }
}

/// Removes the controls that are no longer in `endpoints`, but not one that a client thread still has open. Why: a
/// node that comes with a new address each time must not fill the list.
fn forget_gone(remotes: &mut BTreeMap<String, Remote>, endpoints: &[Value]) {
    let listed: std::collections::HashSet<&str> = endpoints.iter().filter_map(|endpoint| endpoint["href"].as_str()).collect();
    remotes.retain(|href, remote| listed.contains(href.as_str()) || !remote.idle());
}

/// Gives the controls heard, by URL (Uniform Resource Locator), locked. Why: the looker, the clients and the API
/// (Application Programming Interface) share them.
fn remotes() -> MutexGuard<'static, BTreeMap<String, Remote>> {
    static REMOTES: OnceLock<Mutex<BTreeMap<String, Remote>>> = OnceLock::new();
    REMOTES.get_or_init(|| Mutex::new(BTreeMap::new())).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The time of the last ask. Why: the monitor runs only for KEEP_OPEN after it.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// Records an ask (the face shows). Why: the monitor runs only while asked.
pub fn ask() {
    *ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
}

/// Tells if the last ask was less than KEEP_OPEN ago. Why: the looker and the clients stop when nobody asks.
fn asked() -> bool {
    ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_some_and(|asked_at| asked_at.elapsed() < KEEP_OPEN)
}

/// Gives the property ids (level, index) of a monitor of `class`. Why: the client reads each property once.
fn property_ids(class: &[i64]) -> Vec<(u32, u32)> {
    let mut property_ids: Vec<(u32, u32)> = vec![(1, 6), (1, 7), (3, 1), (3, 2), (3, 3)];
    if class.len() >= 4 {
        property_ids.extend((1..=14).map(|index| (4, index)));
    }
    property_ids
}

/// Gives a class id as a list of numbers. Why: the class tells a monitor, a block and the counters' method.
fn class_numbers(class_id: &Value) -> Vec<i64> {
    class_id.as_array().map(|parts| parts.iter().filter_map(|part| part.as_i64()).collect()).unwrap_or_default()
}

/// Starts the looker thread. Why: lib.rs start() calls it once.
pub fn start() {
    std::thread::Builder::new().name("bcp008-watch".into()).spawn(looker).ok();
}

/// Each 2 seconds while asked: gets the IS-12 controls that NMOS IS-12 heard, and starts a client for each one that is
/// due.
///
/// Why: new nodes come and go. A client opens each one, up to MAXIMUM_OPEN at a time.
fn looker() {
    while !wbs_common::is_shutting_down() {
        std::thread::sleep(Duration::from_secs(2));
        if !asked() {
            continue;
        }
        let Some(Ok(wbs_plugin::Reply::Json(_, bytes))) = wbs_plugin::route_get("/api/is12", "") else { continue };
        let is12_status: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        let now = wbs_common::now_seconds();
        let endpoints = is12_status["receive"]["endpoints"].as_array().cloned().unwrap_or_default();
        let mut remotes_guard = remotes();
        forget_gone(&mut remotes_guard, &endpoints);
        let open = remotes_guard.values().filter(|remote| remote.commands.is_some() || remote.state == "connecting" || remote.state == "walking").count();
        let mut room = MAXIMUM_OPEN.saturating_sub(open);
        for endpoint in endpoints {
            let Some(href) = endpoint["href"].as_str().map(String::from) else { continue };
            let remote = remotes_guard.entry(href.clone()).or_default();
            remote.label = endpoint["label"].as_str().unwrap_or(&href).to_string();
            remote.node = endpoint["node"].as_str().unwrap_or("").to_string();
            remote.mine = endpoint["mine"].as_bool().unwrap_or(false);
            let idle = remote.idle();
            // This Tap's own generator: look again soon. Its monitors come with its first reading.
            let again = if remote.mine && href.ends_with("/bcp008") { 5.0 } else { AGAIN_SECONDS };
            if idle && room > 0 && (remote.state.is_empty() || remote.state == "closed" || now - remote.tried > again) {
                room -= 1;
                remote.state = "connecting".into();
                remote.tried = now;
                remote.error = None;
                std::thread::Builder::new()
                    .name("bcp008-client".into())
                    .spawn(move || {
                        let result = client(&href);
                        let mut all = remotes();
                        if let Some(remote) = all.get_mut(&href) {
                            remote.commands = None;
                            match result {
                                Ok(found) => {
                                    remote.state = if found { "closed".into() } else { "none".into() };
                                    remote.monitors.clear();
                                }
                                Err(error) => {
                                    remote.state = "error".into();
                                    remote.error = Some(error);
                                    remote.monitors.clear();
                                }
                            }
                        }
                    })
                    .ok();
            }
        }
    }
}

/// Sets the state of a control. Why: the face shows the state of each control.
fn set_state(href: &str, state: &str) {
    if let Some(remote) = remotes().get_mut(href) {
        remote.state = state.into();
    }
}

/// An open IS-12 WebSocket to one device. Why: the client sends commands and reads the notifications on it.
struct Connection {
    socket: WebSocket<TcpStream>,
    next: u64,
    href: String,
}

impl Connection {
    /// Sends commands in one message and waits at most 10 seconds for the responses. It applies the notifications that
    /// come between.
    ///
    /// Why: the walk, the property reads and the reset are IS-12 commands.
    fn call(&mut self, commands: &[(u32, Value, Value)]) -> Result<Vec<Value>, String> {
        if commands.is_empty() {
            return Ok(Vec::new());
        }
        if self.next + commands.len() as u64 > 65535 {
            self.next = 1;
        }
        let first = self.next;
        let list: Vec<Value> = commands
            .iter()
            .enumerate()
            .map(|(position, (oid, method, arguments))| json!({"handle": first + position as u64, "oid": oid, "methodId": method, "arguments": arguments}))
            .collect();
        self.next += commands.len() as u64;
        self.socket.send(Message::text(json!({"messageType": 0, "commands": list}).to_string())).map_err(|error| error.to_string())?;
        let mut got: HashMap<u64, Value> = HashMap::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while got.len() < commands.len() {
            if Instant::now() > deadline {
                return Err("no answer in 10 s".into());
            }
            match self.read()? {
                Some(message) if message["messageType"] == 1 => {
                    for response in message["responses"].as_array().into_iter().flatten() {
                        if let Some(handle) = response["handle"].as_u64() {
                            got.insert(handle, response["result"].clone());
                        }
                    }
                }
                Some(message) if message["messageType"] == 2 => self.apply(&message),
                Some(message) if message["messageType"] == 5 => {
                    return Err(format!("device error {}: {}", message["status"], message["errorMessage"].as_str().unwrap_or("")))
                }
                _ => {}
            }
        }
        Ok((0..commands.len()).map(|position| got.remove(&(first + position as u64)).unwrap_or(Value::Null)).collect())
    }

    /// Reads one message, or None after the read timeout. Why: the client must also check the asks and the commands.
    fn read(&mut self) -> Result<Option<Value>, String> {
        match self.socket.read() {
            Ok(Message::Text(text)) => Ok(serde_json::from_str(text.as_str()).ok()),
            Ok(Message::Close(_)) => Err("closed by the device".into()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(input_output_error))
                if matches!(input_output_error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
            {
                Ok(None)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// Puts the property-changed notifications into the monitors. Why: the lights change by notification, not by poll.
    fn apply(&self, message: &Value) {
        let mut all = remotes();
        let Some(remote) = all.get_mut(&self.href) else { return };
        for notification in message["notifications"].as_array().into_iter().flatten() {
            let property_id = &notification["eventData"]["propertyId"];
            let (Some(oid), Some(level), Some(index)) = (notification["oid"].as_u64(), property_id["level"].as_u64(), property_id["index"].as_u64()) else { continue };
            remote.notifications += 1;
            if let Some(monitor) = remote.monitors.get_mut(&(oid as u32)) {
                monitor["props"][format!("{level}p{index}")] = notification["eventData"]["value"].clone();
                monitor["changed"] = json!(wbs_common::now_seconds());
            }
        }
    }
}

/// Gives the host and port of a ws:// URL (port 80 when not given). wss:// is not supported.
///
/// Why: the client opens the TCP (Transmission Control Protocol) connection itself, with a timeout.
fn parse_websocket(href: &str) -> Result<(String, u16), String> {
    let rest = href.strip_prefix("ws://").ok_or("not a ws:// URL (wss:// is not supported)")?;
    let host_and_port = rest.split('/').next().unwrap_or("");
    match host_and_port.rsplit_once(':') {
        Some((host, port)) => Ok((host.trim_matches(['[', ']']).to_string(), port.parse().map_err(|_| "bad port")?)),
        None => Ok((host_and_port.to_string(), 80)),
    }
}

/// Opens one device, walks it, reads and subscribes to its monitors, and stays open while asked.
/// Gives Ok(true) when it had monitors (closed when nobody asks), Ok(false) when it had none.
///
/// Why: each device that the looker finds runs in its own client thread.
fn client(href: &str) -> Result<bool, String> {
    let (host, port) = parse_websocket(href)?;
    let address = (host.as_str(), port).to_socket_addrs().map_err(|error| error.to_string())?.next().ok_or("no address")?;
    let stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(|error| format!("connect: {error}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let (socket, _) = tungstenite::client(href, stream).map_err(|error| format!("WebSocket: {error}"))?;
    let mut connection = Connection { socket, next: 1, href: href.to_string() };
    connection.socket.get_mut().set_read_timeout(Some(Duration::from_millis(100))).ok();
    set_state(href, "walking");
    let walk = connection.call(&[(1, json!({"level": 2, "index": 1}), json!({"recurse": true}))])?.remove(0);
    if walk["status"] != 200 {
        return Err(format!("GetMemberDescriptors: {} {}", walk["status"], walk["errorMessage"].as_str().unwrap_or("")));
    }
    let found: Vec<Value> =
        walk["value"].as_array().into_iter().flatten().filter(|member| class_numbers(&member["classId"]).starts_with(&[1, 2, 2])).cloned().collect();
    if found.is_empty() {
        let _ = connection.socket.close(None);
        return Ok(false);
    }
    // Each property of each monitor.
    let mut commands = Vec::new();
    for member in &found {
        let oid = member["oid"].as_u64().unwrap_or(0) as u32;
        for (level, index) in property_ids(&class_numbers(&member["classId"])) {
            commands.push((oid, json!({"level": 1, "index": 1}), json!({"id": {"level": level, "index": index}})));
        }
    }
    // Send in groups of 500 commands, so that a big device answers each group in time.
    let mut answers = Vec::new();
    for chunk in commands.chunks(500) {
        answers.extend(connection.call(chunk)?);
    }
    let mut monitors: BTreeMap<u32, Value> = BTreeMap::new();
    for ((oid, _, arguments), answer) in commands.iter().zip(answers) {
        let monitor = monitors.entry(*oid).or_insert_with(|| {
            let descriptor = found.iter().find(|member| member["oid"] == *oid).cloned().unwrap_or(Value::Null);
            json!({"oid": oid, "role": descriptor["role"], "classId": descriptor["classId"], "label": descriptor["description"], "owner": descriptor["owner"], "props": {}})
        });
        if answer["status"] == 200 {
            let id = &arguments["id"];
            monitor["props"][format!("{}p{}", id["level"], id["index"])] = answer["value"].clone();
        }
    }
    // The monitors and the blocks that hold them. When a block adds or removes a member, the client walks again.
    let blocks: Vec<u32> = walk["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|member| class_numbers(&member["classId"]).starts_with(&[1, 1]) && found.iter().any(|monitor| monitor["owner"] == member["oid"]))
        .filter_map(|member| member["oid"].as_u64().map(|oid| oid as u32))
        .chain(std::iter::once(1))
        .collect();
    let oids: Vec<u32> = monitors.keys().copied().chain(blocks.iter().copied()).collect();
    let (command_sender, command_receiver): (Sender<Command>, Receiver<Command>) = channel();
    {
        let mut all = remotes();
        if let Some(remote) = all.get_mut(href) {
            remote.monitors = monitors;
            remote.state = "live".into();
            remote.commands = Some(command_sender);
        }
    }
    connection.socket.send(Message::text(json!({"messageType": 3, "subscriptions": oids}).to_string())).map_err(|error| error.to_string())?;
    while asked() && !wbs_common::is_shutting_down() {
        match connection.read()? {
            Some(message) if message["messageType"] == 2 => {
                let members = message["notifications"].as_array().into_iter().flatten().any(|notification| {
                    notification["eventData"]["propertyId"] == json!({"level": 2, "index": 2})
                        && notification["oid"].as_u64().is_some_and(|oid| blocks.contains(&(oid as u32)))
                });
                if members {
                    // Walk again at once: the looker sees the device closed.
                    break;
                }
                connection.apply(&message)
            }
            Some(message) if message["messageType"] == 5 => {
                return Err(format!("device error {}: {}", message["status"], message["errorMessage"].as_str().unwrap_or("")))
            }
            _ => {}
        }
        while let Ok((oid, method, arguments, reply)) = command_receiver.try_recv() {
            let result = connection
                .call(&[(oid, method, arguments)])
                .map(|mut results| results.remove(0))
                .unwrap_or_else(|error| json!({"status": 500, "errorMessage": error}));
            let _ = reply.send(result);
        }
    }
    let _ = connection.socket.close(None);
    let _ = connection.socket.flush();
    Ok(true)
}

/// Invokes ResetCountersAndMessages on a monitor that the Tap heard (4m3 on a receiver monitor, 4m2 on a sender
/// monitor). Waits at most 5 seconds.
///
/// Why: RESET on the face's MONITOR rows (POST {"remote_reset"}).
pub fn reset(href: &str, oid: u32) -> Result<Value, String> {
    let (command_sender, class) = {
        let remotes_guard = remotes();
        let remote = remotes_guard.get(href).ok_or("not heard")?;
        (remote.commands.clone().ok_or("not open")?, remote.monitors.get(&oid).map(|monitor| class_numbers(&monitor["classId"])).ok_or("no such monitor")?)
    };
    let index = match class.as_slice() {
        [1, 2, 2, 1, ..] => 3,
        [1, 2, 2, 2, ..] => 2,
        _ => return Err("a status monitor has no counters to reset".into()),
    };
    let (reply_sender, reply_receiver) = channel();
    command_sender.send((oid, json!({"level": 4, "index": index}), json!({}), reply_sender)).map_err(|_| "closed")?;
    reply_receiver.recv_timeout(Duration::from_secs(5)).map_err(|_| "no answer in 5 s".to_string())
}

/// Gives the monitor's part of GET /api/bcp008: the devices with monitors, and the count of controls in each state.
///
/// Why: the face shows the MONITOR from it. The call is an ask.
pub fn status() -> Value {
    ask();
    let remotes_guard = remotes();
    let devices: Vec<Value> = remotes_guard
        .iter()
        .filter(|(_, remote)| !remote.monitors.is_empty() || remote.state == "error")
        .map(|(href, remote)| json!({"href": href, "label": remote.label, "node": remote.node, "mine": remote.mine, "state": remote.state, "error": remote.error,
                              "notifications": remote.notifications, "monitors": remote.monitors.values().cloned().collect::<Vec<_>>()}))
        .collect();
    let mut counts = Map::new();
    for remote in remotes_guard.values() {
        let state = if remote.state.is_empty() { "new" } else { remote.state.as_str() };
        let state_count = counts.get(state).and_then(|count| count.as_u64()).unwrap_or(0) + 1;
        counts.insert(state.into(), json!(state_count));
    }
    json!({"devices": devices, "looked": remotes_guard.len(), "states": counts})
}

/// Gives (controls looked at, controls open with monitors, monitors heard). Why: the plugin's devices list shows them.
pub fn facts() -> (usize, usize, usize) {
    let remotes_guard = remotes();
    (remotes_guard.len(), remotes_guard.values().filter(|remote| remote.state == "live").count(), remotes_guard.values().map(|remote| remote.monitors.len()).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_that_is_gone_is_forgotten() {
        let remote = |state: &str| Remote { state: state.into(), ..Remote::default() };
        let mut remotes = BTreeMap::from([("ws://a".to_string(), remote("none")), ("ws://b".to_string(), remote("error")), ("ws://c".to_string(), remote("live"))]);
        forget_gone(&mut remotes, &[json!({"href": "ws://a"})]);
        assert_eq!(remotes.keys().collect::<Vec<_>>(), ["ws://a", "ws://c"], "an open one goes after it closes");
    }
}
