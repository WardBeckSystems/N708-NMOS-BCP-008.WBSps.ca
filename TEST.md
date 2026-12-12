# Test: NMOS BCP-008

## Automated

From the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca)):

```sh
node tools/module-test.mjs NMOS-BCP-008.WBSps.ca
```

It runs [test/module-test.json](test/module-test.json): links, `cargo test -p wbs-bcp008 -p wbs-is12` (the BCP-008
rules: Healthy on activation and non-healthy held for the delay, worse at once, better only after the delay, Inactive
at once on deactivation, transition counters, autoReset, "Previously: …" messages, the counters' reset; in IS-12 the
monitors as objects in their blocks, Get / Set / the counter methods, a monitor gone and back with its oid), and
`GET /api/bcp008` when the Tap answers.

The IS-12 objects pass AMWA nmos-testing IS-12-01 against `ws://<host>:9014/x-nmos/ncp/v1.0/bcp008`. Run it in a
throwaway container, with the ports moved off the toolkit's (a UserConfig.py of `CONFIG.PORT_BASE = 5800`,
`CONFIG.WEBSOCKET_PORT_BASE = 6800` mounted over `nmostesting/UserConfig.py`):

```sh
docker run --rm --network host --entrypoint "" -v $PWD/UserConfig.py:/home/nmos-testing/nmostesting/UserConfig.py:ro \
  -w /home/nmos-testing amwa/nmos-testing python3 nmos-test.py suite IS-12-01 --host <ip> <ip> null null \
  --port 9014 9014 0 0 --version v1.3 v1.0 v1.0 v1.0 --urlpath null x-nmos/ncp/v1.0/bcp008 null null --selection all
```

Keep the face on screen (or `GET /api/bcp008` every few seconds) while it runs: the generator reads only while asked.

## By hand

1. NMOS ▸ NMOS BCP-008. GENERATOR, ‹ › to SENDERS: every MXL flow, green while it is written.
2. Click a sender: its domains (link, transmission, sync, essence) on the card. Press the red lamp key on ESSENCE: the
   row turns red at once, FORCED; the MONITOR beside it (this Tap's own generator, heard over IS-12) turns red too.
3. LIVE: back to green, but only after the delay (3 s: DELAY steps it). The card shows "Previously: …".
4. RACKS: the rack on screen (each page says what it shows). A module showing a dot alarm makes it yellow (red with
   alarms on half the rack or more). Close the page: 30 s later the rack goes dark (Inactive).
