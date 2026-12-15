// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The dead transmitters: a plugin's MXL flow whose writer went without taking its flow away (its program was killed).
//!
//! The user asked for it (user, 2026-12-14: "some stale MXL transmitters are there", "they should be cleared if
//! inactive, the BCP-008 should trigger a dead event... and then flag it with a red light"). A dead flow gives a DEAD
//! event, its sender monitor is Unhealthy (red), and its folder is removed, so that no picker lists it. The red light
//! stays until the same flow is written again, or until RESET.
//!
//! - A flow lives while its writer holds the lock on its `data` file (the MXL convention). A plugin that closes
//!   normally removes its own folder: that is not a death.
//! - Only the folders `<uuid>.mxl-flow` of the domain of our own plugins are looked at. Flows of other MXL programs
//!   stay: they are not ours to remove.
//! - This looks also while no face is open (one lock test for each plugin flow every LOOK_S): a death must not wait
//!   for a look.
//!
//! Why a separate file: the watch and the removal are one job. Used by lib.rs (start, the API, RESET) and sample.rs
//! (the red monitors).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The domain folder of the Ward-Beck plugins (Ward-Beck-Plugin-Core mxl PLUGINS_DOMAIN).
const DOMAIN: &str = "domain-wbs-plugins";
/// The interval (seconds) between two looks.
const LOOK_S: u64 = 2;
/// A flow with no writer for this long (seconds) is dead. Why: a plugin that starts again needs a moment.
const DEAD_AFTER_S: f64 = 5.0;

/// A dead transmitter. Why: the red monitor and the XTM show its name and time.
#[derive(Clone, Debug, PartialEq)]
pub struct Dead {
    pub label: String,
    pub at: f64,
}

/// The watch: the flows with no writer since a time, and the dead ones (flow id → what died).
#[derive(Default)]
pub struct Watch {
    quiet: BTreeMap<String, f64>,
    pub dead: BTreeMap<String, Dead>,
}

/// The one watch of the Tap.
static WATCH: Mutex<Watch> = Mutex::new(Watch { quiet: BTreeMap::new(), dead: BTreeMap::new() });

/// Gives the watch, locked. Why: the thread, the sampler and the API share it.
pub fn watch() -> MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(|e| e.into_inner())
}

/// Tells if `s` is a UUID in its text form. Why: the watch removes folders, so it takes only names that the plugins make.
fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}

impl Watch {
    /// Looks at each plugin flow under `base` once. Gives the flows that died at this look.
    ///
    /// Why: the thread calls it each LOOK_S, and the test steps it in time.
    pub fn look(&mut self, base: &Path, now: f64) -> Vec<Dead> {
        let mut died = Vec::new();
        let mut here = Vec::new();
        for e in fs::read_dir(base.join(DOMAIN)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".mxl-flow").filter(|i| is_uuid(i)).map(String::from) else { continue };
            // A link is not a folder that a plugin made.
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            here.push(id.clone());
            let dir = e.path();
            let data = fs::OpenOptions::new().read(true).write(true).open(dir.join("data"));
            let held = data.as_ref().is_ok_and(|f| !wbs_sys::try_lock_exclusive(f));
            if held {
                self.quiet.remove(&id);
                self.dead.remove(&id); // it is back
                continue;
            }
            let since = *self.quiet.entry(id.clone()).or_insert(now);
            if now - since < DEAD_AFTER_S {
                continue; // `data` closes here and gives the lock back
            }
            let label = fs::read(dir.join("flow_def.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v["label"].as_str().map(String::from)).filter(|l| !l.is_empty()).unwrap_or_else(|| id.clone());
            // The lock is still ours: no writer can take the flow while its folder goes.
            if fs::remove_dir_all(&dir).is_ok() {
                self.quiet.remove(&id);
                let d = Dead { label, at: now };
                self.dead.insert(id, d.clone());
                died.push(d);
            }
        }
        self.quiet.retain(|k, _| here.contains(k));
        died
    }
}

/// Gives the dead transmitters as JSON, the newest first. Why: GET /api/bcp008/dead, for the red light of the XTM.
pub fn list() -> Value {
    let w = watch();
    let mut v: Vec<(&String, &Dead)> = w.dead.iter().collect();
    v.sort_by(|a, b| b.1.at.total_cmp(&a.1.at));
    json!({"dead": v.iter().map(|(id, d)| json!({"id": id, "label": d.label, "at": d.at})).collect::<Vec<_>>()})
}

/// Forgets the dead transmitter `id` ("*": each one): its red light goes out. Why: RESET.
pub fn reset(id: &str) {
    let mut w = watch();
    if id == "*" {
        w.dead.clear();
    } else {
        w.dead.remove(id);
    }
}

/// Starts the thread of the watch. Why: lib.rs start() calls it once.
pub fn start() {
    let _ = std::thread::Builder::new().name("bcp008-dead".into()).spawn(|| {
        let base = wbs_common::shm_base();
        while !wbs_common::is_shutting_down() {
            std::thread::sleep(Duration::from_secs(LOOK_S));
            let died = watch().look(Path::new(&base), wbs_common::now_f64());
            for d in died {
                crate::event(format!("DEAD: {} (its writer is gone, the flow is cleared)", d.label));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "5308d435-141e-4fdc-a24e-3be8babbdd81";
    const B: &str = "788a44c6-fd8b-497f-aefb-c15100bef171";

    #[test]
    fn a_flow_with_no_writer_dies_and_a_live_one_stays() {
        let base = std::env::temp_dir().join(format!("wbs-bcp008-dead-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let make = |id: &str| {
            let d = base.join(DOMAIN).join(format!("{id}.mxl-flow"));
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("flow_def.json"), format!("{{\"label\":\"KICK {}\"}}", &id[..4])).unwrap();
            fs::write(d.join("data"), b"x").unwrap();
            d
        };
        let (a, b, other) = (make(A), make(B), make("not-ours"));
        let writer = fs::OpenOptions::new().write(true).open(b.join("data")).unwrap();
        assert!(wbs_sys::try_lock_exclusive(&writer));
        let mut w = Watch::default();
        assert!(w.look(&base, 100.0).is_empty());
        assert!(w.look(&base, 104.0).is_empty() && a.exists());
        let died = w.look(&base, 105.0);
        assert_eq!(died, vec![Dead { label: "KICK 5308".into(), at: 105.0 }]);
        assert!(!a.exists() && b.exists() && other.exists());
        assert!(w.look(&base, 200.0).is_empty() && b.exists());
        // written again: the light goes out
        let a = make(A);
        let again = fs::OpenOptions::new().write(true).open(a.join("data")).unwrap();
        assert!(wbs_sys::try_lock_exclusive(&again));
        w.look(&base, 201.0);
        assert!(w.dead.is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}
