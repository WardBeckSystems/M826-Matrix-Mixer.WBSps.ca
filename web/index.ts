/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the MATRIX rack (MIXERS → MATRIX): the M826 Matrix Mixer, 16 MXL (Media eXchange Layer) flows in × 16
 * out.
 *
 * Why: the DSP (Digital Signal Processing) audit of 2026-12-13 (XTM.WBSps.ca#131, was MTX-1): "mix-minus feeds for
 * remotes, press feeds, many outputs from many inputs"; the model number M826 and the repository Matrix-Mixer.WBSps.ca
 * are the user's (2026-12-13).
 * The Tap mixes (rust/); this file draws the rack and sends the clicks; matrix.ts holds the state.
 *
 * The rack, ten units wide (racks of ten):
 * - INPUTS 1-8 and 9-16 (one unit each): per input a red screen (the flow; click for the list) and its level bar.
 * - MATRIX (four units): 16 × 16 crosspoint keys, lit = ON (lit = live). A click turns a crosspoint on or off and
 *   selects it (the selected key glows). Under the grid, the selected crosspoint: its screen (IN › OUT), LEVEL and
 *   DELAY (Elma knobs; click a screen to type the value), and PRESET: MIX-MINUS (each output all but its own input),
 *   1:1, CLEAR.
 * - RETURN (one unit): the mix-minus of the selected output. OWN picks the input of its listener; the list under it is
 *   what the return HEARS, each with its level; a lamp lights when the own input is missing; GROUP puts the selected
 *   input in a group (a return leaves out its own group). In a return's column of the grid a lit key is heard, and a
 *   click leaves an input out or takes it back (XTM (Ward-Beck XTM console) issue WardBeckSystems/XTM.WBSps.ca#297).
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
import { heldPick, pickWindow } from '../../src/modules/flow-options';
import { matrix, INPUTS, OUTPUTS, OFF_DECIBELS, TOP_DECIBELS, LONGEST_DELAY_MILLISECONDS, type Crosspoint, type MatrixPost } from './matrix';
import './matrix.css';
import { escapeMarkup } from '../../src/core/escape-markup';

/** The model number top right. Why: the user's number for the Matrix Mixer (2026-12-13). */
const MODEL = 'M826';
/** The width of the screens, characters. Why: the yellow user label is 8 characters (house rule). */
const SCREEN_CHARACTERS = 8;
/** The widths an output can take. Why: mono, stereo, 5.1, 7.1, 7.1.4, 16 (think 5.1 / N channels). */
const WIDTHS = [1, 2, 4, 6, 8, 12, 16];
/** The input groups a list offers (0: none). */
const GROUP_NUMBERS = [0, 1, 2, 3, 4, 5, 6, 7, 8];

/** Gives the return that output `output` is, or undefined. */
const returnOf = (output: number) => matrix.state.returns?.find((paired) => paired.out === output);
/** Tells if input `input` is in output `output`: a return says what it hears, else the ON key. */
const isIn = (input: number, output: number): boolean => returnOf(output)?.hears.some((heard) => heard.n === input) ?? matrix.state.xp[input - 1]![output - 1]!.on;
/** Gives the left out set of output `output` with input `input` put in or taken out, as the Tap reads it ("3,5"). */
const toggledExcluded = (output: number, input: number): string => {
  const set = new Set((matrix.state.excluded?.[output - 1] ?? '').split(',').filter(Boolean).map(Number));
  if (!set.delete(input)) set.add(input);
  return [...set].sort((first, second) => first - second).join(',');
};

/** Gives a level as text: OFF at the bottom. Why: the LEVEL screen and the tooltips. */
const levelText = (decibels: number): string => (decibels <= OFF_DECIBELS ? 'OFF' : `${decibels > 0 ? '+' : ''}${decibels.toFixed(1)} DB`);
/** Gives a knob angle (−135° … +135°) of `value` in `lowest` … `highest`. Why: the knob shows the value of the Tap. */
const knobAngle = (value: number, lowest: number, highest: number): number => ((Math.max(lowest, Math.min(highest, value)) - lowest) / (highest - lowest)) * 270 - 135;
/** Gives ' ir-idle' without the Tap. Why: without the Tap, the controls do nothing and the rack is dim. */
const idle = (): string => (matrix.online ? '' : ' ir-idle');
/** Gives the head of a module. Why: every module of the rack carries the brand and M826. */
const top = `<div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>${MODEL}</span></div>`;
/** Gives a level bar slot for the input or output `key`. Why: the meters move without a new drawing. */
const bar = (key: string): string => `<i class="mtx-bar" data-mtx-bar="${key}"><i></i></i>`;

/** Gives one INPUTS module, inputs `from` … `from + 7`. */
function inputsHtml(from: number): string {
  const lines = Array.from({ length: 8 }, (_, line) => {
    const input = matrix.state.inputs[from - 1 + line]!;
    // A flow that is gone stays picked: its name and GONE, never its id (src/modules/flow-options.ts, XTM (Ward-Beck XTM console) issue 444).
    const name = !matrix.online ? 'NO TAP' : input.flow ? pickWindow(input.flow, input.label, SCREEN_CHARACTERS, 1).text : `IN ${input.n}`;
    return `<div class="mtx-line"><span class="mtx-num">${input.n}</span>
      <span class="mtx-screen" data-mtx-in="${input.n}" role="button" tabindex="0" title="${escapeMarkup(input.flow ? `IN ${input.n}: ${input.flow}${input.channels ? `, ${input.channels} ch` : ''}; click to pick` : `IN ${input.n}: click to pick a flow`)}">${dotName(name, SCREEN_CHARACTERS, '', input.flow ? 'green' : 'red')}</span>
      ${bar(`i${input.n}`)}</div>`;
  }).join('');
  return `<section class="wbs-mod mtx-mod mtx-io${idle()}" aria-label="M826 inputs ${from}-${from + 7}">${top}
    <div class="wbs-mod-grp" data-title="INPUTS">${lines}</div>
    <div class="wbs-mod-does">IN ${from}-${from + 7}</div></section>`;
}

/** Gives one OUTPUTS module, outputs `from` … `from + 3`. */
function outputsHtml(from: number): string {
  const lines = Array.from({ length: 4 }, (_, line) => {
    const output = matrix.state.outputs[from - 1 + line]!;
    const live = matrix.state.inputs.some((input) => input.flow && isIn(input.n, output.n));
    return `<div class="wbs-mod-grp mtx-out" data-title="OUT ${output.n}">
      <span class="mtx-screen" data-mtx-name="${output.n}" role="button" tabindex="0" title="${escapeMarkup(`${output.name}: the flow ${output.flow}; click to type a name`)}">${dotName(output.name, SCREEN_CHARACTERS, '', 'yellow')}</span>
      <div class="mtx-line"><span class="mtx-screen" data-mtx-width="${output.n}" role="button" tabindex="0" title="${escapeMarkup(`${output.channels} channels: click to pick`)}">${dotName(`${output.channels} CH`, SCREEN_CHARACTERS, '', live ? 'green' : 'red')}</span>${bar(`o${output.n}`)}</div>
    </div>`;
  }).join('');
  return `<section class="wbs-mod mtx-mod mtx-io${idle()}" aria-label="M826 outputs ${from}-${from + 3}">${top}${lines}
    <div class="wbs-mod-does">OUT ${from}-${from + 3}</div></section>`;
}

/** Gives an Elma knob for `kind` (level | delay). Why: LEVEL and DELAY of the selected crosspoint. */
const knob = (kind: 'level' | 'delay', value: number, lowest: number, highest: number, step: number, label: string): string =>
  `<div class="mtx-knob"><div class="wr-pan" style="--rot:${knobAngle(value, lowest, highest)}deg">${ELMA_GAIN}
    <input type="range" class="wr-mix-pan" data-mtx-knob="${kind}" min="${lowest}" max="${highest}" step="${step}" value="${value}" aria-label="${label}" title="${label} (double-click: ${kind === 'level' ? '0 dB' : '0 ms'})"${matrix.online ? '' : ' disabled'}></div>
    <span class="mtx-lbl">${label}</span></div>`;

/** Gives the MATRIX module (four units): the grid and the selected crosspoint. */
function gridHtml(selected: [number, number]): string {
  const [selectedInput, selectedOutput] = selected;
  const head = `<span></span>${Array.from({ length: OUTPUTS }, (_, output) => `<span class="mtx-silk${output + 1 === selectedOutput ? ' on' : ''}">${output + 1}</span>`).join('')}`;
  const rows = Array.from({ length: INPUTS }, (_, input) => `<span class="mtx-silk${input + 1 === selectedInput ? ' on' : ''}">${input + 1}</span>${Array.from({ length: OUTPUTS }, (_, output) => {
    const crosspoint = matrix.state.xp[input]![output]!;
    const on = isIn(input + 1, output + 1);
    const leftOut = returnOf(output + 1)?.leaves_out.find((left) => left.n === input + 1)?.why;
    const title = `IN ${input + 1} › OUT ${output + 1}: ${on ? 'ON' : leftOut ?? 'off'}, ${levelText(crosspoint.db)}${crosspoint.ms > 0 ? `, ${crosspoint.ms.toFixed(1)} ms` : ''}`;
    return `<button type="button" class="mtx-xp${on ? ' lit' : ''}${leftOut ? ' left-out' : ''}${input + 1 === selectedInput && output + 1 === selectedOutput ? ' sel' : ''}${crosspoint.ms > 0 ? ' late' : ''}" data-mtx-xp="${input + 1},${output + 1}" aria-pressed="${on}" title="${escapeMarkup(title)}"></button>`;
  }).join('')}`).join('');
  const crosspoint = matrix.state.xp[selectedInput - 1]![selectedOutput - 1]!;
  return `<section class="wbs-mod mtx-mod mtx-grid-mod${idle()}" data-rack-units="4" style="--rack-units:4" aria-label="M826 Matrix Mixer">${top}
    <div class="mtx-grid" role="grid" aria-label="crosspoints, inputs down, outputs across">${head}${rows}</div>
    <div class="mtx-sel">
      <div class="wbs-mod-grp" data-title="CROSSPOINT">${dotName(`${selectedInput}>${selectedOutput}`, SCREEN_CHARACTERS, '', crosspoint.on ? 'green' : 'red')}
        <button type="button" class="wbs-key${crosspoint.on ? ' active' : ''}" data-mtx-on aria-pressed="${crosspoint.on}" title="ON: the input in the output">ON</button></div>
      <div class="wbs-mod-grp" data-title="LEVEL"><span class="mtx-screen" data-mtx-type="level" role="button" tabindex="0" title="click to type the level, dB">${dotName(levelText(crosspoint.db), SCREEN_CHARACTERS)}</span>${knob('level', crosspoint.db, OFF_DECIBELS, TOP_DECIBELS, 0.5, 'LEVEL')}</div>
      <div class="wbs-mod-grp" data-title="DELAY"><span class="mtx-screen" data-mtx-type="delay" role="button" tabindex="0" title="click to type the delay, ms">${dotName(`${crosspoint.ms.toFixed(1)} MS`, SCREEN_CHARACTERS)}</span>${knob('delay', crosspoint.ms, 0, LONGEST_DELAY_MILLISECONDS, 0.5, 'DELAY')}</div>
      <div class="wbs-mod-grp mtx-presets" data-title="PRESET">
        <button type="button" class="wbs-key" data-mtx-preset="mixminus" title="MIX-MINUS: output n is the return of input n; it follows the routes and keeps your levels">MIX-MINUS</button>
        <button type="button" class="wbs-key" data-mtx-preset="diagonal" title="1:1: each output gets its own input">1:1</button>
        <button type="button" class="wbs-key" data-mtx-preset="clear" title="CLEAR: every crosspoint off">CLEAR</button>
      </div>
    </div>
    <div class="mtx-error${matrix.state.error ? '' : ' mtx-no-error'}" title="${escapeMarkup(matrix.state.error)}">${dotName(matrix.state.error.toUpperCase(), 24, '', 'red')}</div>
    <div class="wbs-mod-does">MATRIX MIXER</div></section>`;
}

/** Gives the RETURN module of output `output`, with GROUP of input `input`. Nothing without a Tap, and on a Tap with no returns. */
function returnHtml([input, output]: [number, number]): string {
  if (!matrix.state.returns) return '';
  const paired = returnOf(output);
  const group = matrix.state.groups?.[input - 1] ?? 0;
  const heard = paired?.hears.map((source) => `<li><span>${escapeMarkup(`${source.n} ${source.label}`)}</span><span>${escapeMarkup(levelText(source.db))}</span></li>`).join('') ?? '';
  return `<section class="wbs-mod mtx-mod mtx-return${idle()}" aria-label="M826 return of output ${output}">${top}
    <div class="wbs-mod-grp" data-title="OUT ${output} OWN"><span class="mtx-screen" data-mtx-own="${output}" role="button" tabindex="0" title="the input of the listener of this return: click to pick">${dotName(paired ? `IN ${paired.own}` : 'NO', SCREEN_CHARACTERS, '', paired ? 'green' : 'red')}</span>
      <span class="mtx-missing${paired?.missing ? ' lit' : ''}" role="status">${paired?.missing ? 'INPUT MISSING' : ''}</span></div>
    <div class="wbs-mod-grp mtx-hears" data-title="HEARS"><ul aria-label="what the return hears">${paired ? heard || '<li>NOTHING: SILENCE</li>' : '<li>NOT A RETURN</li>'}</ul></div>
    <div class="wbs-mod-grp" data-title="IN ${input} GROUP"><span class="mtx-screen" data-mtx-group="${input}" role="button" tabindex="0" title="a return leaves out the inputs of its own input's group: click to pick">${dotName(group ? `GROUP ${group}` : 'NONE', SCREEN_CHARACTERS)}</span></div>
    <div class="wbs-mod-does">MIX-MINUS</div></section>`;
}

/** The input range element of a knob under an event, if any. Why: the input, change and double-click handlers. */
const knobOf = (event: Event): HTMLInputElement | null => (event.target as HTMLElement).closest<HTMLInputElement>('input[data-mtx-knob]');

/** The MATRIX rack view. Why: the XTM (Ward-Beck XTM console) mounts one view for each rack. */
export class MatrixView {
  /** The selected crosspoint, [in, out] from 1. */
  private selected: [number, number] = [1, 1];
  /** True while a knob is held: the rack is not drawn again. */
  private held = false;
  /** The time of the last POST of each knob, milliseconds. */
  private last = new Map<string, number>();

  constructor(private element: HTMLElement) {}

  /** Connects the view to the state and sets the handlers. Why: the XTM calls it once. */
  build(): this {
    matrix.onChange(() => this.render());
    racks.onChange(() => this.render()); // a flow that goes or returns: GONE, or its name again
    matrix.onLevels(() => this.levels());
    matrix.watch(this.element);
    racks.watch(this.element); // The input lists need the MXL flows.
    this.render();
    this.element.addEventListener('click', (event) => this.click(event));
    this.element.addEventListener('keydown', (event) => { if ((event.key === 'Enter' || event.key === ' ') && (event.target as HTMLElement).matches('[role="button"]')) this.click(event); });
    this.element.addEventListener('input', (event) => { const range = knobOf(event); if (range) this.knob(range, false); });
    this.element.addEventListener('change', (event) => { const range = knobOf(event); if (range) this.knob(range, true); });
    this.element.addEventListener('dblclick', (event) => { const range = knobOf(event); if (range) { range.value = '0'; this.knob(range, true); } });
    this.element.addEventListener('pointerdown', (event) => { if ((event.target as HTMLElement).closest('input[data-mtx-knob]')) this.held = true; });
    for (const eventName of ['pointerup', 'pointercancel'] as const) window.addEventListener(eventName, () => { if (this.held) { this.held = false; this.render(); } });
    return this;
  }

  /** Draws the rack again, except while a knob is held or a list or keyboard is open. Why: either would close. */
  private render(): void {
    if (this.held || document.querySelector('.dm-menu, .dm-kbd')) return;
    this.element.innerHTML = `<div class="wbs-bay ir-bay mtx-bay">${inputsHtml(1)}${inputsHtml(9)}${gridHtml(this.selected)}${returnHtml(this.selected)}${[1, 5, 9, 13].map(outputsHtml).join('')}</div>`;
    this.levels();
  }

  /** Moves the level bars (−60 … 0 decibels full scale). Why: they change every poll; a paint is cheaper than a drawing. */
  private levels(): void {
    const put = (key: string, decibels: number) => this.element.querySelector<HTMLElement>(`[data-mtx-bar="${key}"]`)?.style.setProperty('--lvl', (matrix.online ? Math.max(0, Math.min(1, (decibels + 60) / 60)) : 0).toFixed(3));
    matrix.state.inputs.forEach((input) => put(`i${input.n}`, input.flow ? input.dbfs : -120));
    matrix.state.outputs.forEach((output) => put(`o${output.n}`, output.dbfs));
  }

  /** Sends a change of the selected crosspoint. Why: the keys, the knobs and the typed values all set it. */
  private setSelected(change: Partial<Crosspoint>): void {
    matrix.set({ xp: this.selected, ...change } as MatrixPost);
  }

  /** Turns a knob at once and sends its value about 15 times a second (always on release). Why: no POST per pixel. */
  private knob(range: HTMLInputElement, done: boolean): void {
    const kind = range.dataset.mtxKnob as 'level' | 'delay', value = +range.value;
    range.closest<HTMLElement>('.wr-pan')?.style.setProperty('--rot', `${kind === 'level' ? knobAngle(value, OFF_DECIBELS, TOP_DECIBELS) : knobAngle(value, 0, LONGEST_DELAY_MILLISECONDS)}deg`);
    const now = performance.now();
    if (!done && now - (this.last.get(kind) ?? 0) < 66) return;
    this.last.set(kind, now);
    this.setSelected(kind === 'level' ? { db: value } : { ms: value });
    if (done) this.render();
  }

  /** Opens a dot menu from `anchor`, or closes it when it is open from there. */
  private menu(event: Event, anchor: HTMLElement, choices: DotChoice[], now: string, pick: (value: string) => void, label: string): void {
    event.preventDefault();
    if (dotMenuOpenFrom(anchor)) { closeDotMenu(); return; }
    openDotMenu(anchor, choices, now, pick, undefined, label);
  }

  /** Handles a click (or Enter / Space). Why: one listener serves the whole rack, after each drawing. */
  private click(event: Event): void {
    if (!matrix.online) return;
    const target = event.target as HTMLElement;
    const at = (selector: string) => target.closest<HTMLElement>(selector);
    const crosspointKey = at('[data-mtx-xp]');
    if (crosspointKey) {
      const [input, output] = crosspointKey.dataset.mtxXp!.split(',').map(Number) as [number, number];
      this.selected = [input, output];
      const paired = returnOf(output);
      if (!paired) matrix.set({ xp: [input, output], on: !matrix.state.xp[input - 1]![output - 1]!.on });
      else if (input !== paired.own) matrix.set({ return: output, excluded: toggledExcluded(output, input) });
      this.render();
      return;
    }
    const crosspoint = matrix.state.xp[this.selected[0] - 1]![this.selected[1] - 1]!;
    if (at('[data-mtx-on]')) { this.setSelected({ on: !crosspoint.on }); this.render(); return; }
    const presetKey = at('[data-mtx-preset]');
    if (presetKey) { matrix.set({ preset: presetKey.dataset.mtxPreset as 'mixminus' }); return; }
    const typeScreen = at('[data-mtx-type]');
    if (typeScreen) {
      const isLevel = typeScreen.dataset.mtxType === 'level';
      openDotKeyboard({ title: `${this.selected[0]}>${this.selected[1]} ${isLevel ? 'LEVEL DB (OFF = -80)' : 'DELAY MS (0 … 1000)'}`, value: isLevel ? String(crosspoint.db) : String(crosspoint.ms), maximum: 7, done: (typed) => {
        const number = typed.trim() === 'OFF' ? OFF_DECIBELS : parseFloat(typed);
        if (!Number.isFinite(number)) return;
        this.setSelected(isLevel ? { db: Math.max(OFF_DECIBELS, Math.min(TOP_DECIBELS, number)) } : { ms: Math.max(0, Math.min(LONGEST_DELAY_MILLISECONDS, number)) });
        this.render();
      } });
      return;
    }
    const ownScreen = at('[data-mtx-own]');
    if (ownScreen) {
      const output = +ownScreen.dataset.mtxOwn!;
      const choices: DotChoice[] = [{ value: '0', label: 'NOT A RETURN' }, ...matrix.state.inputs.map((input) => ({ value: String(input.n), label: `IN ${input.n} ${input.label || input.flow}` }))];
      this.menu(event, ownScreen, choices, String(returnOf(output)?.own ?? 0), (own) => matrix.set({ return: output, own: +own }), `OUT ${output} return`);
      return;
    }
    const groupScreen = at('[data-mtx-group]');
    if (groupScreen) {
      const input = +groupScreen.dataset.mtxGroup!;
      this.menu(event, groupScreen, GROUP_NUMBERS.map((group) => ({ value: String(group), label: group ? `GROUP ${group}` : 'NONE' })), String(matrix.state.groups?.[input - 1] ?? 0), (group) => matrix.set({ group: [input, +group] }), `IN ${input} group`);
      return;
    }
    const inputScreen = at('[data-mtx-in]');
    if (inputScreen) {
      const input = +inputScreen.dataset.mtxIn!;
      // No output of the matrix in its own input list: that would be a loop.
      const choices: DotChoice[] = [{ value: '', label: `IN ${input} NONE` }, ...racks.flows
        .filter((flow) => !flow.id.startsWith('wbs-matrix-out') && flow.rate === 48000)
        .map((flow) => ({ value: flow.id, label: `${flow.label || flow.id} (${flow.channels})`, title: flow.id }))];
      // the list has only 48 kHz flows: a pick that it hides stays in it, and is GONE only when the Tap has it no more
      const now = matrix.state.inputs[input - 1]!;
      this.menu(event, inputScreen, heldPick('matrix-mixer', choices, now.flow, now.label), now.flow, (flow) => matrix.set({ in: input, flow }), `IN ${input} input`);
      return;
    }
    const nameScreen = at('[data-mtx-name]');
    if (nameScreen) {
      const output = +nameScreen.dataset.mtxName!;
      openDotKeyboard({ title: `M826 OUT ${output} NAME`, value: matrix.state.outputs[output - 1]!.name, maximum: SCREEN_CHARACTERS, done: (typed) => matrix.set({ out: output, name: typed.trim() || `OUT ${output}` }) });
      return;
    }
    const widthScreen = at('[data-mtx-width]');
    if (widthScreen) {
      const output = +widthScreen.dataset.mtxWidth!;
      this.menu(event, widthScreen, WIDTHS.map((width) => ({ value: String(width), label: `${width} CH` })), String(matrix.state.outputs[output - 1]!.channels), (width) => matrix.set({ out: output, channels: +width }), `OUT ${output} width`);
    }
  }
}
