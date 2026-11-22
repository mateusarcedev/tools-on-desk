import { MotionComposition } from '../types/creative';

const r3 = (value: number) => Math.round(value * 1000) / 1000;

/**
 * Changes the total duration and rescales every scene and layer timing proportionally, then clamps
 * after rounding so the Scene Graph stays valid: a scene never outlasts the composition, a layer
 * never outlasts its scene and an animation never outlasts its layer. Without this a shorter total
 * duration made the engine reject the project (`... ultrapassa a duração da cena`).
 */
export function rescaleCompositionDuration(
  composition: MotionComposition,
  newDuration: number,
): MotionComposition {
  const old = composition.duration_sec;
  if (!Number.isFinite(newDuration) || newDuration <= 0 || !Number.isFinite(old) || old <= 0) {
    return { ...composition, duration_sec: newDuration };
  }
  const factor = newDuration / old;
  const scale = (value: number) => r3(value * factor);
  return {
    ...composition,
    duration_sec: newDuration,
    scenes: composition.scenes.map((scene) => {
      const sceneStart = Math.min(scale(scene.start_time), Math.max(0, newDuration - 0.001));
      const sceneDuration = Math.max(0.001, Math.min(scale(scene.duration_sec), r3(newDuration - sceneStart)));
      return {
        ...scene,
        start_time: sceneStart,
        duration_sec: sceneDuration,
        layers: scene.layers.map((layer) => {
          const start = Math.min(scale(layer.start_time), Math.max(0, r3(sceneDuration - 0.001)));
          const duration = Math.max(0.001, Math.min(scale(layer.duration_sec), r3(sceneDuration - start)));
          return {
            ...layer,
            start_time: start,
            duration_sec: duration,
            ...(layer.animation
              ? {
                  animation: {
                    ...layer.animation,
                    delay_sec: Math.min(scale(layer.animation.delay_sec ?? 0), r3(duration - 0.001)),
                    duration_sec: Math.max(
                      0.001,
                      Math.min(scale(layer.animation.duration_sec ?? 0), r3(duration - Math.min(scale(layer.animation.delay_sec ?? 0), duration - 0.001))),
                    ),
                  },
                }
              : {}),
          };
        }),
      };
    }),
  };
}
