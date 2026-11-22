import type { AuthoredPackage, CriticIssue, MotionComposition } from '../types/creative';

const r3 = (n: number) => Math.round(n * 1000) / 1000;

/**
 * Applies one critic repair to a Scene Graph composition. Same rules as `applyRepair` in
 * scripts/motion_critic.mjs (kept in sync by tests on both sides); pure: input untouched.
 */
export function applyCriticRepair(composition: MotionComposition, issue: CriticIssue): MotionComposition {
  const r = issue.repair;
  if (!r) return composition;
  const map = (fn: (l: MotionComposition['scenes'][number]['layers'][number]) => MotionComposition['scenes'][number]['layers'][number]) => ({
    ...composition,
    scenes: composition.scenes.map((s) => ({ ...s, layers: s.layers.map(fn) })),
  });
  switch (r.kind) {
    case 'anchor_center_to_corner': {
      const ids = new Set(r.layers ?? []);
      return map((l) => {
        if (!ids.has(l.id)) return l;
        const dx = l.width / 2, dy = l.height / 2;
        const tracks = (l.tracks ?? []).map((t) => (t.property === 'x' || t.property === 'y'
          ? { ...t, keyframes: t.keyframes.map((k) => ({ ...k, value: r3(k.value - (t.property === 'x' ? dx : dy)) })) }
          : t));
        return { ...l, x: r3(l.x - dx), y: r3(l.y - dy), tracks };
      });
    }
    case 'shape_kind_from_content':
      return map((l) => (l.id === issue.layer_id ? { ...l, content: '', component_data: { ...(l.component_data ?? {}), shape: r.shape } } : l));
    case 'move_into_safe_area':
      return map((l) => (l.id === issue.layer_id ? { ...l, x: r.x ?? l.x, y: r.y ?? l.y, width: r.width ?? l.width } : l));
    case 'set_color':
      return map((l) => (l.id === issue.layer_id ? { ...l, color: r.color ?? l.color } : l));
    case 'widen_text_box':
      return map((l) => (l.id === issue.layer_id ? { ...l, x: r.x ?? l.x, width: r.width ?? l.width } : l));
    default:
      return composition;
  }
}

/** Dimensions/duration carrier for an authored package (no layers: the package is the page). */
export function authoredStubComposition(pkg: AuthoredPackage): MotionComposition {
  return {
    id: `authored-${(pkg.title || 'composicao').toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 40) || 'composicao'}`,
    title: pkg.title,
    width: pkg.width,
    height: pkg.height,
    fps: pkg.fps,
    duration_sec: pkg.duration_sec,
    background_color: pkg.background,
    scenes: [{ id: 'authored', title: 'Composição autoral', start_time: 0, duration_sec: pkg.duration_sec, layers: [] }],
  };
}

/** Approved asset ids referenced by a package (`asset:ID`). */
export function authoredAssetIds(pkg: AuthoredPackage): string[] {
  const ids = new Set<string>();
  for (const text of [pkg.markup, pkg.styles, pkg.script]) for (const m of String(text ?? '').matchAll(/asset:([A-Za-z0-9_-]{1,64})/g)) ids.add(m[1]);
  return [...ids];
}
