// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! NMOS BCP-008 plugs in /api/bcp008 (its generator and its monitor) and starts the monitor's looker.

use wbs_plugin::reply::{loads_obj, qs_first};
use wbs_plugin::{json_reply, Plugin, RouteResult};

struct Bcp008;

impl Plugin for Bcp008 {
    wbs_plugin::endpoints!();
    fn name(&self) -> &'static str {
        "bcp008"
    }
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }
    fn start(&self) {
        crate::start();
    }
    fn get(&self, path: &str, query: &str) -> Option<RouteResult> {
        match path {
            "/api/bcp008" => Some(Ok(json_reply(&crate::status()))),
            "/api/bcp008/monitors" => Some(Ok(json_reply(&serde_json::json!(crate::gen::monitors())))),
            "/api/bcp008/monitor" => Some(Ok(json_reply(&crate::gen::monitor(&qs_first(query, "key").unwrap_or_default())))),
            _ => None,
        }
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/bcp008").then(|| loads_obj(body).and_then(|d| crate::control(&d)).map(|v| json_reply(&v)))
    }
    /// the pages' rack reports: not logged
    fn quiet_post(&self, path: &str, body: &str) -> bool {
        path == "/api/bcp008" && body.trim_start().starts_with("{\"rack\"")
    }
}

/// Plug NMOS BCP-008 into the host.
pub fn plug() {
    wbs_plugin::register(&Bcp008);
}
