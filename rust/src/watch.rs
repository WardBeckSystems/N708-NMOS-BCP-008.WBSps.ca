// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The MONITOR: each BCP-008 status monitor that the Tap hears, with its live traffic lights (user, 2026-12-12: "this
//! should recieve the status").
//!
//! The IS-12 controls are the ones that NMOS IS-12 hears (GET /api/is12 → receive.endpoints: Bonjour nodes, query APIs,
//! URLs added by hand, this Tap's own). The monitor opens and walks each one (GetMemberDescriptors, recurse). It keeps
//! a control open only if it holds an NcStatusMonitor or a class derived from it (class [1, 2, 2, …]). Then it reads
//! each property, subscribes to each monitor and keeps the property-changed notifications. (BCP-008: controllers
//! subscribe, they do not poll.) It closes a device with no monitors and looks at it again a minute later. It runs only
//! while asked (the face shows). 20 s after the last ask, each connection closes.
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
const AGAIN_S: f64 = 60.0;
/// The maximum number of devices open or opening at the same time. Why: many nodes must not use all the threads.
const MAX_OPEN: usize = 48;

/// A command to an open device: (oid, methodId, arguments, reply). Why: remote_reset sends it to the client thread.
type Cmd = (u32, Value, Value, Sender<Value>);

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
    /// oid → {oid, role, classId, label, props: {"3p1": …}}.
    pub monitors: BTreeMap<u32, Value>,
    pub notifications: u64,
    tx: Option<Sender<Cmd>>,
}

/// Gives the controls heard, by URL, locked. Why: the looker, the clients and the API share them.
fn remotes() -> MutexGuard<'static, BTreeMap<String, Remote>> {
    static R: OnceLock<Mutex<BTreeMap<String, Remote>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(BTreeMap::new())).lock().unwrap_or_else(|e| e.into_inner())
}

/// The time of the last ask. Why: the monitor runs only for KEEP_OPEN after it.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// Records an ask (the face shows). Why: the monitor runs only while asked.
pub fn ask() {
    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// Tells if the last ask was less than KEEP_OPEN ago. Why: the looker and the clients stop when nobody asks.
fn asked() -> bool {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < KEEP_OPEN)
}

/// Gives the property ids (level, index) of a monitor of `class`. Why: the client reads each property once.
fn prop_ids(class: &[i64]) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = vec![(1, 6), (1, 7), (3, 1), (3, 2), (3, 3)];
    if class.len() >= 4 {
        v.extend((1..=14).map(|i| (4, i)));
    }
    v
}

/// Gives a class id as a list of numbers. Why: the class tells a monitor, a block and the counters' method.
fn ids(v: &Value) -> Vec<i64> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default()
}

/// Starts the looker thread. Why: lib.rs start() calls it once.
pub fn start() {
    std::thread::Builder::new().name("bcp008-watch".into()).spawn(looker).ok();
}

