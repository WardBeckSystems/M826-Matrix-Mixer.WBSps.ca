/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The state of the MATRIX rack in the XTM (Ward-Beck XTM console): a copy of GET /api/matrix, and the POSTs that change it.
 *
 * Why a separate file: the face (index.ts) draws the rack; this file talks to the Tap, which mixes (this repository's
 * rust/, the outputs wbs-matrix-out1 … 16).
 *
 * The field names of the reply and of a POST body are the Tap's, on the wire: `xp` a crosspoint, `db` its level in
 * decibels, `ms` its delay in milliseconds, `n` the number of an input or output from 1, `dbfs` its peak in decibels
 * full scale.
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { tapBase } from '../../src/core/tap-base';

/** The Tap's address. Why: the Tap serves /api/matrix on this machine. */
const DAEMON = tapBase();

/** The size of the matrix. Why: it must agree with INPUTS / OUTPUTS in rust/src/matrix.rs. */
export const INPUTS = 16, OUTPUTS = 16;
/** LEVEL, decibels (OFF at the bottom), and DELAY, milliseconds. Why: the knobs use the Tap's ranges. */
export const OFF_DECIBELS = -80, TOP_DECIBELS = 10, LONGEST_DELAY_MILLISECONDS = 1000;

/** One input of GET /api/matrix. */
export interface MatrixInput { n: number; flow: string; label: string; channels: number; dbfs: number }
/** One output of GET /api/matrix. */
export interface MatrixOutput { n: number; flow: string; name: string; channels: number; dbfs: number }
/** One crosspoint. */
export interface Crosspoint { on: boolean; db: number; ms: number }
/** One mix-minus return: the output, its listener's input, what it hears and what it leaves out, with the reason. */
export interface MatrixReturn { out: number; own: number; missing: boolean; hears: { n: number; label: string; db: number }[]; leaves_out: { n: number; why: string }[] }
/** The whole reply. A Tap with no returns gives no `returns`. */
export interface Matrix { inputs: MatrixInput[]; outputs: MatrixOutput[]; xp: Crosspoint[][]; error: string; returns?: MatrixReturn[]; groups?: number[]; excluded?: string[] }
/** A POST body. */
export type MatrixPost =
  | { in: number; flow: string }
  | { out: number; name?: string; channels?: number }
  | { xp: [number, number]; on?: boolean; db?: number; ms?: number }
  | { preset: 'mixminus' | 'diagonal' | 'clear' }
  | { return: number; own: number }
  | { return: number; excluded: string }
  | { group: [number, number] };

/** Gives the rack before the first reply: nothing routed, outputs stereo. Why: the face draws before the Tap answers. */
export const fresh = (): Matrix => ({
  inputs: Array.from({ length: INPUTS }, (_, input) => ({ n: input + 1, flow: '', label: '', channels: 0, dbfs: -120 })),
  outputs: Array.from({ length: OUTPUTS }, (_, output) => ({ n: output + 1, flow: `wbs-matrix-out${output + 1}`, name: `MTX ${output + 1}`, channels: 2, dbfs: -120 })),
  xp: Array.from({ length: INPUTS }, () => Array.from({ length: OUTPUTS }, () => ({ on: false, db: 0, ms: 0 }))),
  error: '',
});

/** The state, its poll and its changes. Why: one client for the rack. */
class MatrixClient {
  state: Matrix = fresh();
  online = false;
  private shape = '';
  private shapeListeners = new Set<() => void>();
  private levelListeners = new Set<() => void>();
  private timer = new ShownTimer(100, () => void this.poll());
  private busy = false;

  /** Calls `listener` when anything but the meters changed. Why: the view draws the rack again only then. */
  onChange(listener: () => void): void { this.shapeListeners.add(listener); }
  /** Calls `listener` after every poll. Why: the meters move each poll. */
  onLevels(listener: () => void): void { this.levelListeners.add(listener); }
  /** Polls only while `element` shows. Why: a hidden view must not load the Tap ("lazy off screen"). */
  watch(element: Element): void { this.timer.watch(element); }

  /** Gets GET /api/matrix. Why: the Tap holds the state; the face shows it. */
  private async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      const reply = (await (await fetch(`${DAEMON}/api/matrix`, { cache: 'no-store' })).json()) as Partial<Matrix>;
      const empty = fresh();
      this.state = { inputs: reply.inputs ?? empty.inputs, outputs: reply.outputs ?? empty.outputs, xp: reply.xp ?? empty.xp, error: reply.error ?? '', returns: reply.returns, groups: reply.groups, excluded: reply.excluded };
      this.online = true;
    } catch {
      if (this.online || !this.shape) { this.online = false; this.state = fresh(); this.shape = 'off'; this.shapeListeners.forEach((listener) => listener()); }
      return;
    } finally {
      this.busy = false;
    }
    const shape = JSON.stringify([this.state.inputs.map((input) => [input.flow, input.label, input.channels]), this.state.outputs.map((output) => [output.name, output.channels]), this.state.xp, this.state.error, this.state.returns, this.state.groups]);
    if (shape !== this.shape) { this.shape = shape; this.shapeListeners.forEach((listener) => listener()); }
    this.levelListeners.forEach((listener) => listener());
  }

  /** Sends a change and shows it at once. Why: the face must not wait for the next poll. */
  set(body: MatrixPost): void {
    if (!this.online) return;
    if ('xp' in body) {
      const { xp: [input, output], ...change } = body;
      Object.assign(this.state.xp[input - 1]![output - 1]!, change);
    }
    void fetch(`${DAEMON}/api/matrix`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }).catch(() => {});
  }
}

/** The one client of the MATRIX rack. */
export const matrix = new MatrixClient();
