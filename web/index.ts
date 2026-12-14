/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the MATRIX rack (MIXERS → MATRIX): the M826 Matrix Mixer, 16 MXL flows in × 16 out.
 *
 * Why: the DSP audit of 2026-12-13 (XTM.WBSps.ca#131, was MTX-1): "mix-minus feeds for remotes, press feeds, many
 * outputs from many inputs"; the model number M826 and the repo Matrix-Mixer.WBSps.ca are the user's (2026-12-13).
 * The Tap mixes (rust/); this file draws the rack and sends the clicks; matrix.ts holds the state.
 *
 * The rack, ten units wide (racks of ten):
 * - INPUTS 1-8 and 9-16 (one unit each): per input a red screen (the flow; click for the list) and its level bar.
 * - MATRIX (four units): 16 × 16 crosspoint keys, lit = ON (lit = live). A click turns a crosspoint on or off and
 *   selects it (the selected key glows). Under the grid, the selected crosspoint: its screen (IN › OUT), LEVEL and
 *   DELAY (Elma knobs; click a screen to type the value), and PRESET: MIX-MINUS (each output all but its own input),
 *   1:1, CLEAR.
 * - OUTPUTS 1-4 … 13-16 (one unit each): per output its name on yellow (the user's label, 8 characters; click to
 *   type), its width (red, click for the list) and its level bar. Each output is the flow wbs-matrix-out<n> for the
 *   router, labelled with the name.
 * - The model number M826 top right of each; the brand top left by theme. Without the Tap, the rack is dim.
 */

import { dotName } from '../../src/views/xtm/lib/dot-name';
import { openDotMenu, dotMenuOpenFrom, closeDotMenu, type DotChoice } from '../../src/views/xtm/lib/dot-select';
import { openDotKeyboard } from '../../src/views/xtm/lib/dot-keyboard';
import { ELMA_GAIN } from '../../src/modules/elma-knob';
import { racks } from '../../src/audio/engine/racks';
import { matrix, INS, OUTS, OFF_DB, MAX_DB, MAX_MS, type MatrixPost } from './matrix';
import './matrix.css';

/** Escapes text for HTML. Why: flow labels and names go into innerHTML. */
const esc = (v: unknown): string => String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));
/** The model number top right. Why: the user's number for the Matrix Mixer (2026-12-13). */
const MODEL = 'M826';
/** The width of the screens, characters. Why: the yellow user label is 8 characters (house rule). */
const COLS = 8;
/** The widths an output can take. Why: mono, stereo, 5.1, 7.1, 7.1.4, 16 (think 5.1 / N ch). */
const WIDTHS = [1, 2, 4, 6, 8, 12, 16];

/** Gives a level as text: OFF at the bottom. Why: the LEVEL screen and the tooltips. */
const lvl = (db: number): string => (db <= OFF_DB ? 'OFF' : `${db > 0 ? '+' : ''}${db.toFixed(1)} DB`);
/** Gives a knob angle (−135° … +135°) of `v` in lo … hi. Why: the knob shows the value of the Tap. */
const rot = (v: number, lo: number, hi: number): number => ((Math.max(lo, Math.min(hi, v)) - lo) / (hi - lo)) * 270 - 135;
/** Gives ' ir-idle' without the Tap. Why: without the Tap, the controls do nothing and the rack is dim. */
const idle = (): string => (matrix.online ? '' : ' ir-idle');
/** Gives the head of a module. Why: every module of the rack carries the brand and M826. */
const top = `<div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>${MODEL}</span></div>`;
/** Gives a level bar slot for the input or output `key`. Why: the meters move without a new drawing. */
const bar = (key: string): string => `<i class="mtx-bar" data-mtx-bar="${key}"><i></i></i>`;

/** Gives one INPUTS module, inputs `from` … `from + 7`. */
function inputsHtml(from: number): string {
  const lines = Array.from({ length: 8 }, (_, k) => {
    const i = matrix.m.inputs[from - 1 + k]!;
    const name = !matrix.online ? 'NO TAP' : i.flow ? (i.label || i.flow) : `IN ${i.n}`;
    return `<div class="mtx-line"><span class="mtx-num">${i.n}</span>
      <span class="mtx-screen" data-mtx-in="${i.n}" role="button" tabindex="0" title="${esc(i.flow ? `IN ${i.n}: ${i.flow}${i.channels ? `, ${i.channels} ch` : ''}; click to pick` : `IN ${i.n}: click to pick a flow`)}">${dotName(name, COLS, '', i.flow ? 'green' : 'red')}</span>
      ${bar(`i${i.n}`)}</div>`;
  }).join('');
  return `<section class="wbs-mod mtx-mod mtx-io${idle()}" aria-label="M826 inputs ${from}-${from + 7}">${top}
    <div class="wbs-mod-grp" data-title="INPUTS">${lines}</div>
    <div class="wbs-mod-does">IN ${from}-${from + 7}</div></section>`;
}

