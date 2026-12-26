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
 * onShown of src/modules/visible-loop.ts). It reads no layout (#87: a look each 3 seconds over the whole page with
 * getBoundingClientRect took up to 243 milliseconds). Each 10 seconds it sends the last report again, so that the TAP knows that the
 * page is still there (after 30 seconds with no report: Inactive). The page sends nothing while it is hidden. When the TAP
 * does not answer, the page tries again a minute later. The POST goes through the local network gate
 * (src/core/local-network.ts), so a public page that may not call this machine sends nothing.
 *
 * The user can switch the report off in SETTINGS (CONSOLE, LINE: RACK REPORT). It is on by default and the choice is
 * kept in this browser (localStorage `xtm.rack-report`). Off: nothing is sent, and the TAP sets the rack Inactive.
 *
 * Why a separate file: the rack report runs on each page from the start, not only when the BCP-008 face shows.
 * Used by index.ts (re-exported) and src/app.ts (startRackReport()).
 */

/** The address of the local Tap. Why: the Tap serves /api/bcp008 on this port. */
import { tapBase } from '../../src/core/tap-base';
import { onShown } from '../../src/modules/visible-loop';
const DAEMON = tapBase();
/** The time (milliseconds) that a burst of changes waits before one look. Why: a view switch shows many modules at once. */
const SETTLE_MILLISECONDS = 300;
/** The interval (milliseconds) of a report that did not change. Why: the TAP sets a rack Inactive after 30 seconds with no
 * report. */
const AGAIN_MILLISECONDS = 10000;
/** The time (milliseconds) that the page sends nothing after the TAP did not answer. */
const QUIET_MILLISECONDS = 60000;
/** The storage key of the SETTINGS choice. Why: the choice stays for the next visit. */
const STORE = 'xtm.rack-report';

/** The watched modules and alarms: the unsubscribe of each. Why: an element that left the page is not watched again. */
const watching = new Map<Element, () => void>();
/** The watched elements that show now (the observer tells). Why: counts without getBoundingClientRect. */
const onScreen = new Set<Element>();
/** Asks for one look after SETTLE_MILLISECONDS. Set by startRackReport. */
let soon: () => void = () => {};

/**
 * Tells if an element shows in the window, from the observer. The first call watches it.
 *
 * Why: only the modules and alarms on screen count, and the observer knows that with no layout.
 */
const shown = (element: Element): boolean => {
  if (!watching.has(element)) {
    watching.set(element, onShown(element, (on) => { if (on) onScreen.add(element); else onScreen.delete(element); soon(); }));
  }
  return onScreen.has(element);
};

/** Stops the watch of the elements that left the page. Why: a module drawn again must not stay in the observer. */
const forgetGone = (): void => {
  for (const [element, off] of watching) if (!element.isConnected) { off(); watching.delete(element); onScreen.delete(element); }
};

/** Gives the words of the module that holds `element`: the function at its foot. Why: an alarm names its module. */
const moduleOf = (element: Element) => {
  let moduleElement: Element | null = element.parentElement;
  while (moduleElement && !moduleElement.querySelector(':scope > .wbs-mod-does')) moduleElement = moduleElement.parentElement;
  // A title in two halves (src/modules/foot-title.ts) keeps its words in data-does: its text alone has no space between.
  const foot = moduleElement?.querySelector<HTMLElement>(':scope > .wbs-mod-does');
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
    .map((alarm) => [moduleOf(alarm), alarm.dataset.dmAlarm].filter(Boolean).join(': ')).slice(0, 32);
  return { slot, name, modules, alarms };
}

/**
 * Connects the SETTINGS check box, and gives a function that says whether the report is on. `changed` runs after a
 * change.
 *
 * Why: the user can stop the report. It is on unless the user switched it off.
 */
function bindReportSwitch(changed: (on: boolean) => void): () => boolean {
  let on = true;
  try { on = localStorage.getItem(STORE) !== 'off'; } catch { /* storage blocked: on */ }
  const checkbox = document.getElementById('chkRackReport') as HTMLInputElement | null;
  if (checkbox) {
    checkbox.checked = on;
    checkbox.addEventListener('change', () => {
      on = checkbox.checked;
      try { localStorage.setItem(STORE, on ? 'on' : 'off'); } catch { /* storage blocked: kept until reload */ }
      changed(on);
    });
  }
  return () => on;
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
  /** Says whether the user has the report on. After a change the next look sends each slot again. */
  const reportOn = bindReportSwitch(() => { for (const slot of ['A', 'B'] as const) delete last[slot]; soon(); });
  /** Sends one report. Why: the same POST for a new report and for one sent again. */
  const send = (reportText: string) => {
    fetch(`${DAEMON}/api/bcp008`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: reportText })
      .then((response) => { if (!response.ok) quietUntil = Date.now() + QUIET_MILLISECONDS; })
      .catch(() => { quietUntil = Date.now() + QUIET_MILLISECONDS; });
  };
  /** Looks at the slots and sends each report that changed. Why: the one scan, after a change. */
  const look = () => {
    timer = 0;
    if (!reportOn()) return;
    // hidden or quiet: the look is owed, and the keep-alive or the next show makes it
    if (document.hidden || Date.now() < quietUntil) { owed = true; return; }
    owed = false;
    forgetGone();
    for (const slot of ['A', 'B'] as const) {
      const report = rack(slot);
      if (!report) { delete last[slot]; continue; }
      const reportText = JSON.stringify({ rack: report });
      if (reportText === last[slot]) continue;
      last[slot] = reportText;
      sent[slot] = Date.now();
      send(reportText);
    }
  };
  soon = () => { if (!timer) timer = window.setTimeout(look, SETTLE_MILLISECONDS); };
  window.addEventListener('xtm-address', soon);
  window.addEventListener('dm-alarm', soon);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) soon(); });
  // The keep-alive: the last report again, with no new scan (a look only when one is owed)
  window.setInterval(() => {
    if (!reportOn() || document.hidden || Date.now() < quietUntil) return;
    if (owed) look();
    for (const slot of ['A', 'B'] as const) {
      const reportText = last[slot];
      if (!reportText || Date.now() - (sent[slot] ?? 0) < AGAIN_MILLISECONDS) continue;
      sent[slot] = Date.now();
      send(reportText);
    }
  }, AGAIN_MILLISECONDS);
  soon();
}
