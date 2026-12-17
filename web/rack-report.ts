/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * Tells the TAP which rack is on screen, for its BCP-008 status (user, 2026-12-12: "also what rack is on screen").
 *
 * The report gives the lit footer key (A, and B, the right-hand rack in quadrants), the number of modules that show,
 * and the dot alarms that show (setDotAlarm: the module and the message of each). The page counts only in the stage of
 * each slot (the switcher marks it data-rack-slot="A" or "B"), so in quadrants A and B give their own counts.
 *
 * The page looks again only when something changed: a view switch (the event xtm-address), a dot alarm that came or
 * went (the event dm-alarm), or a module or alarm that came on screen or went (an IntersectionObserver, through
 * onShown of src/modules/visible-loop.ts). It reads no layout (#87: a look each 3 s over the whole page with
 * getBoundingClientRect took up to 243 ms). Each 10 s it sends the last report again, so that the TAP knows that the
 * page is still there (after 30 s with no report: Inactive). The page sends nothing while it is hidden. When the TAP
 * does not answer, the page tries again a minute later. The POST goes through the local network gate
 * (src/core/local-network.ts), so a public page that may not call this machine sends nothing.
 *
 * Why a separate file: the rack report runs on each page from the start, not only when the BCP-008 face shows.
 * Used by index.ts (re-exported) and src/app.ts (startRackReport()).
 */

/** The address of the local Tap. Why: the Tap serves /api/bcp008 on this port. */
import { tapBase } from '../../src/core/tap-base';
import { onShown } from '../../src/modules/visible-loop';
const DAEMON = tapBase();
/** The time (ms) that a burst of changes waits before one look. Why: a view switch shows many modules at once. */
const SETTLE_MS = 300;
/** The interval (ms) of a report that did not change. Why: the TAP sets a rack Inactive after 30 s with no report. */
const AGAIN_MS = 10000;
/** The time (ms) that the page sends nothing after the TAP did not answer. */
const QUIET_MS = 60000;

/** The watched modules and alarms: the unsubscribe of each. Why: an element that left the page is not watched again. */
const watching = new Map<Element, () => void>();
/** The watched elements that show now (the observer tells). Why: counts without getBoundingClientRect. */
const onScreen = new Set<Element>();
/** Asks for one look after SETTLE_MS. Set by startRackReport. */
let soon: () => void = () => {};

/**
 * Tells if an element shows in the window, from the observer. The first call watches it.
 *
 * Why: only the modules and alarms on screen count, and the observer knows that with no layout.
 */
const shown = (el: Element): boolean => {
  if (!watching.has(el)) {
    watching.set(el, onShown(el, (on) => { if (on) onScreen.add(el); else onScreen.delete(el); soon(); }));
  }
  return onScreen.has(el);
};

/** Stops the watch of the elements that left the page. Why: a module drawn again must not stay in the observer. */
const forgetGone = (): void => {
  for (const [el, off] of watching) if (!el.isConnected) { off(); watching.delete(el); onScreen.delete(el); }
};

/** Gives the words of the module that holds `el`: the function at its foot. Why: an alarm names its module. */
const moduleOf = (el: Element) => {
  let m: Element | null = el.parentElement;
  while (m && !m.querySelector(':scope > .wbs-mod-does')) m = m.parentElement;
  // A title in two halves (src/modules/foot-title.ts) keeps its words in data-does: its text alone has no space between.
  const foot = m?.querySelector<HTMLElement>(':scope > .wbs-mod-does');
  return ((foot?.classList.contains('does-split') && foot.dataset.does) || foot?.textContent || '').trim();
};

/**
 * Gives the report of rack slot A or B, or null when no footer key is lit for it or no stage shows for it.
 *
 * Why: each slot is one monitor. The query looks only in the stage of the slot, not in the whole page.
 */
function rack(slot: 'A' | 'B'): Record<string, unknown> | null {
  const key = document.querySelector(slot === 'A' ? '.footer-view-btn.active[data-view]' : '.footer-view-btn.active-b[data-view]');
  const stage = document.querySelector(`[data-rack-slot="${slot}"]`);
  if (!key || !stage) return null;
  const name = key.querySelector('.footer-view-name')?.textContent?.trim() || (key as HTMLElement).dataset.view || '';
  const modules = [...stage.querySelectorAll('.wbs-mod-does')].filter(shown).length;
  const alarms = [...stage.querySelectorAll<HTMLElement>('[data-dm-alarm]')].filter(shown)
    .map((el) => [moduleOf(el), el.dataset.dmAlarm].filter(Boolean).join(': ')).slice(0, 32);
  return { slot, name, modules, alarms };
}

/** True after the first start. Why: the report must start only once. */
let started = false;

/**
 * Starts the rack report: a look after each change, and a POST {"rack"} when a report changed or is due.
 *
 * Why: the BCP-008 generator makes a status for the rack on screen. src/app.ts calls it once.
 */
export function startRackReport(): void {
  if (started) return;
  started = true;
  const last: Record<string, string> = {}, sent: Record<string, number> = {};
  let quietUntil = 0, timer = 0, owed = false;
  /** Sends one report. Why: the same POST for a new report and for one sent again. */
  const send = (k: string) => {
    fetch(`${DAEMON}/api/bcp008`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: k })
      .then((x) => { if (!x.ok) quietUntil = Date.now() + QUIET_MS; })
      .catch(() => { quietUntil = Date.now() + QUIET_MS; });
  };
  /** Looks at the slots and sends each report that changed. Why: the one scan, after a change. */
  const look = () => {
    timer = 0;
    // hidden or quiet: the look is owed, and the keep-alive or the next show makes it
    if (document.hidden || Date.now() < quietUntil) { owed = true; return; }
    owed = false;
    forgetGone();
    for (const slot of ['A', 'B'] as const) {
      const r = rack(slot);
      if (!r) { delete last[slot]; continue; }
      const k = JSON.stringify({ rack: r });
      if (k === last[slot]) continue;
      last[slot] = k;
      sent[slot] = Date.now();
      send(k);
    }
  };
  soon = () => { if (!timer) timer = window.setTimeout(look, SETTLE_MS); };
  window.addEventListener('xtm-address', soon);
  window.addEventListener('dm-alarm', soon);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) soon(); });
  // The keep-alive: the last report again, with no new scan (a look only when one is owed)
  window.setInterval(() => {
    if (document.hidden || Date.now() < quietUntil) return;
    if (owed) look();
    for (const slot of ['A', 'B'] as const) {
      const k = last[slot];
      if (!k || Date.now() - (sent[slot] ?? 0) < AGAIN_MS) continue;
      sent[slot] = Date.now();
      send(k);
    }
  }, AGAIN_MS);
  soon();
}
