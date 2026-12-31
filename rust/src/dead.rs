// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The dead transmitters: a plugin's MXL (Media eXchange Layer) flow whose writer went without taking its flow away (its program was killed).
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
//! - This looks also while no face is open (one lock test for each plugin flow every LOOK_SECONDS): a death must not wait
//!   for a look.
//!
//! Why a separate file: the watch and the removal are one job. Used by lib.rs (start, the API (Application Programming Interface), RESET) and sample.rs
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
const LOOK_SECONDS: u64 = 2;
/// A flow with no writer for this long (seconds) is dead. Why: a plugin that starts again needs a moment.
const DEAD_AFTER_SECONDS: f64 = 5.0;

/// A dead transmitter. Why: the red monitor and the XTM (Ward-Beck XTM console) show its name and time.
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
    WATCH.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Tells if `name` is a UUID (Universally Unique Identifier) in its text form. Why: the watch removes folders, so it
/// takes only names that the plugins make.
fn is_uuid(name: &str) -> bool {
    name.len() == 36
        && name.bytes().enumerate().all(|(position, byte)| if [8, 13, 18, 23].contains(&position) { byte == b'-' } else { byte.is_ascii_hexdigit() })
}

impl Watch {
    /// Looks at each plugin flow under `base` once. Gives the flows that died at this look.
    ///
    /// Why: the thread calls it each LOOK_SECONDS, and the test steps it in time.
    pub fn look(&mut self, base: &Path, now: f64) -> Vec<Dead> {
        let mut died = Vec::new();
        let mut here = Vec::new();
        for entry in fs::read_dir(base.join(DOMAIN)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".mxl-flow").filter(|stem| is_uuid(stem)).map(String::from) else { continue };
            // A link is not a folder that a plugin made.
            if !entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
                continue;
            }
            here.push(id.clone());
            let folder = entry.path();
            let data = fs::OpenOptions::new().read(true).write(true).open(folder.join("data"));
            let held = data.as_ref().is_ok_and(|file| !wbs_sys::try_lock_exclusive(file));
            if held {
                self.quiet.remove(&id);
                self.dead.remove(&id); // it is back
                continue;
            }
            let since = *self.quiet.entry(id.clone()).or_insert(now);
            if now - since < DEAD_AFTER_SECONDS {
                continue; // `data` closes here and gives the lock back
            }
            let label = fs::read(folder.join("flow_def.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                .and_then(|definition| definition["label"].as_str().map(String::from))
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| id.clone());
            // The lock is still ours: no writer can take the flow while its folder goes.
            if fs::remove_dir_all(&folder).is_ok() {
                self.quiet.remove(&id);
                let dead = Dead { label, at: now };
                self.dead.insert(id, dead.clone());
                died.push(dead);
            }
        }
        self.quiet.retain(|id, _| here.contains(id));
        died
    }
}

/// Gives the dead transmitters as JSON (JavaScript Object Notation), the newest first. Why: GET /api/bcp008/dead, for
/// the red light of the XTM.
pub fn list() -> Value {
    let watch = watch();
    let mut dead_list: Vec<(&String, &Dead)> = watch.dead.iter().collect();
    dead_list.sort_by(|first, second| second.1.at.total_cmp(&first.1.at));
    json!({"dead": dead_list.iter().map(|(id, dead)| json!({"id": id, "label": dead.label, "at": dead.at})).collect::<Vec<_>>()})
}

/// Forgets the dead transmitter `id` ("*": each one): its red light goes out. Why: RESET.
pub fn reset(id: &str) {
    let mut watch = watch();
    if id == "*" {
        watch.dead.clear();
    } else {
        watch.dead.remove(id);
    }
}

/// Starts the thread of the watch. Why: lib.rs start() calls it once.
pub fn start() {
    let _ = std::thread::Builder::new().name("bcp008-dead".into()).spawn(|| {
        let base = wbs_common::shared_memory_base();
        while !wbs_common::is_shutting_down() {
            std::thread::sleep(Duration::from_secs(LOOK_SECONDS));
            let died = watch().look(Path::new(&base), wbs_common::now_seconds());
            for dead in died {
                crate::event(format!("DEAD: {} (its writer is gone, the flow is cleared)", dead.label));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST_FLOW: &str = "5308d435-141e-4fdc-a24e-3be8babbdd81";
    const SECOND_FLOW: &str = "788a44c6-fd8b-497f-aefb-c15100bef171";

    #[test]
    fn a_flow_with_no_writer_dies_and_a_live_one_stays() {
        let base = std::env::temp_dir().join(format!("wbs-bcp008-dead-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let make = |id: &str| {
            let folder = base.join(DOMAIN).join(format!("{id}.mxl-flow"));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("flow_def.json"), format!("{{\"label\":\"KICK {}\"}}", &id[..4])).unwrap();
            fs::write(folder.join("data"), b"x").unwrap();
            folder
        };
        let (first, second, other) = (make(FIRST_FLOW), make(SECOND_FLOW), make("not-ours"));
        let writer = fs::OpenOptions::new().write(true).open(second.join("data")).unwrap();
        assert!(wbs_sys::try_lock_exclusive(&writer));
        let mut watch = Watch::default();
        assert!(watch.look(&base, 100.0).is_empty());
        assert!(watch.look(&base, 104.0).is_empty() && first.exists());
        let died = watch.look(&base, 105.0);
        assert_eq!(died, vec![Dead { label: "KICK 5308".into(), at: 105.0 }]);
        assert!(!first.exists() && second.exists() && other.exists());
        assert!(watch.look(&base, 200.0).is_empty() && second.exists());
        // written again: the light goes out
        let first = make(FIRST_FLOW);
        let again = fs::OpenOptions::new().write(true).open(first.join("data")).unwrap();
        assert!(wbs_sys::try_lock_exclusive(&again));
        watch.look(&base, 201.0);
        assert!(watch.dead.is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}
