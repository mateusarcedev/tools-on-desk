import test from 'node:test';
import assert from 'node:assert/strict';
import { motionFrameContractSource, normalizeMotionFrameArgs } from '../scripts/motion_frame_contract.mjs';

test('preserves the MOTION Core 1.1.1 object frame contract', () => {
  assert.deepEqual(
    normalizeMotionFrameArgs({
      frame: 15,
      time: 0.5,
      progress: 0.25,
      fps: 30,
      totalFrames: 60,
      seed: 73,
    }),
    { frame: 15, totalFrames: 60, fps: 30, time: 0.5, progress: 0.25, seed: 73 },
  );
});

test('normalizes the explainer-motion positional frame contract', () => {
  assert.deepEqual(normalizeMotionFrameArgs(15, 60, 30), {
    frame: 15,
    totalFrames: 60,
    fps: 30,
    time: 0.5,
    progress: 0.25,
    seed: 0,
  });
});

test('rejects malformed frame contracts instead of rendering an unintended frame', () => {
  for (const args of [
    [],
    [{ frame: -1, totalFrames: 60, fps: 30 }],
    [{ frame: 60, totalFrames: 60, fps: 30 }],
    [{ frame: 1, totalFrames: 0, fps: 30 }],
    [1, 60, Number.NaN],
    [1, 60],
  ]) {
    assert.throws(() => normalizeMotionFrameArgs(...args));
  }
});

test('normalizes repeated requests for the same frame deterministically', () => {
  const first = normalizeMotionFrameArgs(37, 60, 30);
  const second = normalizeMotionFrameArgs(37, 60, 30);
  assert.deepEqual(first, second);
});

test('embeds the same tested normalizer into browser compositions', () => {
  const browserWindow = {};
  const result = new Function('window', `${motionFrameContractSource()}; return window.__normalizeMotionFrameArgs(15, 60, 30);`)(browserWindow);
  assert.deepEqual(result, { frame: 15, totalFrames: 60, fps: 30, time: 0.5, progress: 0.25, seed: 0 });
});
