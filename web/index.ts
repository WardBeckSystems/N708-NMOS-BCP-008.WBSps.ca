/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * NMOS BCP-008, traffic-light status, a tab of the Discovery bay in the NMOS drop-up (user, 2026-12-12: "under nmos I
 * would like a NMOS BCP-008 Traffic-Light Status … monitoring and status generator. two new modules"; "this should
 * recieve the status and generate a statuse for each reciver each transmitter", "and each module", "also what rack is
 * on screen"). The TAP does the work (GET / POST /api/bcp008, this repo's rust/).
 *
 *   GENERATOR   a status monitor for every receiver, transmitter, TAP module and rack on screen, served as IS-12 objects
 *               (NcReceiverMonitor / NcSenderMonitor / NcStatusMonitor). ‹ › steps the groups; the worst first, 8 a page.
 *               A row clicked opens its domains; the lamp keys hold its status there (FORCE: a test source for
 *               controllers), LIVE lets it go. DELAY: statusReportingDelay of every monitor. RESET: counters + messages.
 *   MONITOR     every BCP-008 monitor heard on the IS-12 devices out there (this TAP's own included), subscribed: its
 *               traffic light live, the worst first. A row clicked opens its domains; RESET resets it there.
 *
 * A traffic light: red Unhealthy, yellow PartiallyHealthy, green Healthy, dark Inactive (or NotUsed).
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { esc } from '../../NMOS-IS-04.WBSps.ca/web';

export { startRackReport } from './rack-report';

const DAEMON = 'http://localhost:8467';
const POLL_MS = 2000;
const PER = 8;
const GROUPS = ['receivers', 'senders', 'modules', 'racks'] as const;
const DELAYS = [0, 1, 2, 3, 5, 10, 30];
const WORD = ['INACTIVE', 'HEALTHY', 'PARTIAL', 'UNHEALTHY'];
/** the domains in order, by class: receiver, sender */
const RX = ['link', 'connection', 'sync', 'stream'], TX = ['link', 'transmission', 'sync', 'essence'];
/** each domain's properties on a monitor heard (status, message, counter) */
const PROPS: Record<string, [string, string, string]> = {
  link: ['4p1', '4p2', '4p3'], connection: ['4p4', '4p5', '4p6'], transmission: ['4p4', '4p5', '4p6'],
  sync: ['4p7', '4p8', '4p9'], stream: ['4p11', '4p12', '4p13'], essence: ['4p11', '4p12', '4p13'],
};

/** A traffic light: red, yellow, green; the one lit for the status (link: 1 AllUp … 3 AllDown, the same lamps). */
const light = (s: unknown, small = false) =>
  `<span class="b8-light${small ? ' b8-small' : ''}" data-s="${Number(s) || 0}" aria-label="${WORD[Number(s) || 0]}"><i></i><i></i><i></i></span>`;

const classOf = (id: unknown): 'rx' | 'tx' | 'st' => {
  const c = JSON.stringify(id);
  return c === '[1,2,2,1]' ? 'rx' : c === '[1,2,2,2]' ? 'tx' : 'st';
};

/** worst first, then by name */
const byHealth = (a: { s: number; n: string }, b: { s: number; n: string }) => (b.s - a.s) || a.n.localeCompare(b.n);

export class Bcp008View {
  private d: any = null;
  private online: boolean | null = null;
  private group: (typeof GROUPS)[number] = 'receivers';
  private page = { gen: 0, mon: 0 };
  /** the row opened: a generator key, a heard monitor's href|oid */
  private openGen = '';
  private openMon = '';
  private key = '';

  constructor(private el: HTMLElement) {}

  build(): this {
    const mod = (kind: string, foot: string) => `
      <section class="dv-m498 b8-mod" data-b8="${kind}" data-rack-units="2" style="--rack-units:2"${kind === 'gen' ? ' data-rack-break="page" data-rack-group="NMOS BCP-008"' : ''} aria-label="BCP-008 ${foot}">
        <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>BCP-008</span></div><div class="wbs-mod-does">${foot}</div>
        <div class="b8-head" data-b8-head="${kind}"></div>
        <div class="dv-m498-body b8-rows" data-b8-rows="${kind}"></div>
        <div class="nmos-pager" data-b8-pager="${kind}"></div>
        <div class="b8-card" data-b8-card="${kind}"></div>
        <i class="dv-screw dv-screw-bottom"></i>
      </section>`;
    this.el.innerHTML = mod('gen', 'GENERATOR') + mod('mon', 'MONITOR');
    this.el.addEventListener('click', (e) => this.click(e));
    registerApiHover((el) => this.apiOf(el));
    // read while a module of it shows (the bay is display: contents in the Rack: no box to watch)
    const timer = new ShownTimer(POLL_MS, () => this.poll());
    this.el.querySelectorAll('.b8-mod').forEach((m) => timer.watch(m));
    return this;
  }

  private poll(): void {
    fetch(`${DAEMON}/api/bcp008`, { cache: 'no-store' })
      .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
      .then((d) => { this.online = true; this.d = d; this.render(); })
      .catch(() => { this.online = false; this.d = null; this.render(); });
  }

  private post(body: unknown): void {
    fetch(`${DAEMON}/api/bcp008`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
      .then((r) => r.json())
      .then((d) => { if (d?.error) alert(d.error); else if (d?.generator) { this.d = d; this.key = ''; this.render(); } else this.poll(); })
      .catch(() => {});
  }

  private gens(): any[] {
    return (this.d?.generator?.monitors ?? []).filter((m: any) => m.group === this.group)
      .map((m: any) => ({ m, s: m.props['3p1'] ?? 0, n: m.label ?? m.key })).sort(byHealth).map((x: any) => x.m);
  }

  /** every monitor heard, flat: {href, device, m} */
  private heard(): any[] {
    return (this.d?.monitor?.devices ?? []).flatMap((x: any) => (x.monitors ?? []).map((m: any) => ({ href: x.href, device: x.label, m })))
      .map((h: any) => ({ h, s: h.m.props?.['3p1'] ?? 0, n: h.m.props?.['1p6'] || h.m.label || h.m.role })).sort(byHealth).map((x: any) => x.h);
  }

  private click(e: Event): void {
    const t = e.target as HTMLElement;
    const d = t.closest<HTMLElement>('[data-b8-act]')?.dataset;
    if (d) {
      const act = d.b8Act!;
      if (act === 'group') {
        const i = GROUPS.indexOf(this.group);
        this.group = GROUPS[(i + Number(d.step) + GROUPS.length) % GROUPS.length]!;
        this.page.gen = 0; this.openGen = ''; this.key = ''; this.render();
      } else if (act === 'page') {
        const k = d.kind as 'gen' | 'mon';
        this.page[k] = Math.max(0, this.page[k] + Number(d.step)); this.key = ''; this.render();
      } else if (act === 'delay') {
        const now = this.d?.generator?.delay ?? 3;
        const i = DELAYS.indexOf(now);
        this.post({ delay: DELAYS[((i < 0 ? 3 : i) + 1) % DELAYS.length] });
      } else if (act === 'reset') this.post({ reset: '*' });
      else if (act === 'force') this.post({ force: { key: this.openGen, domain: d.domain, status: d.status === '' ? null : Number(d.status) } });
      else if (act === 'unforce') this.post({ unforce: true });
      else if (act === 'remote-reset') {
        const [href, oid] = this.openMon.split('|');
        this.post({ remote_reset: { href, oid: Number(oid) } });
      }
      return;
    }
    const g = t.closest<HTMLElement>('[data-b8-gen]')?.dataset.b8Gen;
    if (g !== undefined) { this.openGen = this.openGen === g ? '' : g; this.key = ''; this.render(); return; }
    const m = t.closest<HTMLElement>('[data-b8-mon]')?.dataset.b8Mon;
    if (m !== undefined) { this.openMon = this.openMon === m ? '' : m; this.key = ''; this.render(); }
  }

  private pager(kind: 'gen' | 'mon', total: number): string {
    const pages = Math.max(1, Math.ceil(total / PER));
    if (this.page[kind] >= pages) this.page[kind] = pages - 1;
    const p = this.page[kind];
    return pages > 1 ? `<button type="button" class="dv-btn" data-b8-act="page" data-kind="${kind}" data-step="-1" ${p ? '' : 'disabled'}>BACK</button>
      <span>${p * PER + 1}–${Math.min(total, p * PER + PER)} / ${total}</span>
      <button type="button" class="dv-btn" data-b8-act="page" data-kind="${kind}" data-step="1" ${p + 1 < pages ? '' : 'disabled'}>NEXT</button>` : '';
  }

  private row(attr: string, open: boolean, s: number, name: string, sub: string, forced = false): string {
    return `<div class="dv-row b8-row${open ? ' dv-open' : ''}${s > 0 ? ' dv-live' : ''}${forced ? ' b8-forced' : ''}" ${attr} title="${esc(`${name} · ${WORD[s] ?? s}${sub ? ` · ${sub}` : ''}`)}">
      <span class="dv-strip"><span class="dv-name">${esc(name)}</span><span class="dv-sub">${esc(sub)}</span></span>${light(s).replace('b8-light', 'b8-light b8-tall')}</div>`;
  }

  /** One domain on the card: its light, name, message and counter (and the FORCE keys on the generator). */
  private domain(name: string, s: unknown, msg: unknown, count: unknown, force: string | null, held: boolean): string {
    const keys = force === null ? '' : `<span class="b8-force">${[3, 2, 1, 0].map((v) =>
      `<button type="button" class="b8-fkey" data-b8-act="force" data-domain="${name}" data-status="${v}" data-s="${v}" aria-pressed="${held && Number(s) === v}" title="Hold ${name} at ${WORD[v]}"></button>`).join('')}
      <button type="button" class="dv-btn b8-live" data-b8-act="force" data-domain="${name}" data-status="" ${held ? '' : 'disabled'} title="Back to its reading">LIVE</button></span>`;
    return `<div class="b8-dom">${light(s, true)}<span class="b8-dname">${esc(name.toUpperCase())}${count ? ` <b>${esc(count)}</b>` : ''}</span>${keys}
      <span class="b8-msg">${esc(msg ?? '')}</span></div>`;
  }

  private render(): void {
    const head = (k: string) => this.el.querySelector<HTMLElement>(`[data-b8-head="${k}"]`)!;
    const rows = (k: string) => this.el.querySelector<HTMLElement>(`[data-b8-rows="${k}"]`)!;
    const pager = (k: string) => this.el.querySelector<HTMLElement>(`[data-b8-pager="${k}"]`)!;
    const card = (k: string) => this.el.querySelector<HTMLElement>(`[data-b8-card="${k}"]`)!;
    if (this.online === false) {
      for (const k of ['gen', 'mon']) { head(k).innerHTML = '<div class="nmos-mode">NO TAP</div>'; rows(k).innerHTML = ''; pager(k).innerHTML = ''; card(k).innerHTML = ''; }
      this.key = '';
      return;
    }
    const D = this.d;
    if (!D) return;
    const key = JSON.stringify([this.group, this.page, this.openGen, this.openMon, D.generator?.delay, D.generator?.monitors?.map((m: any) => [m.props, m.label, m.sub, m.forced]),
      D.monitor?.devices?.map((x: any) => [x.state, x.monitors?.map((m: any) => m.props)])]);
    if (key === this.key) return;
    this.key = key;

    // ---- GENERATOR ----
    const g = D.generator ?? {}, counts = g.counts ?? {};
    const list = this.gens();
    const forcedAny = (g.monitors ?? []).some((m: any) => m.forced?.length);
    head('gen').innerHTML = `<div class="nmos-group"><button type="button" class="dv-btn" data-b8-act="group" data-step="-1" aria-label="Before">‹</button>
        <span>${esc(this.group.toUpperCase())} · ${counts[this.group] ?? 0}</span>
        <button type="button" class="dv-btn" data-b8-act="group" data-step="1" aria-label="After">›</button></div>
      <div class="b8-keys"><button type="button" class="dv-key" data-b8-act="delay" title="statusReportingDelay of every monitor (click: next)">DELAY ${esc(g.delay ?? 3)} s</button>
        <button type="button" class="dv-key" data-b8-act="reset" title="ResetCountersAndMessages on every monitor">RESET</button>
        ${forcedAny ? '<button type="button" class="dv-key b8-warn" data-b8-act="unforce" title="Every forced status back to its reading">ALL LIVE</button>' : ''}</div>`;
    const p = this.page.gen;
    rows('gen').innerHTML = list.length
      ? list.slice(p * PER, p * PER + PER).map((m: any) => this.row(`data-b8-gen="${esc(m.key)}"`, this.openGen === m.key, m.props['3p1'] ?? 0,
          m.label, m.props['3p2'] || m.sub, (m.forced ?? []).length > 0)).join('')
      : `<div class="dv-empty">${g.ready === false ? 'Reading…' : this.group === 'racks' ? 'No page has said' : 'None'}</div>`;
    pager('gen').innerHTML = this.pager('gen', list.length);
    const om = (g.monitors ?? []).find((m: any) => m.key === this.openGen);
    if (!om) { card('gen').innerHTML = ''; this.openGen = ''; }
    else {
      const c = classOf(om.classId), L = om.lights ?? {}, held = (d: string) => (om.forced ?? []).includes(d);
      const doms = c === 'st' ? [this.domain('overall', L.overall?.status, L.overall?.message, L.overall?.counter, 'overall', held('overall'))]
        : [this.domain('overall', L.overall?.status, L.overall?.message, L.overall?.counter, null, false),
           ...(c === 'rx' ? RX : TX).map((n) => this.domain(n, L[n]?.status, L[n]?.message, L[n]?.counter, n, held(n)))];
      const tp = om.touchpoints?.[0]?.resource;
      card('gen').innerHTML = `<div class="nmos-head">${esc(om.label)}${tp ? ` <span class="b8-tp">${esc(tp.resourceType)} ${esc(tp.id)}</span>` : ''}</div>${doms.join('')}`;
    }

    // ---- MONITOR ----
    const mon = D.monitor ?? {};
    const heard = this.heard();
    const devs = (mon.devices ?? []).filter((x: any) => x.state === 'live').length;
    const errs = (mon.devices ?? []).filter((x: any) => x.state === 'error');
    head('mon').innerHTML = `<div class="nmos-mode" title="${esc(errs.map((x: any) => `${x.label}: ${x.error}`).join('\n'))}">${heard.length} HEARD · ${devs} DEVICE${devs === 1 ? '' : 'S'} · ${mon.looked ?? 0} LOOKED${errs.length ? ` · ${errs.length} ERR` : ''}</div>`;
    const q = this.page.mon;
    rows('mon').innerHTML = heard.length
      ? heard.slice(q * PER, q * PER + PER).map((h: any) => {
          const id = `${h.href}|${h.m.oid}`, P = h.m.props ?? {};
          return this.row(`data-b8-mon="${esc(id)}"`, this.openMon === id, P['3p1'] ?? 0, P['1p6'] || h.m.label || h.m.role, P['3p2'] || h.device);
        }).join('')
      : `<div class="dv-empty">${(mon.looked ?? 0) ? 'No BCP-008 monitors heard' : 'Listening…'}</div>`;
    pager('mon').innerHTML = this.pager('mon', heard.length);
    const oh = heard.find((h: any) => `${h.href}|${h.m.oid}` === this.openMon);
    if (!oh) { card('mon').innerHTML = ''; this.openMon = ''; }
    else {
      const P = oh.m.props ?? {}, c = classOf(oh.m.classId);
      const doms = [this.domain('overall', P['3p1'], P['3p2'], null, null, false),
        ...(c === 'st' ? [] : (c === 'rx' ? RX : TX).map((n) => this.domain(n, P[PROPS[n]![0]], P[PROPS[n]![1]], P[PROPS[n]![2]], null, false)))];
      const reset = c === 'st' ? '' : '<button type="button" class="dv-btn" data-b8-act="remote-reset" title="ResetCountersAndMessages on that device">RESET</button>';
      card('mon').innerHTML = `<div class="nmos-head">${esc(P['1p6'] || oh.m.label || oh.m.role)} <span class="b8-tp">${esc(oh.device)} · oid ${oh.m.oid} · delay ${esc(P['3p3'] ?? '?')} s</span> ${reset}</div>${doms.join('')}`;
    }
  }

  /** What a control here is on the TAP, for the card a resting pointer opens. */
  private apiOf(el: Element): ApiTarget | null {
    if (!this.el.contains(el)) return null;
    const d = (el as HTMLElement).dataset;
    const module = 'BCP-008 NMOS';
    const does = 'Traffic-light status (AMWA BCP-008): a status for every receiver, transmitter, TAP module and rack on screen, and every status heard';
    const read = '/api/bcp008';
    if (d.b8Act === 'delay') return { module, does, control: 'DELAY', value: `${this.d?.generator?.delay ?? 3} s`, range: DELAYS.join(' | '), method: 'POST', path: read, body: { delay: 3 }, read: `${read} → generator.delay` };
    if (d.b8Act === 'reset') return { module, does, control: 'RESET', value: 'every monitor', method: 'POST', path: read, body: { reset: '*' }, read };
    if (d.b8Act === 'force') return { module, does, control: `FORCE ${d.domain}`, value: d.status === '' ? 'LIVE' : WORD[Number(d.status)] ?? '', range: '0 Inactive | 1 Healthy | 2 Partial | 3 Unhealthy | null', method: 'POST', path: read, body: { force: { key: this.openGen, domain: d.domain, status: d.status === '' ? null : Number(d.status) } }, read: `${read} → generator.monitors[].forced` };
    if (d.b8Gen) return { module, does, control: d.b8Gen, value: (el as HTMLElement).title, method: 'GET', path: `${read}/monitor?key=${d.b8Gen}`, read: 'props: 3p1 overallStatus …' };
    if (d.b8Mon) return { module, does, control: d.b8Mon, value: (el as HTMLElement).title, method: 'GET', path: read, read: `${read} → monitor.devices[].monitors[]` };
    return null;
  }
}

