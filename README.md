# NMOS BCP-008 (N708): traffic-light status

<!-- made:blocks -->
## Block diagrams

Solid lines: audio or data. Dotted lines: side chain or control. What each block does: [BLOCKS.md](BLOCKS.md).

### N708-GENERATOR NMOS BCP-008 Status Generator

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

### N708-MONITOR NMOS BCP-008 Status Monitor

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

<!-- /made:blocks -->

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **N708 NMOS BCP-008 Status Generator** | A STATUS FOR EACH STREAM, MODULE AND BUCKET | [#discovery-6](https://xtm.wbsps.ca/#discovery-6) | new module | [wbs-bcp008](https://github.com/WardBeckSystems/N708-NMOS-BCP-008.WBSps.ca/tree/main/rust/src) |
| **N708 NMOS BCP-008 Status Monitor** | EVERY STATUS HEARD ON NMOS | [#discovery-6](https://xtm.wbsps.ca/#discovery-6) | new module | [wbs-bcp008](https://github.com/WardBeckSystems/N708-NMOS-BCP-008.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

**N708** is the NMOS BCP-008 module of the Ward-Beck console. It holds the AMWA (Advanced Media Workflow Association) **NMOS (Networked Media Open Specifications) BCP-008** traffic-light status of the Ward-Beck Audio Tap
([BCP-008-01](https://specs.amwa.tv/bcp-008-01/latest/) receivers, [BCP-008-02](https://specs.amwa.tv/bcp-008-02/latest/)
senders), as two modules: BCP-008 GENERATOR and BCP-008 MONITOR. Both show N708 at the top right.

- The XTM shows them as a tab of the Discovery bay under **NMOS → NMOS BCP-008** (`web/`).
- The Ward-Beck Audio Tap runs them (`/api/bcp008`, crate `wbs-bcp008`, `rust/`).
- The user asked for them (user, 2026-12-12: "under nmos I would like a NMOS BCP-008 Traffic-Light Status … monitoring
  and status generator. two new modules").

A traffic light: **red** Unhealthy, **yellow** PartiallyHealthy, **green** Healthy, **dark** Inactive (or NotUsed).

## Manual

<!-- made:manual -->
The same manual is in the console: put the pointer on the module and press **?**.

### N708 NMOS BCP-008 Status Generator

#### What it is for

This module gives a traffic light to each receiver, sender and module of the Audio Tap, and to each bucket on screen. Use it to find a fault fast, or to send a test status to a monitoring system.

#### How it works

The Audio Tap reads its own router, flows and modules once a second and applies the rules of BCP-008. BCP-008 is the status standard of NMOS (Networked Media Open Specifications). Red is unhealthy, yellow is partly healthy, green is healthy and dark is inactive. A worse status shows at once. A better status shows only after the DELAY. A controller reads the same lights over NMOS IS-12, at ws://\<computer>:9014/x-nmos/ncp/v1.0/bcp008.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **‹ and ›** | Step through the groups: RECEIVERS, SENDERS, MODULES and BUCKETS. The words between them show the group and its number of monitors. |
| 2 | **DELAY** | Sets the time that a better status must stay before it shows. Each push goes to the next value: 0, 1, 2, 3, 5, 10 or 30 s. It starts at 3 s. |
| 3 | **RESET** | Clears the counters and the messages of all monitors. It also puts out the red light of a dead sender. |
| 4 | **ALL LIVE** | Shown only while a status is forced. Releases all forced statuses. |
| 5 | **List** | Shows 8 monitors on a page, the worst first. Each line has a name, the cause or the source, and a traffic light. Push a line to open its card, and push it again to close the card. |
| 6 | **BACK and NEXT** | Shown when a group has more than 8 monitors. Turn the pages of the list. |
| 7 | **Card** | Shows each part of the open monitor with its light, its message and its counter. A receiver has LINK, CONNECTION, SYNC and STREAM. A sender has LINK, TRANSMISSION, SYNC and ESSENCE. A module or bucket has only OVERALL. |
| 8 | **Lamp keys** | On the card of an open line. Hold one part at a status: red, yellow, green or dark. This is a forced status, for a test. |
| 9 | **LIVE** | On the card of an open line. Releases the forced status of that part. The light then shows the real reading. |

#### How to find what is wrong in the Tap

1. Step with › to RECEIVERS.
2. Look at the first line. The worst status is at the top.
3. Push the line to open its card.
4. Read the message beside the red or yellow light.
5. Do the same for SENDERS and MODULES.

**Result:** The message names the input or flow that stopped.

#### How to test the alarm of a monitoring system

1. Connect the controller to ws://\<computer>:9014/x-nmos/ncp/v1.0/bcp008.
2. Step with › to the group that you want.
3. Push a line to open its card.
4. Push the red lamp key of one part.
5. Make sure that the controller shows the alarm.
6. Push LIVE to release the status.

**Result:** The controller shows unhealthy, and then the real status again.

#### How to start a new count of faults

1. Push RESET.
2. Let the system run for the time that you want to check.
3. Open the card of a line.
4. Read the number beside each part.

**Result:** The number tells how often that part became worse since the RESET.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The module shows NO TAP. | The Audio Tap does not run on this computer. | Start the Ward-Beck Audio Tap on this computer. If you do not have it, push the NO TAP screen to download it. |
| A light stays yellow or red after the repair. | A better status waits for the DELAY. | Wait for the time that DELAY shows. For a dead sender, push RESET or start its program again. |
| A light does not agree with the sound. | A status is forced. | Push ALL LIVE. |
| A flow stopped, but its sender is dark and not red. | Nothing in the Tap reads that flow, so its stop is not a fault. | Look at the program or module that makes the flow, if you need it. |
| BUCKETS shows “No page has said”. | The console does not report the bucket on screen. | Set RACK REPORT on in SETTINGS, on the CONSOLE page. |

#### Good to know

- The Tap does not keep forced statuses after a restart. It keeps the DELAY.
- A sender is dead when its program stopped without closing its flow. The Tap then clears the flow, and the red light stays.

### N708 NMOS BCP-008 Status Monitor

#### What it is for

This module shows the status of the receivers, senders and modules of all devices on the network that support BCP-008. Use it to see the health of other equipment in one list.

#### How it works

The Audio Tap opens each device that NMOS IS-12 (Device Control and Monitoring) found, and also its own. It looks for status monitors in the device and asks for each change. The lights then follow the device at once. The Tap closes the devices 20 s after this module leaves the screen.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Count screen** | Shows how many monitors were HEARD, on how many DEVICES, and how many controls the Tap LOOKED at. ERR counts the devices that failed. Hold the pointer on the screen to read the cause. |
| 2 | **List** | Shows 8 monitors on a page, the worst first. Each line has the name, the message or device, and a traffic light. Push a line to open its card. |
| 3 | **BACK and NEXT** | Shown when more than 8 monitors are heard. Turn the pages of the list. |
| 4 | **Card** | Shows the device, the object number, the delay and each part of the monitor with its light, message and counter. |
| 5 | **RESET** | On the card of an open receiver or sender. Tells the device to clear the counters and messages of this monitor. |

#### How to check the health of another device

1. Read the count screen, and wait until HEARD stops to increase.
2. Find the name of the device in the list. Push NEXT if necessary.
3. Push the line.
4. Read the light and the message of each part on the card.

**Result:** You know which part of the stream has the fault: link, connection, clock or content.

#### How to clear the counters of a receiver

1. Push the line of the receiver.
2. Push RESET on its card.
3. Look at the counters on the card.

**Result:** The counters go away, and the device counts from zero.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The list shows “No BCP-008 monitors heard”. | The devices do not have BCP-008, or the Tap did not find them. | Look for the device in IS-12 HEARD on the NMOS IS-12 tab. Add its address in IS-12 NODE if it is not there. |
| The count screen shows ERR. | A device refused the connection or gave no answer. | Hold the pointer on the count screen and read the cause. The Tap tries again after 1 min. |
| The module shows NO TAP. | The Audio Tap does not run on this computer. | Start the Ward-Beck Audio Tap on this computer. If you do not have it, push the NO TAP screen to download it. |

#### Good to know

- A device with a wss:// address cannot be opened. Only ws:// works here.
<!-- /made:manual -->

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the N708 NMOS BCP-008 Status Generator" height="420">
<img src="docs/front-n708-bcp-008-monitor.png" alt="The front of the N708 NMOS BCP-008 Status Monitor" height="420">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: DISCOVERY in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number N708 for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#discovery-6](https://xtm.wbsps.ca/#discovery-6). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

**N708 NMOS BCP-008 Status Generator**

1. PUSH › to pick a group.
2. PUSH DELAY to set the wait in seconds.
3. PUSH a line to open its card.
4. PUSH a lamp key to force a status.
5. PUSH LIVE to let it go.
6. WATCH the light show the real status again.

**N708 NMOS BCP-008 Status Monitor**

1. WATCH HEARD count the lights it found.
2. PUSH a line to open its card.
3. PUSH RESET to clear its counters.
4. WATCH the counters on the card go away.
<!-- /made:use -->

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

## The rack report

Each XTM page tells the Tap on the same computer which rack is on screen, so that the GENERATOR can give that rack a
status. It is a `POST /api/bcp008` with `{"rack": {slot, name, modules, alarms}}`: the slot (A, or B in quadrants), the
lit footer key, the number of modules that show and the dot alarms that show. The page sends it after a change, then
again every 10 seconds, and never while it is hidden.

It is on by default. To switch it off: **SETTINGS → CONSOLE → LINE → RACK REPORT**. The choice is kept in the browser
(`localStorage` `xtm.rack-report`). With it off the page sends no rack report, and after 30 seconds the Tap sets that
rack Inactive. The keys on the two BCP-008 modules still work.

## Ins and outs

<!-- made:io -->
In: data only, no audio; out: data only, no audio.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/bcp008`**

```json
{
  "generator": {
    "delay": 3,
    "ready": false,
    "counts": {},
    "monitors": [],
    "href": "ws://192.0.2.20:9014/x-nmos/ncp/v1.0/bcp008"
  },
  "monitor": { "devices": [], "looked": 0, "states": {} },
  "events": []
}
```

**`POST /api/bcp008`**. The answer is the new state, as `GET` gives it.

```jsonc
{"delay":3}
```

**`GET /api/bcp008/dead`**

```json
{ "dead": [] }
```

**`GET /api/bcp008/monitors`**: the generator's monitors (NMOS IS-12 builds its objects from them)

```json
[]
```

**`GET /api/bcp008/monitor`**
<!-- /made:api -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-bcp008`](https://github.com/WardBeckSystems/N708-NMOS-BCP-008.WBSps.ca/tree/main/rust/src)

<details>
<summary>52 public items</summary>

| Public item | What it does |
|---|---|
| `struct Dead` (`dead`) | A dead transmitter. |
| `struct Watch` (`dead`) | The watch: the flows with no writer since a time, and the dead ones (flow id → what died). |
| `fn watch() -> MutexGuard<'static, Watch>` (`dead`) | Gives the watch, locked. |
| `fn look(&mut self, base: &Path, now: f64) -> Vec<Dead>` (`dead`, `Watch`) | Looks at each plugin flow under `base` once. |
| `fn list() -> Value` (`dead`) | Gives the dead transmitters as JSON (JavaScript Object Notation), the newest first. |
| `fn reset(id: &str)` (`dead`) | Forgets the dead transmitter `id` ("*": each one): its red light goes out. |
| `fn start()` (`dead`) | Starts the thread of the watch. |
| `struct Rack` (`generator`) | A bucket that an XTM page shows, as the page reported it. |
| `struct Monitor` (`generator`) | One monitor of the generator: what it watches and its rules' state. |
| `fn json(&self, forced: &[String]) -> Value` (`generator`, `Monitor`) | Gives the monitor as JSON (JavaScript Object Notation): key, group, role, label, classId, touchpoints, `props` (the properties), lights, active, forced. |
| `fn touchpoints(&self) -> Value` (`generator`, `Monitor`) | Gives the BCP-008 touchpoints: the IS-04 resource that the monitor watches, or none. |
| `struct Generator` (`generator`) | The generator: its monitors, the buckets, the forces and the settings. |
| `fn generator_try() -> Option<MutexGuard<'static, Generator>>` (`generator`) | Gives the generator, but only when no other thread holds it. |
| `fn generator() -> MutexGuard<'static, Generator>` (`generator`) | Gives the generator, locked. |
| `fn uuid(name: &str) -> String` (`generator`) | Gives a stable UUID (Universally Unique Identifier, version 5 layout) from a name. |
| `fn want()` (`generator`) | Records an ask: the face or a controller's IS-12 session looks. |
| `fn start()` (`generator`) | Starts the sampler thread: one reading each second while asked, then the rules. |
| `fn forced_of(&self, key: &str) -> Vec<String>` (`generator`, `Generator`) | Gives the forced domains of a monitor. |
| `fn list(&self) -> Vec<Value>` (`generator`, `Generator`) | Gives each monitor as JSON. |
| `fn monitors() -> Vec<Value>` (`generator`) | Gives each monitor now (the last reading). |
| `fn monitor(key: &str) -> Value` (`generator`) | Gives one monitor's properties and touchpoints, or null. |
| `fn plug()` (`plugin`) | Registers the BCP-008 plugin. |
| `const INACTIVE: u8 = 0` (`status`) | Status 0: Inactive in NcOverallStatus, NcConnectionStatus, NcTransmissionStatus, NcStreamStatus and NcEssenceStatus; NotUsed in NcSynchronizationStatus. |
| `const HEALTHY: u8 = 1` (`status`) | Status 1: Healthy (AllUp for the link). |
| `const PARTIAL: u8 = 2` (`status`) | Status 2: PartiallyHealthy (SomeDown for the link). |
| `const UNHEALTHY: u8 = 3` (`status`) | Status 3: Unhealthy (AllDown for the link). |
| `enum Class` (`status`) | The kind of monitor: the class that IS-12 serves it as. |
| `fn id(self) -> Value` (`status`, `Class`) | Gives the class id as JSON (JavaScript Object Notation). |
| `fn domains(self) -> [&'static str; 4]` (`status`, `Class`) | Gives the names of the domains, in property order (4p1 link, 4p4, 4p7 sync, 4p11). |
| `struct Reading` (`status`) | A reading: a status and its message. |
| `fn new(status: u8, message: impl Into<Option<String>>) -> Reading` (`status`, `Reading`) | Gives a reading. |
| `fn ok() -> Reading` (`status`, `Reading`) | Gives a Healthy reading with no message. |
| `struct Raw` (`status`) | What the generator read for one monitor at this moment. |
| `struct Machine` (`status`) | The state of one monitor between readings. |
| `fn new(class: Class, delay: u32, auto_reset: bool) -> Machine` (`status`, `Machine`) | Gives a new, inactive monitor state. |
| `fn active(&self) -> bool` (`status`, `Machine`) | Tells if the monitor is active. |
| `fn reset(&mut self)` (`status`, `Machine`) | Sets each counter and message back to nothing. |
| `fn step(&mut self, raw: &Raw, now: f64)` (`status`, `Machine`) | Takes a reading at `now` (seconds): activation, deactivation, each domain, then the overall status. |
| `fn lost_counters(&self) -> Value` (`status`, `Machine`) | Gives the lost packet counters (receiver) or transmission error counters (sender). |
| `fn late_counters(&self) -> Value` (`status`, `Machine`) | Gives the late packet counters. |
| `fn properties(&self) -> Map<String, Value>` (`status`, `Machine`) | Gives the properties by id ("3p1" …), as IS-12 serves them. |
| `fn lights(&self) -> Value` (`status`, `Machine`) | Gives the traffic lights by name: {overall, link, connection\|transmission, sync, stream\|essence}, each {status, message, counter}. |
| `struct Remote` (`watch`) | One IS-12 control that the monitor heard: its state and its monitors. |
| `fn ask()` (`watch`) | Records an ask (the face shows). |
| `fn start()` (`watch`) | Starts the looker thread. |
| `fn reset(href: &str, oid: u32) -> Result<Value, String>` (`watch`) | Invokes ResetCountersAndMessages on a monitor that the Tap heard (4m3 on a receiver monitor, 4m2 on a sender monitor). |
| `fn status() -> Value` (`watch`) | Gives the monitor's part of GET /api/bcp008: the devices with monitors, and the count of controls in each state. |
| `fn facts() -> (usize, usize, usize)` (`watch`) | Gives (controls looked at, controls open with monitors, monitors heard). |
| `fn status() -> Value` | Gives the reply of GET /api/bcp008: the generator's monitors and counts, the monitor's devices and the events. |
| `fn control(body: &Map<String, Value>) -> Result<Value, String>` | Applies POST /api/bcp008: a delay, a Set, a method, a reset, a force, a bucket report or a reset of a remote monitor. |
| `fn devices() -> Vec<wbs_plugin::Device>` | Gives the plugin's devices: the generator and the monitor. |
| `fn start()` | Starts the generator's sampler thread and the monitor's looker thread. |

</details>

### Face

| Export | File | What it is |
|---|---|---|
| `class Bcp008View` | [web/index.ts](web/index.ts) | The BCP-008 tab: the GENERATOR and MONITOR modules, their poll and their clicks. |
| `startRackReport()` | [web/rack-report.ts](web/rack-report.ts) | Starts the bucket report: a look after each change, and a POST {"bucket"} when a report changed or is due. |

`data-*` handles (the code looks for them): `data-b8-act`, `data-b8-card`, `data-b8-gen`, `data-b8-head`, `data-b8-mon`, `data-b8-pager`, `data-b8-rows`, `data-dm-alarm`, `data-does`, `data-rack-slot`, `data-view`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-b8`, `data-domain`, `data-kind`, `data-rack-break`, `data-rack-group`, `data-rack-units`, `data-s`, `data-status`, `data-step`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
The crate `wbs-bcp008` is a member of the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), where this repo is `modules/NMOS-BCP-008.WBSps.ca`. It builds there, not alone. Another crate of the workspace uses it with:

```toml
[dependencies]
wbs-bcp008 = { path = "../../NMOS-BCP-008.WBSps.ca/rust" }
```

The example [rust/examples/use_it.rs](rust/examples/use_it.rs):

```rust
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
```

Build and test:

```sh
git clone --recurse-submodules https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
cargo test -p wbs-bcp008
cargo run -p wbs-bcp008 --example use_it

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

## Reuse it

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-bcp008` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `NMOS-BCP-008.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/views/discovery-view.ts`):

  ```ts
  import { Bcp008View } from '../../NMOS-BCP-008.WBSps.ca/web';
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs NMOS-BCP-008.WBSps.ca
```
<!-- /made:test -->

## GENERATOR: a status for each item of the Tap

One status monitor for each of these:

| Group | What | Class | Active while | Domains |
|---|---|---|---|---|
| receivers | Each router destination (touchpoint: Discovery's IS-04 receiver) | NcReceiverMonitor `[1, 2, 2, 1]` | Something is routed to it | connection: each input flow written / some / none; stream: each input is there, at the destination's rate |
| senders | Each MXL flow (touchpoint: Discovery's IS-04 sender) | NcSenderMonitor `[1, 2, 2, 2]` | It was written | transmission: Healthy (shared memory); essence: written now / stopped |
| modules | Each Tap module (touchpoint: its IS-12 device) | NcStatusMonitor `[1, 2, 2]` | A device of it is on | The flows that its devices write and read |
| racks | The rack that each XTM page has on screen (`web/rack-report.ts`) | NcStatusMonitor | The page reported in the last 30 s | The dot alarms that show |

- Link: the carrier of the host's interface. External sync of receivers and senders: NotUsed, source `internal`, until
  the node locks to a PTP (Precision Time Protocol) grandmaster; then Healthy with the grandmaster as the source, and
  Unhealthy on a loss of lock.
- A CLOCK monitor in the modules group shows the clock of the node: active after a lock, red on a loss of lock.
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

## API (on the Tap, `localhost:8467`)

    GET  /api/bcp008                 {generator: {delay, ready, counts, monitors, href}, monitor: {devices, looked, states}, events}
    GET  /api/bcp008/dead            the dead transmitters: {dead: [{id, label, at}]}
    GET  /api/bcp008/monitors        the generator's monitors (NMOS IS-12 builds its objects from them)
    GET  /api/bcp008/monitor?key=    one: {props: {"3p1": …}, touchpoints}
    POST /api/bcp008  {"delay": s} | {"set": {key, id: "3p3"|"4p14", value}} | {"call": {key, method}}
                      | {"reset": key | "*"} | {"force": {key, domain, status: 0-3 | null, message?}} | {"unforce": true}
                      | {"rack": {slot, name, modules, alarms}} | {"remote_reset": {href, oid}}

`delay` is 0 … 3600 seconds. `href` is the IS-12 address of the monitors. `WBS_IS12_PORT` changes its port (9014).

```sh
curl -s localhost:8467/api/bcp008 -d '{"delay":3}'
curl -s localhost:8467/api/bcp008 -d '{"reset":"*"}'
```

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
| `rust/src/generator.rs` | The GENERATOR: the monitor set, the buckets, the forces, and the asks |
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

## MIDI 2.0

The MIDI (Musical Instrument Digital Interface) 2.0 profile is a draft: [midi/README.md](midi/README.md) and
[midi/profile.json](midi/profile.json). `tools/midi2_profiles.py` writes these files. Do not edit them by hand.
The profile publishes no parameters. Use IS-12 or the API above.

## Install and deploy

- **Audio Tap:** this repository is the submodule `modules/NMOS-BCP-008.WBSps.ca` of the
  [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap). The crate is `wbs-bcp008`. In the Tap's
  folder, run `git submodule update --init modules/NMOS-BCP-008.WBSps.ca`. Then run `cargo build --release`.
- **Run from source (Linux):** run `bash linux/run.sh` in the Tap's folder.
- **Install the Tap:** obey the "Quick Start" steps in the Tap's README.
- **XTM (Ward-Beck XTM console):** this repository is the submodule `NMOS-BCP-008.WBSps.ca`. Run `npm run build` in the XTM. The
  XTM maintainer publishes the site with `./deploy.sh`.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

## Licence

Licensed under the Apache License 2.0 (see LICENSE and NOTICE). © 2016 Tony Kuzub, contributor and maintainer.
Ward-Beck Systems is a trademark.
