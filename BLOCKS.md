# Block diagrams: NMOS-BCP-008.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## N708-GENERATOR NMOS BCP-008 Status Generator

Read from: [rust/src/plugin.rs](rust/src/plugin.rs), [rust/src/lib.rs](rust/src/lib.rs), [rust/src/generator.rs](rust/src/generator.rs), [rust/src/sample.rs](rust/src/sample.rs), [rust/src/status.rs](rust/src/status.rs), [rust/src/dead.rs](rust/src/dead.rs), [rust/src/store.rs](rust/src/store.rs), [midi/profile.json](midi/profile.json)

```mermaid
flowchart LR
    N708_GENERATOR__api(["HTTP API"])
    N708_GENERATOR__ask{{"WANT GATE"}}
    N708_GENERATOR__sample>"TAP SAMPLER"]
    N708_GENERATOR__dead>"DEAD WRITERS"]
    N708_GENERATOR__racks[("RACK REPORTS")]
    N708_GENERATOR__force{{"FORCE"}}
    N708_GENERATOR__rules["BCP-008 RULES"]
    N708_GENERATOR__monitors[("MONITOR SET")]
    N708_GENERATOR__settings[("SAVED SETTINGS")]
    N708_GENERATOR__events[("EVENT LOG")]
    N708_GENERATOR__reply(["STATUS JSON"])
    N708_GENERATOR__sample --> N708_GENERATOR__force
    N708_GENERATOR__dead --> N708_GENERATOR__sample
    N708_GENERATOR__racks --> N708_GENERATOR__force
    N708_GENERATOR__force --> N708_GENERATOR__rules
    N708_GENERATOR__rules --> N708_GENERATOR__monitors
    N708_GENERATOR__monitors --> N708_GENERATOR__reply
    N708_GENERATOR__events --> N708_GENERATOR__reply
    N708_GENERATOR__api --> N708_GENERATOR__racks
    N708_GENERATOR__api -.-> N708_GENERATOR__ask
    N708_GENERATOR__ask -.-> N708_GENERATOR__sample
    N708_GENERATOR__api -.-> N708_GENERATOR__force
    N708_GENERATOR__api -.-> N708_GENERATOR__rules
    N708_GENERATOR__api -.-> N708_GENERATOR__settings
    N708_GENERATOR__settings -.-> N708_GENERATOR__rules
    N708_GENERATOR__api -.-> N708_GENERATOR__dead
    N708_GENERATOR__dead -.-> N708_GENERATOR__events
    N708_GENERATOR__api -.-> N708_GENERATOR__events
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| HTTP API | input | GET /api/bcp008, /monitors, /monitor?key=, /dead; POST delay (0 to 3600 s), set, call, reset, force, unforce, rack | – |
| WANT GATE | switch | Sampler runs only for 20 s after the last ask; off screen it keeps no history | – |
| TAP SAMPLER | detector | Each 1 s: router destinations, MXL flow heads (stopped after 1 s), modules (every 10 s), PTP clock, interface state | – |
| DEAD WRITERS | detector | Each 2 s: a plugin flow with no writer lock for 5 s is removed and shown red until written again or reset | – |
| RACK REPORTS | store | Rack on screen as each XTM page reports it; at most 32 alarms; inactive after 30 s | – |
| FORCE | switch | Holds any domain of any monitor at status 0 to 3 (not saved) | – |
| BCP-008 RULES | processor | Activation, reporting delay (default 3 s), worse at once, better after the delay, transition counters, overall = worst domain | – |
| MONITOR SET | store | One monitor per receiver, sender, module, rack and node clock: properties 3p1 to 4p14, IS-04 touchpoints | – |
| SAVED SETTINGS | store | bcp008.json: delays and autoResetCountersAndMessages | – |
| EVENT LOG | store | Last 60 events, also written to the log | – |
| STATUS JSON | output | Monitors, counts, events; served as IS-12 objects by NMOS IS-12 on :9014 (WBS_IS12_PORT) | – |

## N708-MONITOR NMOS BCP-008 Status Monitor

Read from: [rust/src/plugin.rs](rust/src/plugin.rs), [rust/src/lib.rs](rust/src/lib.rs), [rust/src/watch.rs](rust/src/watch.rs)

```mermaid
flowchart LR
    N708_MONITOR__api(["HTTP API"])
    N708_MONITOR__looker[["LOOKER"]]
    N708_MONITOR__client(["IS-12 CLIENT"])
    N708_MONITOR__walk["DEVICE WALK"]
    N708_MONITOR__subscribe["SUBSCRIPTION"]
    N708_MONITOR__store[("HEARD MONITORS")]
    N708_MONITOR__reply(["STATUS JSON"])
    N708_MONITOR__client --> N708_MONITOR__walk
    N708_MONITOR__walk --> N708_MONITOR__subscribe
    N708_MONITOR__subscribe --> N708_MONITOR__store
    N708_MONITOR__store --> N708_MONITOR__reply
    N708_MONITOR__api -.-> N708_MONITOR__looker
    N708_MONITOR__looker -.-> N708_MONITOR__client
    N708_MONITOR__api -.-> N708_MONITOR__client
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| HTTP API | input | GET /api/bcp008 (the ask); POST {remote_reset: href, oid} | – |
| LOOKER | control | Each 2 s while asked: takes the IS-12 controls from GET /api/is12; at most 48 open; a failed or empty one is tried again after 60 s | – |
| IS-12 CLIENT | input | ws:// only (no wss://); 3 s connect, 10 s per command group, closes 20 s after the last ask | – |
| DEVICE WALK | processor | GetMemberDescriptors(recurse); keeps NcStatusMonitor classes [1,2,2]; reads properties in groups of 500 | – |
| SUBSCRIPTION | processor | Subscribes to monitors and their blocks; walks again when a block's members change; no polling of values | – |
| HEARD MONITORS | store | Per control URL: state, monitors, properties, notification count | – |
| STATUS JSON | output | Devices with monitors, live lights and counts of controls by state | – |