/// Each 2 s while asked: gets the IS-12 controls that NMOS IS-12 heard, and starts a client for each one that is due.
///
/// Why: new nodes come and go. A client opens each one, up to MAX_OPEN at a time.
fn looker() {
    while !wbs_common::is_shutting_down() {
        std::thread::sleep(Duration::from_secs(2));
        if !asked() {
            continue;
        }
        let Some(Ok(wbs_plugin::Reply::Json(_, b))) = wbs_plugin::route_get("/api/is12", "") else { continue };
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        let now = wbs_common::now_f64();
        let eps = v["receive"]["endpoints"].as_array().cloned().unwrap_or_default();
        let mut r = remotes();
        let open = r.values().filter(|x| x.tx.is_some() || x.state == "connecting" || x.state == "walking").count();
        let mut room = MAX_OPEN.saturating_sub(open);
        for e in eps {
            let Some(href) = e["href"].as_str().map(String::from) else { continue };
            let x = r.entry(href.clone()).or_default();
            x.label = e["label"].as_str().unwrap_or(&href).to_string();
            x.node = e["node"].as_str().unwrap_or("").to_string();
            x.mine = e["mine"].as_bool().unwrap_or(false);
            let idle = matches!(x.state.as_str(), "" | "none" | "error" | "closed");
            // This Tap's own generator: look again soon. Its monitors come with its first reading.
            let again = if x.mine && href.ends_with("/bcp008") { 5.0 } else { AGAIN_S };
            if idle && room > 0 && (x.state.is_empty() || x.state == "closed" || now - x.tried > again) {
                room -= 1;
                x.state = "connecting".into();
                x.tried = now;
                x.error = None;
                std::thread::Builder::new().name("bcp008-client".into()).spawn(move || {
                    let r = client(&href);
                    let mut all = remotes();
                    if let Some(x) = all.get_mut(&href) {
                        x.tx = None;
                        match r {
                            Ok(found) => {
                                x.state = if found { "closed".into() } else { "none".into() };
                                x.monitors.clear();
                            }
                            Err(e) => {
                                x.state = "error".into();
                                x.error = Some(e);
                                x.monitors.clear();
                            }
                        }
                    }
                }).ok();
            }
        }
    }
}

/// Sets the state of a control. Why: the face shows the state of each control.
fn set_state(href: &str, s: &str) {
    if let Some(x) = remotes().get_mut(href) {
        x.state = s.into();
    }
}

/// An open IS-12 WebSocket to one device. Why: the client sends commands and reads the notifications on it.
struct Conn {
    ws: WebSocket<TcpStream>,
    next: u64,
    href: String,
}

impl Conn {
    /// Sends commands in one message and waits max. 10 s for the responses. It applies the notifications that come
    /// between.
    ///
    /// Why: the walk, the property reads and the reset are IS-12 commands.
    fn call(&mut self, cmds: &[(u32, Value, Value)]) -> Result<Vec<Value>, String> {
        if cmds.is_empty() {
            return Ok(Vec::new());
        }
        if self.next + cmds.len() as u64 > 65535 {
            self.next = 1;
        }
        let first = self.next;
        let list: Vec<Value> = cmds.iter().enumerate().map(|(i, (o, m, a))| json!({"handle": first + i as u64, "oid": o, "methodId": m, "arguments": a})).collect();
        self.next += cmds.len() as u64;
        self.ws.send(Message::text(json!({"messageType": 0, "commands": list}).to_string())).map_err(|e| e.to_string())?;
        let mut got: HashMap<u64, Value> = HashMap::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while got.len() < cmds.len() {
            if Instant::now() > deadline {
                return Err("no answer in 10 s".into());
            }
            match self.read()? {
                Some(m) if m["messageType"] == 1 => {
                    for r in m["responses"].as_array().into_iter().flatten() {
                        if let Some(h) = r["handle"].as_u64() {
                            got.insert(h, r["result"].clone());
                        }
                    }
                }
                Some(m) if m["messageType"] == 2 => self.apply(&m),
                Some(m) if m["messageType"] == 5 => return Err(format!("device error {}: {}", m["status"], m["errorMessage"].as_str().unwrap_or(""))),
                _ => {}
            }
        }
        Ok((0..cmds.len()).map(|i| got.remove(&(first + i as u64)).unwrap_or(Value::Null)).collect())
    }