/** Gives one OUTPUTS module, outputs `from` … `from + 3`. */
function outputsHtml(from: number): string {
  const lines = Array.from({ length: 4 }, (_, k) => {
    const o = matrix.m.outputs[from - 1 + k]!;
    const live = matrix.m.xp.some((row, i) => row[o.n - 1]?.on && matrix.m.inputs[i]?.flow);
    return `<div class="wbs-mod-grp mtx-out" data-title="OUT ${o.n}">
      <span class="mtx-screen" data-mtx-name="${o.n}" role="button" tabindex="0" title="${esc(`${o.name}: the flow ${o.flow}; click to type a name`)}">${dotName(o.name, COLS, '', 'yellow')}</span>
      <div class="mtx-line"><span class="mtx-screen" data-mtx-width="${o.n}" role="button" tabindex="0" title="${esc(`${o.channels} channels: click to pick`)}">${dotName(`${o.channels} CH`, COLS, '', live ? 'green' : 'red')}</span>${bar(`o${o.n}`)}</div>
    </div>`;
  }).join('');
  return `<section class="wbs-mod mtx-mod mtx-io${idle()}" aria-label="M826 outputs ${from}-${from + 3}">${top}${lines}
    <div class="wbs-mod-does">OUT ${from}-${from + 3}</div></section>`;
}

/** Gives an Elma knob for `k` (level | delay). Why: LEVEL and DELAY of the selected crosspoint. */
const knob = (k: 'level' | 'delay', v: number, lo: number, hi: number, step: number, label: string): string =>
  `<div class="mtx-knob"><div class="wr-pan" style="--rot:${rot(v, lo, hi)}deg">${ELMA_GAIN}
    <input type="range" class="wr-mix-pan" data-mtx-knob="${k}" min="${lo}" max="${hi}" step="${step}" value="${v}" aria-label="${label}" title="${label} (double-click: ${k === 'level' ? '0 dB' : '0 ms'})"${matrix.online ? '' : ' disabled'}></div>
    <span class="mtx-lbl">${label}</span></div>`;

/** Gives the MATRIX module (four units): the grid and the selected crosspoint. */
function gridHtml(sel: [number, number]): string {
  const [si, so] = sel;
  const head = `<span></span>${Array.from({ length: OUTS }, (_, o) => `<span class="mtx-silk${o + 1 === so ? ' on' : ''}">${o + 1}</span>`).join('')}`;
  const rows = Array.from({ length: INS }, (_, i) => `<span class="mtx-silk${i + 1 === si ? ' on' : ''}">${i + 1}</span>${Array.from({ length: OUTS }, (_, o) => {
    const x = matrix.m.xp[i]![o]!;
    const t = `IN ${i + 1} › OUT ${o + 1}: ${x.on ? 'ON' : 'off'}, ${lvl(x.db)}${x.ms > 0 ? `, ${x.ms.toFixed(1)} ms` : ''}`;
    return `<button type="button" class="mtx-xp${x.on ? ' lit' : ''}${i + 1 === si && o + 1 === so ? ' sel' : ''}${x.ms > 0 ? ' late' : ''}" data-mtx-xp="${i + 1},${o + 1}" aria-pressed="${x.on}" title="${esc(t)}"></button>`;
  }).join('')}`).join('');
  const x = matrix.m.xp[si - 1]![so - 1]!;
  return `<section class="wbs-mod mtx-mod mtx-grid-mod${idle()}" data-rack-units="4" style="--rack-units:4" aria-label="M826 Matrix Mixer">${top}
    <div class="mtx-grid" role="grid" aria-label="crosspoints, inputs down, outputs across">${head}${rows}</div>
    <div class="mtx-sel">
      <div class="wbs-mod-grp" data-title="CROSSPOINT">${dotName(`${si}>${so}`, COLS, '', x.on ? 'green' : 'red')}
        <button type="button" class="wbs-key${x.on ? ' active' : ''}" data-mtx-on aria-pressed="${x.on}" title="ON: the input in the output">ON</button></div>
      <div class="wbs-mod-grp" data-title="LEVEL"><span class="mtx-screen" data-mtx-type="level" role="button" tabindex="0" title="click to type the level, dB">${dotName(lvl(x.db), COLS)}</span>${knob('level', x.db, OFF_DB, MAX_DB, 0.5, 'LEVEL')}</div>
      <div class="wbs-mod-grp" data-title="DELAY"><span class="mtx-screen" data-mtx-type="delay" role="button" tabindex="0" title="click to type the delay, ms">${dotName(`${x.ms.toFixed(1)} MS`, COLS)}</span>${knob('delay', x.ms, 0, MAX_MS, 0.5, 'DELAY')}</div>
      <div class="wbs-mod-grp mtx-presets" data-title="PRESET">
        <button type="button" class="wbs-key" data-mtx-preset="mixminus" title="MIX-MINUS: each output gets every input but its own (the delays stay)">MIX-MINUS</button>
        <button type="button" class="wbs-key" data-mtx-preset="diagonal" title="1:1: each output gets its own input">1:1</button>
        <button type="button" class="wbs-key" data-mtx-preset="clear" title="CLEAR: every crosspoint off">CLEAR</button>
      </div>
    </div>
    ${matrix.m.error ? `<div class="mtx-error" title="${esc(matrix.m.error)}">${dotName(matrix.m.error.toUpperCase(), 24, '', 'red')}</div>` : ''}
    <div class="wbs-mod-does">MATRIX MIXER</div></section>`;
}

