/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The rack on screen, told to the TAP for its BCP-008 status (user, 2026-12-12: "also what rack is on screen"): the
 * footer key lit (A, and B, the right-hand rack in quadrants), how many modules show, and the dot alarms showing
 * (setDotAlarm: each one's module and message). Sent when it changes, else every 10 s so the TAP knows the page is
 * still there (30 s without: Inactive). Nothing while the page is hidden; a TAP that does not answer is asked again
 * a minute later.
 */

const DAEMON = 'http://localhost:8467';
const LOOK_MS = 3000;
const AGAIN_MS = 10000;

const shown = (el: Element) => {
  const r = (el as HTMLElement).getBoundingClientRect();
  return (el as HTMLElement).offsetParent !== null && r.width > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
};

/** A module's words: the function at its foot. */
const moduleOf = (el: Element) => {
  let m: Element | null = el.parentElement;
  while (m && !m.querySelector(':scope > .wbs-mod-does')) m = m.parentElement;
  return m?.querySelector(':scope > .wbs-mod-does')?.textContent?.trim() ?? '';
};

function rack(slot: 'A' | 'B'): Record<string, unknown> | null {
  const key = document.querySelector(slot === 'A' ? '.footer-view-btn.active[data-view]' : '.footer-view-btn.active-b[data-view]');
  if (!key) return null;
  const name = key.querySelector('.footer-view-name')?.textContent?.trim() || (key as HTMLElement).dataset.view || '';
  const modules = [...document.querySelectorAll('.wbs-mod-does')].filter(shown).length;
  const alarms = [...document.querySelectorAll<HTMLElement>('[data-dm-alarm]')].filter(shown)
    .map((el) => [moduleOf(el), el.dataset.dmAlarm].filter(Boolean).join(': ')).slice(0, 32);
  return { slot, name, modules, alarms };
}

let started = false;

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
