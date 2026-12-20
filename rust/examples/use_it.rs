// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The BCP-008 rules of one receiver: readings in, its traffic lights out. No network and no Tap.
use wbs_bcp008::status::{Class, Machine, Raw, Reading, HEALTHY, UNHEALTHY};

fn main() {
    let mut machine = Machine::new(Class::Receiver, 3, true); // statusReportingDelay 3 seconds, counters reset on activation
    let mut raw = Raw { active: true, domains: std::array::from_fn(|_| Reading::ok()), ..Default::default() };
    machine.step(&raw, 0.0);
    assert_eq!(machine.properties()["3p1"], HEALTHY); // 3p1: overallStatus
    raw.domains[3] = Reading::new(UNHEALTHY, "no stream".to_string());
    machine.step(&raw, 10.0); // after the delay a worse status shows at once
    assert_eq!(machine.properties()["3p1"], UNHEALTHY);
    println!("{}", machine.lights());
}
