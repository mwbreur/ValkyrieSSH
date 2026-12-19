// Completion detection for detached external editors (#250). When the editor was
// handed to a terminal emulator, its launcher exit says nothing about whether the
// edit finished; the temp file's disappearance is the only completion signal that
// survives a detached launch. The decision lives here, pure, so SftpView only
// wires the stat-polling loop and the existing confirmation flow.

/** One sample of the editor temp file — structurally identical to the generated
 *  `ExternalEditTempStatDto`, so this module stays dependency-free. */
export interface EditorTempStat {
  exists: boolean;
  sizeBytes: number;
  modifiedMs: number;
}

/** What one stat sample means for a detached edit session. */
export type PollDecision = 'keep-polling' | 'editor-closed';

/** Cadence of the temp-file stat while an editor is detached. Cheap enough to
 *  run indefinitely; the loop stops when the component unmounts or the file goes. */
export const POLL_INTERVAL_MS = 1_500;

/** Editors that unlink-then-recreate on save can blink the temp path out
 *  mid-write. A disappearance seen before we ever observed the file therefore
 *  only counts as "closed" once this grace window has passed, so a fast write
 *  is never mistaken for a closed editor. */
export const UNOBSERVED_GRACE_MS = 10_000;

/** Pure decision for one stat sample of an external-edit temp file (#250).
 *
 * - `sample === null` (transient IPC failure): keep polling — an error must not
 *   end the watch and raise a completion dialog over a still-open editor.
 * - Still exists: editing continues.
 * - Gone after being observed at least once: the editor closed; offer apply/discard.
 * - Gone without ever being observed inside the grace window: keep polling.
 *
 * `elapsedMs` is how long this poll session has been running; callers pass
 * `Date.now() - startedAt`. */
export function decidePoll(
  sample: EditorTempStat | null,
  everObserved: boolean,
  elapsedMs: number
): PollDecision {
  if (sample === null || sample.exists) return 'keep-polling';
  if (everObserved || elapsedMs >= UNOBSERVED_GRACE_MS) return 'editor-closed';
  return 'keep-polling';
}
