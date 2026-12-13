/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The state of the MATRIX rack in the XTM: a copy of GET /api/matrix, and the POSTs that change it.
 *
 * Why a separate file: the face (index.ts) draws the rack; this file talks to the Tap, which mixes (this repo's
 * rust/, the outputs wbs-matrix-out1 … 16).
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { tapBase } from '../../src/core/tap-base';

/** The Tap's address. Why: the Tap serves /api/matrix on this machine. */
const DAEMON = tapBase();

/** The size of the matrix. Why: it must agree with INS / OUTS in rust/src/matrix.rs. */
export const INS = 16, OUTS = 16;
/** LEVEL, dB (OFF at the bottom), and DELAY, ms. Why: the knobs use the Tap's ranges. */
export const OFF_DB = -80, MAX_DB = 10, MAX_MS = 1000;

/** One input of GET /api/matrix. */
export interface MtxIn { n: number; flow: string; label: string; channels: number; dbfs: number }
/** One output of GET /api/matrix. */
export interface MtxOut { n: number; flow: string; name: string; channels: number; dbfs: number }
/** One crosspoint. */
export interface Xp { on: boolean; db: number; ms: number }
/** The whole reply. */
export interface Matrix { inputs: MtxIn[]; outputs: MtxOut[]; xp: Xp[][]; error: string }
/** A POST body. */
export type MatrixPost =
  | { in: number; flow: string }
  | { out: number; name?: string; channels?: number }
  | { xp: [number, number]; on?: boolean; db?: number; ms?: number }
  | { preset: 'mixminus' | 'diagonal' | 'clear' };

/** Gives the rack before the first reply: nothing routed, outputs stereo. Why: the face draws before the Tap answers. */
export const fresh = (): Matrix => ({
  inputs: Array.from({ length: INS }, (_, i) => ({ n: i + 1, flow: '', label: '', channels: 0, dbfs: -120 })),
  outputs: Array.from({ length: OUTS }, (_, o) => ({ n: o + 1, flow: `wbs-matrix-out${o + 1}`, name: `MTX ${o + 1}`, channels: 2, dbfs: -120 })),
  xp: Array.from({ length: INS }, () => Array.from({ length: OUTS }, () => ({ on: false, db: 0, ms: 0 }))),
  error: '',
});

/** The state, its poll and its changes. Why: one client for the rack. */
class MatrixClient {
  m: Matrix = fresh();
  online = false;
  private shape = '';
  private shapeCbs = new Set<() => void>();
  private levelCbs = new Set<() => void>();
  private timer = new ShownTimer(100, () => void this.poll());
  private busy = false;

  /** Calls `cb` when anything but the meters changed. Why: the view draws the rack again only then. */
  onChange(cb: () => void): void { this.shapeCbs.add(cb); }
  /** Calls `cb` after every poll. Why: the meters move each poll. */
  onLevels(cb: () => void): void { this.levelCbs.add(cb); }
  /** Polls only while `el` shows. Why: a hidden view must not load the Tap ("lazy off screen"). */
  watch(el: Element): void { this.timer.watch(el); }

  /** Gets GET /api/matrix. Why: the Tap holds the state; the face shows it. */
  private async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      const d = (await (await fetch(`${DAEMON}/api/matrix`, { cache: 'no-store' })).json()) as Partial<Matrix>;
      const f = fresh();
      this.m = { inputs: d.inputs ?? f.inputs, outputs: d.outputs ?? f.outputs, xp: d.xp ?? f.xp, error: d.error ?? '' };
      this.online = true;
    } catch {
      if (this.online || !this.shape) { this.online = false; this.m = fresh(); this.shape = 'off'; this.shapeCbs.forEach((cb) => cb()); }
      return;
    } finally {
      this.busy = false;
    }
    const shape = JSON.stringify([this.m.inputs.map((i) => [i.flow, i.label, i.channels]), this.m.outputs.map((o) => [o.name, o.channels]), this.m.xp, this.m.error]);
    if (shape !== this.shape) { this.shape = shape; this.shapeCbs.forEach((cb) => cb()); }
    this.levelCbs.forEach((cb) => cb());
  }

  /** Sends a change and shows it at once. Why: the face must not wait for the next poll. */
  set(body: MatrixPost): void {
    if (!this.online) return;
    if ('xp' in body) {
      const { xp: [i, o], ...change } = body;
      Object.assign(this.m.xp[i - 1]![o - 1]!, change);
    }
    void fetch(`${DAEMON}/api/matrix`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }).catch(() => {});
  }
}

/** The one client of the MATRIX rack. */
export const matrix = new MatrixClient();
