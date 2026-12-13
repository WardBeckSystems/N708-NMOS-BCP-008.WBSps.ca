/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * Tells the TAP which rack is on screen, for its BCP-008 status (user, 2026-12-12: "also what rack is on screen").
 *
 * The report gives the lit footer key (A, and B, the right-hand rack in quadrants), the number of modules that show,
 * and the dot alarms that show (setDotAlarm: the module and the message of each). The page sends it when it changes,
 * else each 10 s, so that the TAP knows that the page is still there (after 30 s with no report: Inactive). The page
 * sends nothing while it is hidden. When the TAP does not answer, the page tries again a minute later.
 *
 * Why a separate file: the rack report runs on each page from the start, not only when the BCP-008 face shows.
 * Used by index.ts (re-exported) and src/app.ts (startRackReport()).
 */

/** The address of the local Tap. Why: the Tap serves /api/bcp008 on this port. */
import { tapBase } from '../../src/core/tap-base';
const DAEMON = tapBase();
/** The interval of the look at the page (ms). */
const LOOK_MS = 3000;
/** The interval (ms) of a report that did not change. Why: the TAP sets a rack Inactive after 30 s with no report. */
const AGAIN_MS = 10000;

/** Tells if an element shows in the window. Why: only the modules and alarms on screen count. */
const shown = (el: Element) => {
  const r = (el as HTMLElement).getBoundingClientRect();
  return (el as HTMLElement).offsetParent !== null && r.width > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
};

/** Gives the words of the module that holds `el`: the function at its foot. Why: an alarm names its module. */
const moduleOf = (el: Element) => {
  let m: Element | null = el.parentElement;
  while (m && !m.querySelector(':scope > .wbs-mod-does')) m = m.parentElement;
  return m?.querySelector(':scope > .wbs-mod-does')?.textContent?.trim() ?? '';
};

/** Gives the report of rack slot A or B, or null when no footer key is lit for it. Why: each slot is one monitor. */
function rack(slot: 'A' | 'B'): Record<string, unknown> | null {
  const key = document.querySelector(slot === 'A' ? '.footer-view-btn.active[data-view]' : '.footer-view-btn.active-b[data-view]');
  if (!key) return null;
  const name = key.querySelector('.footer-view-name')?.textContent?.trim() || (key as HTMLElement).dataset.view || '';
  const modules = [...document.querySelectorAll('.wbs-mod-does')].filter(shown).length;
  const alarms = [...document.querySelectorAll<HTMLElement>('[data-dm-alarm]')].filter(shown)
    .map((el) => [moduleOf(el), el.dataset.dmAlarm].filter(Boolean).join(': ')).slice(0, 32);
  return { slot, name, modules, alarms };
}

/** True after the first start. Why: the report must start only once. */
let started = false;

/**
 * Starts the rack report: a look each 3 s, and a POST {"rack"} when a report changed or is due.
 *
 * Why: the BCP-008 generator makes a status for the rack on screen. src/app.ts calls it once.
 */
export function startRackReport(): void {
  if (started) return;
  started = true;
  const last: Record<string, string> = {}, sent: Record<string, number> = {};
  let quietUntil = 0;
  window.setInterval(() => {
    if (document.hidden || Date.now() < quietUntil) return;
    for (const slot of ['A', 'B'] as const) {
      const r = rack(slot);
      if (!r) continue;
      const k = JSON.stringify(r);
      if (k === last[slot] && Date.now() - (sent[slot] ?? 0) < AGAIN_MS) continue;
      last[slot] = k;
      sent[slot] = Date.now();
      fetch(`${DAEMON}/api/bcp008`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ rack: r }) })
        .then((x) => { if (!x.ok) quietUntil = Date.now() + 60000; })
        .catch(() => { quietUntil = Date.now() + 60000; });
    }
  }, LOOK_MS);
}
