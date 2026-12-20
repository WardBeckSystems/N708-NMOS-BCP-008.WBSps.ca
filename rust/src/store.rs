// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The generator's settings in bcp008.json, beside the Tap's log: the delays and the autoReset settings. The forces
//! are not kept.
//!
//! Why a separate file: the save and the load are one job, apart from the API (Application Programming Interface) and
//! the generator. Used by lib.rs (control() saves) and generator.rs (generator() loads on its first call).

use serde_json::{json, Value};

use crate::generator;

/// Gives the path of the settings file: WBS_BCP008_FILE, else bcp008.json beside the Tap's log.
///
/// Why: the save and the load use the same file. A test can point it elsewhere.
fn save_path() -> std::path::PathBuf {
    std::env::var("WBS_BCP008_FILE").map(Into::into).unwrap_or_else(|_| wbs_log::log_path().with_file_name("bcp008.json"))
}

/// Gives the saved settings, or null when there are none.
///
/// Why: the generator reads its delays and autoReset settings from it when it starts.
pub(crate) fn saved() -> Value {
    std::fs::read_to_string(save_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null)
}

/// Writes the default delay, the delay of each monitor and the autoReset of each monitor. A failure goes to the log.
///
/// Why: the settings that a controller or the face sets must stay after the Tap restarts.
pub(crate) fn save(generator: &generator::Generator) {
    let settings = json!({"delay": generator.default_delay, "delays": generator.delays, "autoReset": generator.auto_reset});
    if let Err(write_error) = std::fs::write(save_path(), serde_json::to_string_pretty(&settings).unwrap_or_default()) {
        wbs_log::warn("BCP-008", &format!("save {}: {write_error}", save_path().display()));
    }
}