    /// Reads one message, or None after the read timeout. Why: the client must also check the asks and the commands.
    fn read(&mut self) -> Result<Option<Value>, String> {
        match self.ws.read() {
            Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str()).ok()),
            Ok(Message::Close(_)) => Err("closed by the device".into()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Puts the property-changed notifications into the monitors. Why: the lights change by notification, not by poll.
    fn apply(&self, m: &Value) {
        let mut all = remotes();
        let Some(x) = all.get_mut(&self.href) else { return };
        for n in m["notifications"].as_array().into_iter().flatten() {
            let (Some(oid), Some(l), Some(i)) = (n["oid"].as_u64(), n["eventData"]["propertyId"]["level"].as_u64(), n["eventData"]["propertyId"]["index"].as_u64()) else { continue };
            x.notifications += 1;
            if let Some(mon) = x.monitors.get_mut(&(oid as u32)) {
                mon["props"][format!("{l}p{i}")] = n["eventData"]["value"].clone();
                mon["changed"] = json!(wbs_common::now_f64());
            }
        }
    }
}

/// Gives the host and port of a ws:// URL (port 80 when not given). wss:// is not supported.
///
/// Why: the client opens the TCP connection itself, with a timeout.
fn parse_ws(href: &str) -> Result<(String, u16), String> {
    let rest = href.strip_prefix("ws://").ok_or("not a ws:// URL (wss:// is not supported)")?;
    let hostport = rest.split('/').next().unwrap_or("");
    match hostport.rsplit_once(':') {
        Some((h, p)) => Ok((h.trim_matches(['[', ']']).to_string(), p.parse().map_err(|_| "bad port")?)),
        None => Ok((hostport.to_string(), 80)),
    }
}

/// Opens one device, walks it, reads and subscribes to its monitors, and stays open while asked.
/// Gives Ok(true) when it had monitors (closed when nobody asks), Ok(false) when it had none.
///
/// Why: each device that the looker finds runs in its own client thread.
fn client(href: &str) -> Result<bool, String> {
    let (h, p) = parse_ws(href)?;
    let addr = (h.as_str(), p).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address")?;
    let s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| format!("connect: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let (ws, _) = tungstenite::client(href, s).map_err(|e| format!("WebSocket: {e}"))?;
    let mut c = Conn { ws, next: 1, href: href.to_string() };
    c.ws.get_mut().set_read_timeout(Some(Duration::from_millis(100))).ok();
    set_state(href, "walking");
    let r = c.call(&[(1, json!({"level": 2, "index": 1}), json!({"recurse": true}))])?.remove(0);
    if r["status"] != 200 {
        return Err(format!("GetMemberDescriptors: {} {}", r["status"], r["errorMessage"].as_str().unwrap_or("")));
    }
    let found: Vec<Value> = r["value"].as_array().into_iter().flatten().filter(|m| ids(&m["classId"]).starts_with(&[1, 2, 2])).cloned().collect();
    if found.is_empty() {
        let _ = c.ws.close(None);
        return Ok(false);
    }
    // Each property of each monitor.
    let mut cmds = Vec::new();
    for m in &found {
        let oid = m["oid"].as_u64().unwrap_or(0) as u32;
        for (l, i) in prop_ids(&ids(&m["classId"])) {
            cmds.push((oid, json!({"level": 1, "index": 1}), json!({"id": {"level": l, "index": i}})));
        }
    }
    // Send in groups of 500 commands, so that a big device answers each group in time.
    let mut answers = Vec::new();
    for chunk in cmds.chunks(500) {
        answers.extend(c.call(chunk)?);
    }
    let mut mons: BTreeMap<u32, Value> = BTreeMap::new();
    for ((oid, _, a), r) in cmds.iter().zip(answers) {
        let m = mons.entry(*oid).or_insert_with(|| {
            let d = found.iter().find(|m| m["oid"] == *oid).cloned().unwrap_or(Value::Null);
            json!({"oid": oid, "role": d["role"], "classId": d["classId"], "label": d["description"], "owner": d["owner"], "props": {}})
        });
        if r["status"] == 200 {
            let id = &a["id"];
            m["props"][format!("{}p{}", id["level"], id["index"])] = r["value"].clone();
        }
    }
    // The monitors and the blocks that hold them. When a block adds or removes a member, the client walks again.
    let blocks: Vec<u32> = r["value"].as_array().into_iter().flatten()
        .filter(|m| ids(&m["classId"]).starts_with(&[1, 1]) && found.iter().any(|f| f["owner"] == m["oid"]))
        .filter_map(|m| m["oid"].as_u64().map(|o| o as u32))
        .chain(std::iter::once(1))
        .collect();
    let oids: Vec<u32> = mons.keys().copied().chain(blocks.iter().copied()).collect();
    let (tx, rx): (Sender<Cmd>, Receiver<Cmd>) = channel();
    {
        let mut all = remotes();
        if let Some(x) = all.get_mut(href) {
            x.monitors = mons;
            x.state = "live".into();
            x.tx = Some(tx);
        }
    }
    c.ws.send(Message::text(json!({"messageType": 3, "subscriptions": oids}).to_string())).map_err(|e| e.to_string())?;
    while asked() && !wbs_common::is_shutting_down() {
        match c.read()? {
            Some(m) if m["messageType"] == 2 => {
                let members = m["notifications"].as_array().into_iter().flatten()
                    .any(|n| n["eventData"]["propertyId"] == json!({"level": 2, "index": 2}) && n["oid"].as_u64().is_some_and(|o| blocks.contains(&(o as u32))));
                if members {
                    // Walk again at once: the looker sees the device closed.
                    break;
                }
                c.apply(&m)
            }
            Some(m) if m["messageType"] == 5 => return Err(format!("device error {}: {}", m["status"], m["errorMessage"].as_str().unwrap_or(""))),
            _ => {}
        }
        while let Ok((oid, method, args, reply)) = rx.try_recv() {
            let r = c.call(&[(oid, method, args)]).map(|mut v| v.remove(0)).unwrap_or_else(|e| json!({"status": 500, "errorMessage": e}));
            let _ = reply.send(r);
        }
    }
    let _ = c.ws.close(None);
    let _ = c.ws.flush();
    Ok(true)
}

/// Invokes ResetCountersAndMessages on a monitor that the Tap heard (4m3 on a receiver monitor, 4m2 on a sender
/// monitor). Waits max. 5 s.
///
/// Why: RESET on the face's MONITOR rows (POST {"remote_reset"}).
pub fn reset(href: &str, oid: u32) -> Result<Value, String> {
    let (tx, class) = {
        let r = remotes();
        let x = r.get(href).ok_or("not heard")?;
        (x.tx.clone().ok_or("not open")?, x.monitors.get(&oid).map(|m| ids(&m["classId"])).ok_or("no such monitor")?)
    };
    let index = match class.as_slice() {
        [1, 2, 2, 1, ..] => 3,
        [1, 2, 2, 2, ..] => 2,
        _ => return Err("a status monitor has no counters to reset".into()),
    };
    let (rtx, rrx) = channel();
    tx.send((oid, json!({"level": 4, "index": index}), json!({}), rtx)).map_err(|_| "closed")?;
    rrx.recv_timeout(Duration::from_secs(5)).map_err(|_| "no answer in 5 s".to_string())
}

/// Gives the monitor's part of GET /api/bcp008: the devices with monitors, and the count of controls in each state.
///
/// Why: the face shows the MONITOR from it. The call is an ask.
pub fn status() -> Value {
    ask();
    let r = remotes();
    let devices: Vec<Value> = r
        .iter()
        .filter(|(_, x)| !x.monitors.is_empty() || x.state == "error")
        .map(|(h, x)| json!({"href": h, "label": x.label, "node": x.node, "mine": x.mine, "state": x.state, "error": x.error,
                              "notifications": x.notifications, "monitors": x.monitors.values().cloned().collect::<Vec<_>>()}))
        .collect();
    let mut counts = Map::new();
    for x in r.values() {
        let k = if x.state.is_empty() { "new" } else { x.state.as_str() };
        let n = counts.get(k).and_then(|v| v.as_u64()).unwrap_or(0) + 1;
        counts.insert(k.into(), json!(n));
    }
    json!({"devices": devices, "looked": r.len(), "states": counts})
}

/// Gives (controls looked at, controls open with monitors, monitors heard). Why: the plugin's devices list shows them.
pub fn facts() -> (usize, usize, usize) {
    let r = remotes();
    (r.len(), r.values().filter(|x| x.state == "live").count(), r.values().map(|x| x.monitors.len()).sum())
}
