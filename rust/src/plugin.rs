// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The plugin that connects NMOS (Networked Media Open Specifications) BCP-008 to the Tap host: the routes /api/bcp008…, the devices and the start.
//!
//! Why a separate file: the host contract (wbs_plugin::Plugin) is one job. Used by lib.rs (plug() is re-exported) and
//! by the Tap host, which calls plug().

use wbs_plugin::reply::{loads_object, query_value};
use wbs_plugin::{json_reply, Plugin, RouteResult};

/// The BCP-008 plugin. Why: the host calls its methods for each request and at the start.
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
            "/api/bcp008/dead" => Some(Ok(json_reply(&crate::dead::list()))),
            "/api/bcp008/monitors" => Some(Ok(json_reply(&serde_json::json!(crate::generator::monitors())))),
            "/api/bcp008/monitor" => Some(Ok(json_reply(&crate::generator::monitor(&query_value(query, "key").unwrap_or_default())))),
            _ => None,
        }
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/bcp008").then(|| loads_object(body).and_then(|body| crate::control(&body)).map(|reply| json_reply(&reply)))
    }
    /// Tells the host not to log the pages' rack reports. Why: each page sends one each few seconds.
    fn quiet_post(&self, path: &str, body: &str) -> bool {
        path == "/api/bcp008" && body.trim_start().starts_with("{\"rack\"")
    }
}

/// Registers the BCP-008 plugin. Why: the Tap host calls it once at the start.
pub fn plug() {
    wbs_plugin::register(&Bcp008);
}