/** The MATRIX rack view. Why: the XTM mounts one view for each rack. */
export class MatrixView {
  /** The selected crosspoint, [in, out] from 1. */
  private sel: [number, number] = [1, 1];
  /** True while a knob is held: the rack is not drawn again. */
  private held = false;
  /** The time of the last POST of each knob, ms. */
  private last = new Map<string, number>();

  constructor(private el: HTMLElement) {}

  /** Connects the view to the state and sets the handlers. Why: the XTM calls it once. */
  build(): this {
    matrix.onChange(() => this.render());
    matrix.onLevels(() => this.levels());
    matrix.watch(this.el);
    racks.watch(this.el); // The input lists need the MXL flows.
    this.render();
    this.el.addEventListener('click', (e) => this.click(e));
    this.el.addEventListener('keydown', (e) => { if ((e.key === 'Enter' || e.key === ' ') && (e.target as HTMLElement).matches('[role="button"]')) this.click(e); });
    this.el.addEventListener('input', (e) => { const r = (e.target as HTMLElement).closest<HTMLInputElement>('input[data-mtx-knob]'); if (r) this.knob(r, false); });
    this.el.addEventListener('change', (e) => { const r = (e.target as HTMLElement).closest<HTMLInputElement>('input[data-mtx-knob]'); if (r) this.knob(r, true); });
    this.el.addEventListener('dblclick', (e) => { const r = (e.target as HTMLElement).closest<HTMLInputElement>('input[data-mtx-knob]'); if (r) { r.value = '0'; this.knob(r, true); } });
    this.el.addEventListener('pointerdown', (e) => { if ((e.target as HTMLElement).closest('input[data-mtx-knob]')) this.held = true; });
    for (const ev of ['pointerup', 'pointercancel'] as const) window.addEventListener(ev, () => { if (this.held) { this.held = false; this.render(); } });
    return this;
  }

  /** Draws the rack again, except while a knob is held or a list or keyboard is open. Why: either would close. */
  private render(): void {
    if (this.held || document.querySelector('.dm-menu, .dm-kbd')) return;
    this.el.innerHTML = `<div class="wbs-bay ir-bay mtx-bay">${inputsHtml(1)}${inputsHtml(9)}${gridHtml(this.sel)}${[1, 5, 9, 13].map(outputsHtml).join('')}</div>`;
    this.levels();
  }

  /** Moves the level bars (−60 … 0 dBFS). Why: they change every poll; a paint is cheaper than a drawing. */
  private levels(): void {
    const put = (key: string, db: number) => this.el.querySelector<HTMLElement>(`[data-mtx-bar="${key}"]`)?.style.setProperty('--lvl', (matrix.online ? Math.max(0, Math.min(1, (db + 60) / 60)) : 0).toFixed(3));
    matrix.m.inputs.forEach((i) => put(`i${i.n}`, i.flow ? i.dbfs : -120));
    matrix.m.outputs.forEach((o) => put(`o${o.n}`, o.dbfs));
  }

