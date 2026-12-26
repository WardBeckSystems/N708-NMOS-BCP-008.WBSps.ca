/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of NMOS (Networked Media Open Specifications) BCP-008 traffic-light status: a tab of the Discovery bay in
 * the NMOS drop-up. The TAP does the work (GET / POST /api/bcp008, this repository's rust/).
 *
 * The user asked for it (user, 2026-12-12: "under nmos I would like a NMOS BCP-008 Traffic-Light Status … monitoring
 * and status generator. two new modules"; "this should recieve the status and generate a statuse for each reciver
 * each transmitter", "and each module", "also what rack is on screen").
 *
 * - GENERATOR: a status monitor for each receiver, transmitter, TAP module and rack on screen. IS-12 serves them as
 *   objects (NcReceiverMonitor / NcSenderMonitor / NcStatusMonitor). ‹ › steps through the groups. The worst show
 *   first, 8 on a page. A click on a row opens its domains. The lamp keys hold its status there (FORCE: a test source
 *   for controllers). LIVE releases it. DELAY sets the statusReportingDelay of each monitor. RESET resets the counters
 *   and the messages.
 * - MONITOR: each BCP-008 monitor heard on the IS-12 devices on the network (this TAP's own too), subscribed. Its
 *   traffic light is live, the worst first. A click on a row opens its domains. RESET resets it on its device.
 *
 * Both show the model number N708 at the top right, and BCP-008 with their name at the foot.
 *
 * A traffic light: red Unhealthy, yellow PartiallyHealthy, green Healthy, dark Inactive (or NotUsed).
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { escapeMarkup } from '../../src/core/escape-markup';
import { tapBase } from '../../src/core/tap-base';
import { tell } from '../../src/app/ask';

export { startRackReport } from './rack-report';

/** The address of the local Tap. Why: the Tap serves /api/bcp008 on this port. */
const DAEMON = tapBase();
/** The poll interval (milliseconds) while the face shows. */
const POLL_MILLISECONDS = 2000;
/** The rows on a page. */
const PER = 8;
/** The generator's groups, in the order of ‹ ›. */
const GROUPS = ['receivers', 'senders', 'modules', 'racks'] as const;
/** The steps of the DELAY key (seconds). */
const DELAYS = [0, 1, 2, 3, 5, 10, 30];
/** The name of each status, 0 … 3. */
const WORD = ['INACTIVE', 'HEALTHY', 'PARTIAL', 'UNHEALTHY'];
/** The domains in order, by class: receiver, sender. Why: the card shows them in property order. */
const RECEIVER_DOMAINS = ['link', 'connection', 'sync', 'stream'], SENDER_DOMAINS = ['link', 'transmission', 'sync', 'essence'];
/** The properties of each domain on a monitor heard (status, message, counter). Why: the MONITOR card reads them by id. */
const DOMAIN_PROPERTIES: Record<string, [string, string, string]> = {
  link: ['4p1', '4p2', '4p3'], connection: ['4p4', '4p5', '4p6'], transmission: ['4p4', '4p5', '4p6'],
  sync: ['4p7', '4p8', '4p9'], stream: ['4p11', '4p12', '4p13'], essence: ['4p11', '4p12', '4p13'],
};

/** Gives a traffic light: red, yellow, green, with the lamp of the status lit (link: 1 AllUp … 3 AllDown, the same lamps). Why: each row and domain shows one. */
const light = (status: unknown, small = false) =>
  `<span class="b8-light${small ? ' b8-small' : ''}" data-s="${Number(status) || 0}" aria-label="${WORD[Number(status) || 0]}"><i></i><i></i><i></i></span>`;

/** Gives the kind of a class id: receiver, sender or status monitor. Why: the kind sets the domains on the card. */
const classOf = (id: unknown): 'receiver' | 'sender' | 'status' => {
  const classText = JSON.stringify(id);
  return classText === '[1,2,2,1]' ? 'receiver' : classText === '[1,2,2,2]' ? 'sender' : 'status';
};

/** A row to sort: its status and its name. */
type Sortable = { status: number; name: string };
/** Sorts the worst first, then by name. Why: a fault must show at the top. */
const byHealth = (first: Sortable, second: Sortable) => (second.status - first.status) || first.name.localeCompare(second.name);

/**
 * The BCP-008 tab: the GENERATOR and MONITOR modules, their poll and their clicks.
 *
 * Why: src/views/discovery-view.ts mounts it on the rack page "NMOS BCP-008".
 */
export class Bcp008View {
  private reply: any = null;
  private online: boolean | null = null;
  private group: (typeof GROUPS)[number] = 'receivers';
  /** The page of each module, by its kind (the data-kind values of the generator and the monitor). */
  private page = { gen: 0, mon: 0 };
  /** The row that is open: a generator key, and a heard monitor's href|oid. */
  private openGenerator = '';
  private openMonitor = '';
  private key = '';

  constructor(private root: HTMLElement) {}

  /** Draws the two modules and starts the poll while they show. Why: the Discovery bay calls it once. */
  build(): this {
    const moduleHtml = (kind: string, foot: string) => `
      <section class="dv-m498 b8-mod" data-b8="${kind}" data-rack-units="2" style="--rack-units:2"${kind === 'gen' ? ' data-rack-break="page" data-rack-group="NMOS BCP-008"' : ''} aria-label="BCP-008 ${foot}">
        <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>N708</span></div><div class="wbs-mod-does">BCP-008 ${foot}</div>
        <div class="b8-head" data-b8-head="${kind}"></div>
        <div class="dv-m498-body b8-rows" data-b8-rows="${kind}"></div>
        <div class="nmos-pager" data-b8-pager="${kind}"></div>
        <div class="b8-card" data-b8-card="${kind}"></div>
        <i class="dv-screw dv-screw-bottom"></i>
      </section>`;
    this.root.innerHTML = moduleHtml('gen', 'GENERATOR') + moduleHtml('mon', 'MONITOR');
    this.root.addEventListener('click', (clickEvent) => this.click(clickEvent));
    registerApiHover((element) => this.apiOf(element));
    // Read while a module of it shows. The bay is display: contents in the Rack, so it has no box to watch.
    const timer = new ShownTimer(POLL_MILLISECONDS, () => this.poll());
    this.root.querySelectorAll('.b8-mod').forEach((moduleElement) => timer.watch(moduleElement));
    return this;
  }

  /** Gets GET /api/bcp008 and draws it; NO TAP on a failure. Why: the face shows the live state. */
  private poll(): void {
    fetch(`${DAEMON}/api/bcp008`, { cache: 'no-store' })
      .then((response) => (response.ok ? response.json() : Promise.reject(response.status)))
      .then((reply) => { this.online = true; this.reply = reply; this.render(); })
      .catch(() => { this.online = false; this.reply = null; this.render(); });
  }

  /** Sends a POST /api/bcp008 and draws the reply, or shows its error. Why: each key acts through it. */
  private post(body: unknown): void {
    fetch(`${DAEMON}/api/bcp008`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
      .then((response) => response.json())
      .then((reply) => { if (reply?.error) void tell(reply.error); else if (reply?.generator) { this.reply = reply; this.key = ''; this.render(); } else this.poll(); })
      .catch(() => {});
  }

  /** Gives the generator's monitors of the group on screen, the worst first. Why: the GENERATOR rows show them. */
  private generatorMonitors(): any[] {
    return (this.reply?.generator?.monitors ?? []).filter((monitor: any) => monitor.group === this.group)
      .map((monitor: any) => ({ monitor, status: monitor.props['3p1'] ?? 0, name: monitor.label ?? monitor.key })).sort(byHealth).map((entry: any) => entry.monitor);
  }

  /** Gives each monitor heard, in one list: {href, device, m (the monitor)}, the worst first. Why: the MONITOR rows show them. */
  private heard(): any[] {
    return (this.reply?.monitor?.devices ?? []).flatMap((device: any) => (device.monitors ?? []).map((monitor: any) => ({ href: device.href, device: device.label, m: monitor })))
      .map((heard: any) => ({ heard, status: heard.m.props?.['3p1'] ?? 0, name: heard.m.props?.['1p6'] || heard.m.label || heard.m.role })).sort(byHealth).map((entry: any) => entry.heard);
  }

  /** Handles a click on a key or a row. Why: each control of the face acts through it. */
  private click(clickEvent: Event): void {
    const target = clickEvent.target as HTMLElement;
    const data = target.closest<HTMLElement>('[data-b8-act]')?.dataset;
    if (data) {
      const act = data.b8Act!;
      if (act === 'group') {
        const groupIndex = GROUPS.indexOf(this.group);
        this.group = GROUPS[(groupIndex + Number(data.step) + GROUPS.length) % GROUPS.length]!;
        this.page.gen = 0; this.openGenerator = ''; this.key = ''; this.render();
      } else if (act === 'page') {
        const kind = data.kind as 'gen' | 'mon';
        this.page[kind] = Math.max(0, this.page[kind] + Number(data.step)); this.key = ''; this.render();
      } else if (act === 'delay') {
        const now = this.reply?.generator?.delay ?? 3;
        const delayIndex = DELAYS.indexOf(now);
        this.post({ delay: DELAYS[((delayIndex < 0 ? 3 : delayIndex) + 1) % DELAYS.length] });
      } else if (act === 'reset') this.post({ reset: '*' });
      else if (act === 'force') this.post({ force: { key: this.openGenerator, domain: data.domain, status: data.status === '' ? null : Number(data.status) } });
      else if (act === 'unforce') this.post({ unforce: true });
      else if (act === 'remote-reset') {
        const [href, oid] = this.openMonitor.split('|');
        this.post({ remote_reset: { href, oid: Number(oid) } });
      }
      return;
    }
    const generatorKey = target.closest<HTMLElement>('[data-b8-gen]')?.dataset.b8Gen;
    if (generatorKey !== undefined) { this.openGenerator = this.openGenerator === generatorKey ? '' : generatorKey; this.key = ''; this.render(); return; }
    const monitorKey = target.closest<HTMLElement>('[data-b8-mon]')?.dataset.b8Mon;
    if (monitorKey !== undefined) { this.openMonitor = this.openMonitor === monitorKey ? '' : monitorKey; this.key = ''; this.render(); }
  }

  /** Gives the BACK / NEXT pager, or nothing for one page. Why: the module shows 8 rows at a time. */
  private pager(kind: 'gen' | 'mon', total: number): string {
    const pages = Math.max(1, Math.ceil(total / PER));
    if (this.page[kind] >= pages) this.page[kind] = pages - 1;
    const page = this.page[kind];
    return pages > 1 ? `<button type="button" class="wbs-key dv-btn" data-b8-act="page" data-kind="${kind}" data-step="-1" ${page ? '' : 'disabled'}>BACK</button>
      <span>${page * PER + 1}–${Math.min(total, page * PER + PER)} / ${total}</span>
      <button type="button" class="wbs-key dv-btn" data-b8-act="page" data-kind="${kind}" data-step="1" ${page + 1 < pages ? '' : 'disabled'}>NEXT</button>` : '';
  }

  /** Gives the HTML (HyperText Markup Language) of one row: the name, the second line and the traffic light. Why: both modules use the same row. */
  private row(attribute: string, open: boolean, status: number, name: string, sub: string, forced = false): string {
    return `<div class="dv-row b8-row${open ? ' dv-open' : ''}${status > 0 ? ' dv-live' : ''}${forced ? ' b8-forced' : ''}" ${attribute} title="${escapeMarkup(`${name} · ${WORD[status] ?? status}${sub ? ` · ${sub}` : ''}`)}">
      <span class="dv-strip"><span class="dv-name">${escapeMarkup(name)}</span><span class="dv-sub">${escapeMarkup(sub)}</span></span>${light(status).replace('b8-light', 'b8-light b8-tall')}</div>`;
  }

  /** Gives one domain on the card: its light, name, message and counter, and the FORCE keys on the generator. Why: the card lists the domains. */
  private domain(name: string, status: unknown, message: unknown, count: unknown, force: string | null, held: boolean): string {
    const keys = force === null ? '' : `<span class="b8-force">${[3, 2, 1, 0].map((keyStatus) =>
      `<button type="button" class="b8-fkey" data-b8-act="force" data-domain="${name}" data-status="${keyStatus}" data-s="${keyStatus}" aria-pressed="${held && Number(status) === keyStatus}" title="Hold ${name} at ${WORD[keyStatus]}"></button>`).join('')}
      <button type="button" class="wbs-key dv-btn b8-live" data-b8-act="force" data-domain="${name}" data-status="" ${held ? '' : 'disabled'} title="Back to its reading">LIVE</button></span>`;
    return `<div class="b8-dom">${light(status, true)}<span class="b8-dname">${escapeMarkup(name.toUpperCase())}${count ? ` <b>${escapeMarkup(count)}</b>` : ''}</span>${keys}
      <span class="b8-msg">${escapeMarkup(message ?? '')}</span></div>`;
  }

  /** Draws both modules, but only when what they show changed. Why: a redraw on each poll would close the hover cards. */
  private render(): void {
    const head = (kind: string) => this.root.querySelector<HTMLElement>(`[data-b8-head="${kind}"]`)!;
    const rows = (kind: string) => this.root.querySelector<HTMLElement>(`[data-b8-rows="${kind}"]`)!;
    const pager = (kind: string) => this.root.querySelector<HTMLElement>(`[data-b8-pager="${kind}"]`)!;
    const card = (kind: string) => this.root.querySelector<HTMLElement>(`[data-b8-card="${kind}"]`)!;
    if (this.online === false) {
      for (const kind of ['gen', 'mon']) { head(kind).innerHTML = '<div class="nmos-mode">NO TAP</div>'; rows(kind).innerHTML = ''; pager(kind).innerHTML = ''; card(kind).innerHTML = ''; }
      this.key = '';
      return;
    }
    const reply = this.reply;
    if (!reply) return;
    const key = JSON.stringify([this.group, this.page, this.openGenerator, this.openMonitor, reply.generator?.delay,
      reply.generator?.monitors?.map((monitor: any) => [monitor.props, monitor.label, monitor.sub, monitor.forced]),
      reply.monitor?.devices?.map((device: any) => [device.state, device.monitors?.map((monitor: any) => monitor.props)])]);
    if (key === this.key) return;
    this.key = key;

    // ---- GENERATOR ----
    const generator = reply.generator ?? {}, counts = generator.counts ?? {};
    const list = this.generatorMonitors();
    const forcedAny = (generator.monitors ?? []).some((monitor: any) => monitor.forced?.length);
    head('gen').innerHTML = `<div class="nmos-group"><button type="button" class="wbs-key dv-btn" data-b8-act="group" data-step="-1" aria-label="Before">‹</button>
        <span>${this.group === 'racks' ? 'BUCKETS' : escapeMarkup(this.group.toUpperCase())} · ${counts[this.group] ?? 0}</span>
        <button type="button" class="wbs-key dv-btn" data-b8-act="group" data-step="1" aria-label="After">›</button></div>
      <div class="b8-keys"><button type="button" class="wbs-key dv-key" data-b8-act="delay" title="statusReportingDelay of every monitor (click: next)">DELAY ${escapeMarkup(generator.delay ?? 3)} s</button>
        <button type="button" class="wbs-key dv-key" data-b8-act="reset" title="ResetCountersAndMessages on every monitor">RESET</button>
        ${forcedAny ? '<button type="button" class="wbs-key dv-key b8-warn" data-b8-act="unforce" title="Every forced status back to its reading">ALL LIVE</button>' : ''}</div>`;
    const generatorPage = this.page.gen;
    rows('gen').innerHTML = list.length
      ? list.slice(generatorPage * PER, generatorPage * PER + PER).map((monitor: any) => this.row(`data-b8-gen="${escapeMarkup(monitor.key)}"`, this.openGenerator === monitor.key, monitor.props['3p1'] ?? 0,
          monitor.label, monitor.props['3p2'] || monitor.sub, (monitor.forced ?? []).length > 0)).join('')
      : `<div class="dv-empty">${generator.ready === false ? 'Reading…' : this.group === 'racks' ? 'No page has said' : 'None'}</div>`;
    pager('gen').innerHTML = this.pager('gen', list.length);
    const openGenerated = (generator.monitors ?? []).find((monitor: any) => monitor.key === this.openGenerator);
    if (!openGenerated) { card('gen').innerHTML = ''; this.openGenerator = ''; }
    else {
      const kind = classOf(openGenerated.classId), lights = openGenerated.lights ?? {}, held = (domain: string) => (openGenerated.forced ?? []).includes(domain);
      const domains = kind === 'status' ? [this.domain('overall', lights.overall?.status, lights.overall?.message, lights.overall?.counter, 'overall', held('overall'))]
        : [this.domain('overall', lights.overall?.status, lights.overall?.message, lights.overall?.counter, null, false),
           ...(kind === 'receiver' ? RECEIVER_DOMAINS : SENDER_DOMAINS).map((name) => this.domain(name, lights[name]?.status, lights[name]?.message, lights[name]?.counter, name, held(name)))];
      const touchpoint = openGenerated.touchpoints?.[0]?.resource;
      card('gen').innerHTML = `<div class="nmos-head">${escapeMarkup(openGenerated.label)}${touchpoint ? ` <span class="b8-tp">${escapeMarkup(touchpoint.resourceType)} ${escapeMarkup(touchpoint.id)}</span>` : ''}</div>${domains.join('')}`;
    }

    // ---- MONITOR ----
    const monitor = reply.monitor ?? {};
    const heard = this.heard();
    const liveDevices = (monitor.devices ?? []).filter((device: any) => device.state === 'live').length;
    const failedDevices = (monitor.devices ?? []).filter((device: any) => device.state === 'error');
    head('mon').innerHTML = `<div class="nmos-mode" title="${escapeMarkup(failedDevices.map((device: any) => `${device.label}: ${device.error}`).join('\n'))}">${heard.length} HEARD · ${liveDevices} DEVICE${liveDevices === 1 ? '' : 'S'} · ${monitor.looked ?? 0} LOOKED${failedDevices.length ? ` · ${failedDevices.length} ERR` : ''}</div>`;
    const monitorPage = this.page.mon;
    rows('mon').innerHTML = heard.length
      ? heard.slice(monitorPage * PER, monitorPage * PER + PER).map((entry: any) => {
          const id = `${entry.href}|${entry.m.oid}`, properties = entry.m.props ?? {};
          return this.row(`data-b8-mon="${escapeMarkup(id)}"`, this.openMonitor === id, properties['3p1'] ?? 0, properties['1p6'] || entry.m.label || entry.m.role, properties['3p2'] || entry.device);
        }).join('')
      : `<div class="dv-empty">${(monitor.looked ?? 0) ? 'No BCP-008 monitors heard' : 'Listening…'}</div>`;
    pager('mon').innerHTML = this.pager('mon', heard.length);
    const openHeard = heard.find((entry: any) => `${entry.href}|${entry.m.oid}` === this.openMonitor);
    if (!openHeard) { card('mon').innerHTML = ''; this.openMonitor = ''; }
    else {
      const properties = openHeard.m.props ?? {}, kind = classOf(openHeard.m.classId);
      const domains = [this.domain('overall', properties['3p1'], properties['3p2'], null, null, false),
        ...(kind === 'status' ? [] : (kind === 'receiver' ? RECEIVER_DOMAINS : SENDER_DOMAINS).map((name) =>
          this.domain(name, properties[DOMAIN_PROPERTIES[name]![0]], properties[DOMAIN_PROPERTIES[name]![1]], properties[DOMAIN_PROPERTIES[name]![2]], null, false)))];
      const reset = kind === 'status' ? '' : '<button type="button" class="wbs-key dv-btn" data-b8-act="remote-reset" title="ResetCountersAndMessages on that device">RESET</button>';
      card('mon').innerHTML = `<div class="nmos-head">${escapeMarkup(properties['1p6'] || openHeard.m.label || openHeard.m.role)} <span class="b8-tp">${escapeMarkup(openHeard.device)} · oid ${openHeard.m.oid} · delay ${escapeMarkup(properties['3p3'] ?? '?')} s</span> ${reset}</div>${domains.join('')}`;
    }
  }

  /** Gives the API (Application Programming Interface) call of the control under the pointer, or null. Why: the API hover shows it (src/app/api-hover). */
  private apiOf(element: Element): ApiTarget | null {
    if (!this.root.contains(element)) return null;
    const data = (element as HTMLElement).dataset;
    const module = 'N708 NMOS BCP-008';
    const does = 'Traffic-light status (AMWA BCP-008): a status for every receiver, transmitter, TAP module and bucket on screen, and every status heard';
    const read = '/api/bcp008';
    if (data.b8Act === 'delay') return { module, does, control: 'DELAY', value: `${this.reply?.generator?.delay ?? 3} s`, range: DELAYS.join(' | '), method: 'POST', path: read, body: { delay: 3 }, read: `${read} → generator.delay` };
    if (data.b8Act === 'reset') return { module, does, control: 'RESET', value: 'every monitor', method: 'POST', path: read, body: { reset: '*' }, read };
    if (data.b8Act === 'force') return { module, does, control: `FORCE ${data.domain}`, value: data.status === '' ? 'LIVE' : WORD[Number(data.status)] ?? '', range: '0 Inactive | 1 Healthy | 2 Partial | 3 Unhealthy | null', method: 'POST', path: read, body: { force: { key: this.openGenerator, domain: data.domain, status: data.status === '' ? null : Number(data.status) } }, read: `${read} → generator.monitors[].forced` };
    if (data.b8Gen) return { module, does, control: data.b8Gen, value: (element as HTMLElement).title, method: 'GET', path: `${read}/monitor?key=${data.b8Gen}`, read: 'props: 3p1 overallStatus …' };
    if (data.b8Mon) return { module, does, control: data.b8Mon, value: (element as HTMLElement).title, method: 'GET', path: read, read: `${read} → monitor.devices[].monitors[]` };
    return null;
  }
}
