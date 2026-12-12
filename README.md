# NMOS BCP-008 · WBSps.ca

The Ward-Beck Audio Tap's AMWA **NMOS BCP-008** traffic-light status ([BCP-008-01](https://specs.amwa.tv/bcp-008-01/latest/)
receivers, [BCP-008-02](https://specs.amwa.tv/bcp-008-02/latest/) senders), as two modules: its face (`web/`, a tab of
the XTM Discovery bay under NMOS) and its Tap plugin (`rust/`, crate `wbs-bcp008`), together.

A traffic light: **red** Unhealthy, **yellow** PartiallyHealthy, **green** Healthy, **dark** Inactive (or NotUsed).

## GENERATOR: a status for everything the Tap has

One status monitor for each of these:

| group | what | class | active while | domains |
|---|---|---|---|---|
| receivers | each router destination (touchpoint: Discovery's IS-04 receiver) | NcReceiverMonitor `[1, 2, 2, 1]` | something is routed to it | connection: every input flow written / some / none; stream: every input there, at the destination's rate |
| senders | each MXL flow (touchpoint: Discovery's IS-04 sender) | NcSenderMonitor `[1, 2, 2, 2]` | it has been written | transmission: Healthy (shared memory); essence: written now / stopped |
| modules | each Tap module (touchpoint: its IS-12 device) | NcStatusMonitor `[1, 2, 2]` | a device of it is on | the flows its devices write and read |
| racks | the rack each XTM page has on screen (`rack-report.ts`) | NcStatusMonitor | the page said in the last 30 s | the dot alarms showing |

- Link: the host interface's carrier. External sync: NotUsed, source `internal` (the MXL clock is the house clock).
- The rules are BCP-008's own (`rust/src/status.rs`):
  - On activation, Healthy, with anything worse held for `statusReportingDelay` (3 s).
  - After that, worse is reported at once and better only after the delay.
  - On deactivation, Inactive at once.
  - Transition counters count each step to a worse status.
  - `autoResetCountersAndMessages` (on) resets them on activation.
  - Messages name the cause, and say "Previously: …" once recovered.
  - The lost packet counters count each input's stops, and the transmission error counter each flow's stops.
- **NMOS IS-12** serves them as objects of this module's device on its node: `ws://<host>:9014/x-nmos/ncp/v1.0/bcp008`.
  - There is a block per group (receivers, senders, modules, racks), and the objects follow the list as it changes.
  - Each key keeps its oid for the run.
  - Get, subscriptions and notifications work as usual. `statusReportingDelay` and `autoResetCountersAndMessages` can
    be Set, and the counter methods and `ResetCountersAndMessages` can be invoked.
- **FORCE** holds any domain of any monitor at a status, so the generator can serve as a test source for controllers.
  LIVE lets it go.
- The generator reads only while asked: the face shows, or a controller has the device open.

## MONITOR: every status heard

It opens every IS-12 control that NMOS IS-12 hears: Bonjour nodes, query APIs, URLs added by hand, and this Tap's own
node. It walks each one and keeps open those that hold a status monitor (class `[1, 2, 2, …]`).

- Every property of every monitor is read once, then subscribed: their lights change by notification, never by polling.
- A device with no monitors is looked at again a minute later.
- When a block's members change, the device is walked again.
- RESET invokes `ResetCountersAndMessages` there.
- Nothing stays open 20 s after the face leaves the screen.

## API (on the Tap, `localhost:8467`)

    GET  /api/bcp008                 {generator: {delay, counts, monitors}, monitor: {devices, looked, states}, events}
    GET  /api/bcp008/monitors        the generator's monitors (NMOS IS-12 builds its objects from them)
    GET  /api/bcp008/monitor?key=    one: {props: {"3p1": …}, touchpoints}
    POST /api/bcp008  {"delay": s} | {"set": {key, id: "3p3"|"4p14", value}} | {"call": {key, method}}
                      | {"reset": key | "*"} | {"force": {key, domain, status: 0-3 | null, message?}} | {"unforce": true}
                      | {"rack": {slot, name, modules, alarms}} | {"remote_reset": {href, oid}}

The delays and autoReset settings are saved in `bcp008.json` beside the Tap's log. Forces are not kept.

## Where it is mounted

- Tap: `modules/NMOS-BCP-008.WBSps.ca`. Its `rust/` is a workspace member, and the host plugs it in.
- The BCP-008 classes and datatypes the IS-12 node serves are AMWA's own (`nmos-control-feature-sets/monitoring`),
  bundled in [NMOS-IS-12.WBSps.ca](https://github.com/WardBeckSystems/NMOS-IS-12.WBSps.ca) `rust/models/`.
- XTM: `NMOS-BCP-008.WBSps.ca/`.
  - `Bcp008View` mounts in `src/views/discovery-view.ts` (rack page "NMOS BCP-008").
  - `startRackReport()` starts in `src/app.ts`.
  - `web/bcp008.css` is imported in `css/xtm.css`.

## Not yet

AMWA's BCP-008-01 and BCP-008-02 test suites drive receivers and senders through IS-05 PATCH activations. The Tap's
console receivers and senders are read-only on IS-05 (Discovery's node), so those suites cannot run against it yet.

Testing: [TEST.md](TEST.md).

© 2016 Tony Kuzub. Ward-Beck Systems is a trademark. See LICENSE.
