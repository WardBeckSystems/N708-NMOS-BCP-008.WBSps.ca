# Test: NMOS BCP-008

## Automated test

From a clone of this repository alone: `node test/run.mjs` (it fetches the shell that
[module-interface.json](module-interface.json) names and writes `test/results/`; the guide is "Test a module" in the XTM's
[docs/SDK.md](https://github.com/WardBeckSystems/XTM.WBSps.ca/blob/main/docs/SDK.md#test-a-module)).

Run this command in the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca)):

```sh
node tools/module-test.mjs NMOS-BCP-008.WBSps.ca
```

The command uses [test/module-test.json](test/module-test.json). It checks these items:

| Check | What it checks |
|---|---|
| The links | The links in the README and TEST |
| `cargo test -p wbs-bcp008` | The BCP-008 rules: Healthy on activation and a worse status held for the delay, worse at once, better only after the delay, Inactive at once on deactivation, the transition counters, autoReset, the "Previously: …" messages, the reset of the counters. The stable UUIDs and the plain roles. |
| `cargo test -p wbs-is12` | The monitors as IS-12 objects in their blocks. Get, Set and the counter methods. A monitor that goes and comes back keeps its oid. |
| The face | The NMOS BCP-008 tab of DISCOVERY shows N708 at the top right, and nothing reaches past a module. With `--golden`: the same as `test/golden/` |
| `GET /api/bcp008` (only when the Tap answers) | The keys `generator`, `monitor`, `events` |
| `GET /api/bcp008/monitors` (only when the Tap answers) | It answers |

### AMWA IS-12-01

The IS-12 objects pass AMWA nmos-testing IS-12-01 against `ws://<host>:9014/x-nmos/ncp/v1.0/bcp008`. Run it in a
temporary container. Move the ports off the toolkit's ports: mount a UserConfig.py with `CONFIG.PORT_BASE = 5800` and
`CONFIG.WEBSOCKET_PORT_BASE = 6800` over `nmostesting/UserConfig.py`:

```sh
docker run --rm --network host --entrypoint "" -v $PWD/UserConfig.py:/home/nmos-testing/nmostesting/UserConfig.py:ro \
  -w /home/nmos-testing amwa/nmos-testing python3 nmos-test.py suite IS-12-01 --host <ip> <ip> null null \
  --port 9014 9014 0 0 --version v1.3 v1.0 v1.0 v1.0 --urlpath null x-nmos/ncp/v1.0/bcp008 null null --selection all
```

Keep the face on screen (or send `GET /api/bcp008` each few seconds) while it runs. The generator reads only while
asked.

## Test by hand

1. Open NMOS ▸ NMOS BCP-008. Make sure that both modules show N708 at the top right. On the GENERATOR, push › to SENDERS. Make sure that each MXL flow shows, green while it is
   written.
2. Click a sender. Make sure that the card shows its domains (link, transmission, sync, essence).
3. Push the red lamp key on ESSENCE. Make sure that the row turns red at once and shows FORCED. Make sure that the
   MONITOR row of the same sender (this Tap's own generator, heard over IS-12) turns red too.
4. Push LIVE. Make sure that the row turns green only after the delay (3 s; DELAY steps it), and the card shows
   "Previously: …".
5. Push › to BUCKETS. Make sure that the bucket on screen shows. A module with a dot alarm makes it yellow (red with alarms
   on half the bucket or more).
6. Close the page. Make sure that the bucket goes dark (Inactive) 30 s later.

Last test by hand: not recorded.

## Loss of lock (XTM.WBSps.ca#280)

1. Run the Tap on a host whose time service holds the clock on a PTP (Precision Time Protocol) grandmaster.
2. Open NMOS BCP-008. Make sure that the CLOCK monitor is green and that each sender shows the grandmaster as its
   source.
3. Disconnect the grandmaster. In 15 s or less, make sure that the sync lamp of CLOCK and of each sender is red.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```