  /** Sends a change of the selected crosspoint. Why: the keys, the knobs and the typed values all set it. */
  private setSel(change: { on?: boolean; db?: number; ms?: number }): void {
    matrix.set({ xp: this.sel, ...change } as MatrixPost);
  }

  /** Turns a knob at once and sends its value about 15 times a second (always on release). Why: no POST per pixel. */
  private knob(r: HTMLInputElement, done: boolean): void {
    const k = r.dataset.mtxKnob as 'level' | 'delay', v = +r.value;
    r.closest<HTMLElement>('.wr-pan')?.style.setProperty('--rot', `${k === 'level' ? rot(v, OFF_DB, MAX_DB) : rot(v, 0, MAX_MS)}deg`);
    const now = performance.now();
    if (!done && now - (this.last.get(k) ?? 0) < 66) return;
    this.last.set(k, now);
    this.setSel(k === 'level' ? { db: v } : { ms: v });
    if (done) this.render();
  }

  /** Opens a dot menu from `anchor`, or closes it when it is open from there. */
  private menu(e: Event, anchor: HTMLElement, choices: DotChoice[], now: string, pick: (v: string) => void, label: string): void {
    e.preventDefault();
    if (dotMenuOpenFrom(anchor)) { closeDotMenu(); return; }
    openDotMenu(anchor, choices, now, pick, undefined, label);
  }

  /** Handles a click (or Enter / Space). Why: one listener serves the whole rack, after each drawing. */
  private click(e: Event): void {
    if (!matrix.online) return;
    const t = e.target as HTMLElement;
    const at = (s: string) => t.closest<HTMLElement>(s);
    const xp = at('[data-mtx-xp]');
    if (xp) {
      const [i, o] = xp.dataset.mtxXp!.split(',').map(Number) as [number, number];
      this.sel = [i, o];
      matrix.set({ xp: [i, o], on: !matrix.m.xp[i - 1]![o - 1]!.on });
      this.render();
      return;
    }
    const x = matrix.m.xp[this.sel[0] - 1]![this.sel[1] - 1]!;
    if (at('[data-mtx-on]')) { this.setSel({ on: !x.on }); this.render(); return; }
    const p = at('[data-mtx-preset]');
    if (p) { matrix.set({ preset: p.dataset.mtxPreset as 'mixminus' }); return; }
    const ty = at('[data-mtx-type]');
    if (ty) {
      const lv = ty.dataset.mtxType === 'level';
      openDotKeyboard({ title: `${this.sel[0]}>${this.sel[1]} ${lv ? 'LEVEL DB (OFF = -80)' : 'DELAY MS (0 … 1000)'}`, value: lv ? String(x.db) : String(x.ms), max: 7, done: (v) => {
        const n = v.trim() === 'OFF' ? OFF_DB : parseFloat(v);
        if (!Number.isFinite(n)) return;
        this.setSel(lv ? { db: Math.max(OFF_DB, Math.min(MAX_DB, n)) } : { ms: Math.max(0, Math.min(MAX_MS, n)) });
        this.render();
      } });
      return;
    }
    const inp = at('[data-mtx-in]');
    if (inp) {
      const n = +inp.dataset.mtxIn!;
      // No output of the matrix in its own input list: that would be a loop.
      const choices: DotChoice[] = [{ value: '', label: `IN ${n} NONE` }, ...racks.flows
        .filter((f) => !f.id.startsWith('wbs-matrix-out') && f.rate === 48000)
        .map((f) => ({ value: f.id, label: `${f.label || f.id} (${f.channels})`, title: f.id }))];
      this.menu(e, inp, choices, matrix.m.inputs[n - 1]!.flow, (v) => matrix.set({ in: n, flow: v }), `IN ${n} input`);
      return;
    }
    const nm = at('[data-mtx-name]');
    if (nm) {
      const n = +nm.dataset.mtxName!;
      openDotKeyboard({ title: `M826 OUT ${n} NAME`, value: matrix.m.outputs[n - 1]!.name, max: COLS, done: (v) => matrix.set({ out: n, name: v.trim() || `OUT ${n}` }) });
      return;
    }
    const w = at('[data-mtx-width]');
    if (w) {
      const n = +w.dataset.mtxWidth!;
      this.menu(e, w, WIDTHS.map((c) => ({ value: String(c), label: `${c} CH` })), String(matrix.m.outputs[n - 1]!.channels), (v) => matrix.set({ out: n, channels: +v }), `OUT ${n} width`);
    }
  }
}
