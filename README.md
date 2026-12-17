# NMOS BCP-008 (N708): traffic-light status

**N708** is the NMOS BCP-008 module of the Ward-Beck console. It holds the AMWA **NMOS BCP-008** traffic-light status of the Ward-Beck Audio Tap
([BCP-008-01](https://specs.amwa.tv/bcp-008-01/latest/) receivers, [BCP-008-02](https://specs.amwa.tv/bcp-008-02/latest/)
senders), as two modules: BCP-008 GENERATOR and BCP-008 MONITOR. Both show N708 at the top right.

- The XTM shows them as a tab of the Discovery bay under **NMOS → NMOS BCP-008** (`web/`).
- The Ward-Beck Audio Tap runs them (`/api/bcp008`, crate `wbs-bcp008`, `rust/`).
- The user asked for them (user, 2026-12-12: "under nmos I would like a NMOS BCP-008 Traffic-Light Status … monitoring
  and status generator. two new modules").

A traffic light: **red** Unhealthy, **yellow** PartiallyHealthy, **green** Healthy, **dark** Inactive (or NotUsed).

## GENERATOR: a status for each item of the Tap

One status monitor for each of these:

| Group | What | Class | Active while | Domains |
|---|---|---|---|---|
| receivers | Each router destination (touchpoint: Discovery's IS-04 receiver) | NcReceiverMonitor `[1, 2, 2, 1]` | Something is routed to it | connection: each input flow written / some / none; stream: each input is there, at the destination's rate |
| senders | Each MXL flow (touchpoint: Discovery's IS-04 sender) | NcSenderMonitor `[1, 2, 2, 2]` | It was written | transmission: Healthy (shared memory); essence: written now / stopped |
| modules | Each Tap module (touchpoint: its IS-12 device) | NcStatusMonitor `[1, 2, 2]` | A device of it is on | The flows that its devices write and read |
| racks | The rack that each XTM page has on screen (`web/rack-report.ts`) | NcStatusMonitor | The page reported in the last 30 s | The dot alarms that show |

- Link: the carrier of the host's interface. External sync: NotUsed, source `internal` (the MXL clock is the house
  clock).
- The rules are BCP-008's own (`rust/src/status.rs`):
  - On activation, the status is Healthy. A worse status waits for `statusReportingDelay` (3 s).
  - After that, a worse status shows at once. A better status shows only after the delay.
  - On deactivation, the status is Inactive at once.
  - The transition counters count each step to a worse status.
  - `autoResetCountersAndMessages` (on) resets them on activation.
  - The messages give the cause, and "Previously: …" after the recovery.
  - The lost packet counters count the stops of each input. The transmission error counter counts the stops of each
    flow.
- **NMOS IS-12** serves the monitors as objects of this module's device on its node:
  `ws://<host>:9014/x-nmos/ncp/v1.0/bcp008`.
  - There is one block for each group (receivers, senders, modules, buckets). The objects follow the list when it changes.
  - Each key keeps its oid while the Tap runs.
  - Get, subscriptions and notifications operate as usual. A controller can Set `statusReportingDelay` and
    `autoResetCountersAndMessages`, and invoke the counter methods and `ResetCountersAndMessages`.
- **DEAD**: a plugin's flow (the MXL Bridge in a DAW) whose writer went without taking it away, because its program
  was killed. 5 s after the writer lets go of its lock:
  - A `DEAD: <name>` event goes to the events and the log.
  - Its sender monitor is Unhealthy (red), and the POOL MANAGER of the XTM shows a red light.
  - The flow is cleared: no picker lists it.
  - The red light stays until the same flow is written again, or until RESET. The Tap watches also while no face is open.
  - Only flows of the Ward-Beck plugins' own domain are cleared, never those of other MXL programs.
- **FORCE** holds any domain of any monitor at a status, so that the generator is a test source for controllers.
  LIVE releases it.
- The generator reads only while asked: the face shows, or a controller has the device open.

## MONITOR: each status heard

The MONITOR opens each IS-12 control that NMOS IS-12 hears: Bonjour nodes, query APIs, URLs added by hand, and this
Tap's own node. It walks each one and keeps open the controls that hold a status monitor (class `[1, 2, 2, …]`).

- It reads each property of each monitor once, then subscribes. The lights change by notification, never by poll.
- It looks at a device with no monitors again a minute later.
- When the members of a block change, it walks the device again.
- RESET invokes `ResetCountersAndMessages` on the device.
- 20 s after the face leaves the screen, nothing stays open.

## Controls

| Control | What it does |
|---|---|
| ‹ › (GENERATOR) | Steps through the groups: RECEIVERS, SENDERS, MODULES, BUCKETS, with the count of each |
| DELAY | Sets `statusReportingDelay` of each monitor. Each click goes to the next step: 0, 1, 2, 3, 5, 10, 30 s |
| RESET (GENERATOR) | `ResetCountersAndMessages` on each monitor |
| ALL LIVE | Shows only while a force holds a status. Releases each force |
| A row | Opens its card: the domains with their light, message and counter. The worst rows show first, 8 on a page |
| Lamp keys (card) | Hold the domain at Unhealthy, PartiallyHealthy, Healthy or Inactive (FORCE) |
| LIVE (card) | Releases the force of the domain |
| BACK, NEXT | Step through the pages |
| RESET (MONITOR card) | `ResetCountersAndMessages` on that monitor's device |

Without the Tap, each module shows **NO TAP**.

## API (on the Tap, `localhost:8467`)

    GET  /api/bcp008                 {generator: {delay, counts, monitors}, monitor: {devices, looked, states}, events}
    GET  /api/bcp008/dead            the dead transmitters: {dead: [{id, label, at}]}
    GET  /api/bcp008/monitors        the generator's monitors (NMOS IS-12 builds its objects from them)
    GET  /api/bcp008/monitor?key=    one: {props: {"3p1": …}, touchpoints}
    POST /api/bcp008  {"delay": s} | {"set": {key, id: "3p3"|"4p14", value}} | {"call": {key, method}}
                      | {"reset": key | "*"} | {"force": {key, domain, status: 0-3 | null, message?}} | {"unforce": true}
                      | {"rack": {slot, name, modules, alarms}} | {"remote_reset": {href, oid}}

The Tap keeps the delays and the autoReset settings in `bcp008.json` beside its log (`WBS_BCP008_FILE` sets another
path). It does not keep the forces.

## Where it is mounted

- Tap: `modules/NMOS-BCP-008.WBSps.ca`. Its `rust/` is a workspace member, and the host plugs it in.
- The BCP-008 classes and datatypes that the IS-12 node serves are AMWA's own (`nmos-control-feature-sets/monitoring`),
  bundled in the library `wbs-nmos-model` (the Tap's `utils/nmos-model/models/`).
- XTM: `NMOS-BCP-008.WBSps.ca/`.
  - `Bcp008View` mounts in `src/views/discovery-view.ts` (bucket page "NMOS BCP-008").
  - `startRackReport()` starts in `src/app.ts`.
  - `css/xtm.css` imports `web/bcp008.css`.

## Use it in your own work

- **As a status source:** open `ws://<host>:9014/x-nmos/ncp/v1.0/bcp008` with any IS-12 controller. FORCE makes it a
  test source.
- **As a status reader:** `GET /api/bcp008` gives each monitor heard on the network, in one JSON.
- **As a crate:** `wbs-bcp008` builds in the workspace of the Ward-Beck Audio Tap. Its `status::Machine` holds the rules
  of BCP-008 with no network: readings in, lights out. See [rust/examples/use_it.rs](rust/examples/use_it.rs):
  `cargo run -p wbs-bcp008 --example use_it`.

## Not yet

AMWA's BCP-008-01 and BCP-008-02 test suites drive receivers and senders through IS-05 PATCH activations. The Tap's
console receivers and senders are read-only on IS-05 (Discovery's node). Thus those suites cannot run against it yet.

## Files

| File | Job |
|---|---|
| `rust/src/lib.rs` | `GET`/`POST /api/bcp008`, the event list, the devices list and the start |
| `rust/src/gen.rs` | The GENERATOR: the monitor set, the buckets, the forces, and the asks |
| `rust/src/sample.rs` | The generator's reading of the Tap: flows, router, modules and link |
| `rust/src/dead.rs` | The dead transmitters: the watch of the plugins' flows, the DEAD event and the clearing |
| `rust/src/status.rs` | The BCP-008 rules of one monitor (no I/O) |
| `rust/src/watch.rs` | The MONITOR: the IS-12 client that walks and subscribes to each device with monitors |
| `rust/src/store.rs` | The settings in `bcp008.json` |
| `rust/src/plugin.rs` | The plugin for the Tap host: the routes, the devices and the start |
| `rust/examples/use_it.rs` | The example: the rules of one receiver |
| `rust/build.rs` | Writes the plugin's endpoint catalogue |
| `web/index.ts` | The face: the GENERATOR and MONITOR modules, their poll and their clicks |
| `web/rack-report.ts` | The report of the bucket on screen, from each page |
| `web/bcp008.css` | The face's styles |
| `module.json` | The cards: model, name, engine and guide of each face |
| `test/module-test.json` | The checks for `tools/module-test.mjs` (see [TEST.md](TEST.md)) |

The face imports the NMOS list parts (`esc`) through the XTM shell (`src/modules/nmos.ts`), not from
NMOS-IS-04.WBSps.ca.

## Licence

Licensed under the Apache License 2.0 (see LICENSE and NOTICE). © 2016 Tony Kuzub, contributor and maintainer.
Ward-Beck Systems is a trademark.
