/**
 * Normalize both public frame callback contracts used by MOTION 1.1.1:
 * Core calls __onFrame__(state), while explainer-motion documents
 * __onFrame__(frame, totalFrames, fps).
 */
export function normalizeMotionFrameArgs(...args) {
  let state;
  if (args.length === 1 && args[0] && typeof args[0] === 'object' && !Array.isArray(args[0])) {
    state = args[0];
  } else if (args.length === 3) {
    const [frame, totalFrames, fps] = args;
    state = { frame, totalFrames, fps };
  } else {
    throw new TypeError('Expected a MOTION frame state or (frame, totalFrames, fps).');
  }

  const { frame, totalFrames, fps } = state;
  if (!Number.isInteger(frame) || !Number.isInteger(totalFrames) || totalFrames <= 0 ||
      frame < 0 || frame >= totalFrames || !Number.isFinite(fps) || fps <= 0) {
    throw new RangeError('MOTION frame state must contain a valid frame, totalFrames, and fps.');
  }

  const time = state.time ?? frame / fps;
  const progress = state.progress ?? frame / totalFrames;
  if (!Number.isFinite(time) || !Number.isFinite(progress)) {
    throw new RangeError('MOTION frame time and progress must be finite numbers.');
  }

  return {
    frame,
    totalFrames,
    fps,
    time,
    progress,
    seed: state.seed ?? 0,
  };
}

export function motionFrameContractSource() {
  return `window.__normalizeMotionFrameArgs = ${normalizeMotionFrameArgs.toString()};`;
}
