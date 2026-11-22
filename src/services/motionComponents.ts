/**
 * Component vocabularies of the Motion Studio.
 *
 * - MOTION Core 1.1.1 catalog (kebab-case): the source of truth for new projects. Their preview is
 *   the real exporter page (see `MotionPlayer`), never reimplemented on the canvas.
 * - Legacy canvas ids (lowercase): kept so old projects keep opening; drawn by the canvas renderer.
 *
 * Mirrors `MOTION_CORE_COMPONENT_IDS` / `LEGACY_COMPONENT_IDS` in
 * `src-tauri/src/engines/motion_director.rs` (a test keeps both in sync).
 */
export const MOTION_CORE_COMPONENT_IDS = [
  'animated-counter',
  'animated-ranking',
  'comparison-panel',
  'timeline-sequence',
  'progress-gauge',
  'kinetic-text-reveal',
  'image-reveal',
  'data-callout',
] as const;

export const LEGACY_COMPONENT_IDS = [
  'animatedgrid',
  'animatedarray',
  'animatedchart',
  'progresscounter',
  'animatedbar',
  'diagramnode',
  'animatedconnector',
  'featurecard',
  'screenshotshowcase',
  'logoreveal',
  'shapereveal',
  'comparisonchart',
] as const;

/** Legacy ids the canvas can draw (the 12 above plus the canvas-only `animatedtext`). */
export const CANVAS_LEGACY_COMPONENT_IDS: ReadonlySet<string> = new Set<string>([
  ...LEGACY_COMPONENT_IDS,
  'animatedtext',
]);

export type ComponentKind = 'none' | 'core' | 'legacy' | 'unknown';

/** Classifies an explicit `component_type` without ever rewriting it. */
export function classifyComponentType(componentType?: string | null): ComponentKind {
  const id = (componentType ?? '').trim();
  if (!id) return 'none';
  if ((MOTION_CORE_COMPONENT_IDS as readonly string[]).includes(id)) return 'core';
  if (CANVAS_LEGACY_COMPONENT_IDS.has(id.toLowerCase())) return 'legacy';
  return 'unknown';
}

export function compositionUsesCoreComponents(
  composition: { scenes: { layers: { component_type?: string | null }[] }[] },
): boolean {
  return composition.scenes.some((scene) =>
    scene.layers.some((layer) => classifyComponentType(layer.component_type) === 'core'),
  );
}
