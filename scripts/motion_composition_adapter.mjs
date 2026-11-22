import { createHash } from 'node:crypto';
import { readFile, realpath, stat } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { motionFrameContractSource } from './motion_frame_contract.mjs';

const LAYER_TYPES = new Set(['text', 'shape', 'badge', 'circle', 'gradient', 'image', 'screenshot', 'svg', 'chart', 'icon', 'component']);
const IMAGE_EXTENSIONS = new Map([
  ['.png', 'image/png'], ['.jpg', 'image/jpeg'], ['.jpeg', 'image/jpeg'],
  ['.webp', 'image/webp'], ['.avif', 'image/avif'], ['.svg', 'image/svg+xml'],
]);
const EASING_MAP = {
  linear: 'linear', ease_in: 'inOutCubic', ease_out: 'outCubic', ease_in_out: 'inOutCubic',
  spring: 'spring', bounce: 'outBack',
};

export class MotionCompositionAdapterError extends Error {
  constructor(code, message, details) {
    super(message);
    this.name = 'MotionCompositionAdapterError';
    this.code = code;
    this.details = details;
  }
}

const fail = (code, message, details) => { throw new MotionCompositionAdapterError(code, message, details); };
const escText = (value) => String(value ?? '').replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c]));
const escAttr = (value) => escText(value).replace(/["']/g, (c) => c === '"' ? '&quot;' : '&#39;');
const finite = (value, fallback, field, { min = -1000000, max = 1000000 } = {}) => {
  const n = value === undefined || value === null ? fallback : Number(value);
  if (!Number.isFinite(n) || n < min || n > max) fail('INVALID_COMPOSITION', `${field} precisa ser um número entre ${min} e ${max}.`);
  return n;
};
const safeColor = (value, fallback = '#F3F4F6', field = 'cor') => {
  const color = value || fallback;
  if (typeof color !== 'string' || !(/^(#[\da-f]{3}|#[\da-f]{6}|#[\da-f]{8}|transparent|white|black|currentColor)$/i.test(color))) {
    fail('INVALID_COMPOSITION', `${field} não é uma cor segura: ${String(value)}.`);
  }
  return color;
};
const safeId = (value, fallback) => {
  const id = String(value ?? fallback);
  if (!/^[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}$/.test(id)) fail('INVALID_COMPOSITION', `ID inválido no Scene Graph: ${id}.`);
  return id;
};
const xmlTag = (name, attrs, body = '') => `<${name}${Object.entries(attrs).filter(([, value]) => value !== undefined && value !== null).map(([key, value]) => ` ${key}="${escAttr(value)}"`).join('')}>${body}</${name}>`;

async function loadCore(coreRoot) {
  if (!coreRoot) fail('MOTION_CORE_REQUIRED', 'Informe o diretório gerenciado do @technomanceer/motion-core 1.1.1.');
  const entry = path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core/index.js');
  let packageJson;
  try {
    packageJson = JSON.parse(await readFile(path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core/package.json'), 'utf8'));
  } catch (error) {
    fail('MOTION_CORE_REQUIRED', `Não foi possível abrir o MOTION Core gerenciado: ${error.message}`);
  }
  if (packageJson.name !== '@technomanceer/motion-core' || packageJson.version !== '1.1.1') {
    fail('MOTION_CORE_VERSION', `O adaptador requer @technomanceer/motion-core@1.1.1; encontrou ${packageJson.name}@${packageJson.version}.`);
  }
  try { return await import(pathToFileURL(entry).href); }
  catch (error) { fail('MOTION_CORE_REQUIRED', `Falha ao carregar o contrato público do MOTION Core: ${error.message}`); }
}

function normalizeComposition(input) {
  if (!input || typeof input !== 'object' || !Array.isArray(input.scenes) || input.scenes.length === 0) {
    fail('INVALID_COMPOSITION', 'A composição precisa conter ao menos uma cena editável.');
  }
  const width = finite(input.width, 1080, 'largura', { min: 1, max: 7680 });
  const height = finite(input.height, 1920, 'altura', { min: 1, max: 7680 });
  const fps = finite(input.fps, 30, 'fps', { min: 1, max: 120 });
  const duration = finite(input.duration_sec, 8, 'duração', { min: 0.1, max: 300 });
  if (![width, height, fps].every(Number.isInteger)) fail('INVALID_COMPOSITION', 'Largura, altura e fps precisam ser inteiros.');
  const compositionId = safeId(input.id, 'composition');
  const scenes = input.scenes.map((scene, sceneIndex) => {
    const id = safeId(scene?.id, `scene-${sceneIndex + 1}`);
    const start = finite(scene.start_time, 0, `${id}.start_time`, { min: 0, max: duration });
    const sceneDuration = finite(scene.duration_sec, duration - start, `${id}.duration_sec`, { min: 0.001, max: duration });
    if (start + sceneDuration > duration + 1e-6) fail('INVALID_COMPOSITION', `A cena ${id} ultrapassa a duração da composição.`);
    if (!Array.isArray(scene.layers)) fail('INVALID_COMPOSITION', `A cena ${id} precisa conter uma lista de layers.`);
    const layers = [...scene.layers].map((layer, layerIndex) => {
      const layerId = safeId(layer?.id, `${id}-layer-${layerIndex + 1}`);
      const type = String(layer?.layer_type ?? '').toLowerCase();
      if (!LAYER_TYPES.has(type)) fail('UNSUPPORTED_LAYER', `O adaptador MOTION não suporta o layer type "${type || '(vazio)'}" em ${layerId}.`, { layerId, type });
      const startTime = finite(layer.start_time, 0, `${layerId}.start_time`, { min: 0, max: sceneDuration });
      const layerDuration = finite(layer.duration_sec, sceneDuration - startTime, `${layerId}.duration_sec`, { min: 0.001, max: sceneDuration });
      if (startTime + layerDuration > sceneDuration + 1e-6) fail('INVALID_COMPOSITION', `O layer ${layerId} ultrapassa a duração da cena.`);
      const result = {
        ...layer,
        id: layerId,
        layer_type: type,
        name: String(layer.name ?? layerId),
        content: String(layer.content ?? ''),
        start_time: startTime,
        duration_sec: layerDuration,
        x: finite(layer.x, 0, `${layerId}.x`, { min: -10, max: 10 }) * width,
        y: finite(layer.y, 0, `${layerId}.y`, { min: -10, max: 10 }) * height,
        width: finite(layer.width, 1, `${layerId}.width`, { min: 0.0001, max: 10 }) * width,
        height: finite(layer.height, 1, `${layerId}.height`, { min: 0.0001, max: 10 }) * height,
        opacity: finite(layer.opacity, 1, `${layerId}.opacity`, { min: 0, max: 1 }),
        scale: finite(layer.scale, 1, `${layerId}.scale`, { min: 0.0001, max: 100 }),
        rotation: finite(layer.rotation, 0, `${layerId}.rotation`, { min: -36000, max: 36000 }),
        z_index: finite(layer.z_index, 0, `${layerId}.z_index`, { min: -100000, max: 100000 }),
      };
      if (layer.animation) {
        const effect = String(layer.animation.effect ?? '');
        if (!['fade_in', 'slide_up', 'zoom_in', 'bounce', 'glow', 'wipe', 'pulse', 'typewriter'].includes(effect)) {
          fail('UNSUPPORTED_ANIMATION', `O efeito de animação "${effect}" não tem mapeamento MOTION compatível.`, { layerId, effect });
        }
        if (!Object.hasOwn(EASING_MAP, layer.animation.easing ?? 'linear')) {
          fail('UNSUPPORTED_EASING', `A curva "${layer.animation.easing}" não tem mapeamento MOTION compatível.`, { layerId });
        }
        result.animation = {
          ...layer.animation,
          effect,
          easing: EASING_MAP[layer.animation.easing ?? 'linear'],
          duration_sec: finite(layer.animation.duration_sec, 0.6, `${layerId}.animation.duration_sec`, { min: 0.001, max: layerDuration }),
          delay_sec: finite(layer.animation.delay_sec, 0, `${layerId}.animation.delay_sec`, { min: 0, max: layerDuration }),
        };
      }
      return result;
    }).sort((a, b) => a.z_index - b.z_index);
    return { id, title: String(scene.title ?? id), start_time: start, duration_sec: sceneDuration, layers };
  });
  return {
    id: compositionId,
    title: String(input.title ?? compositionId),
    width, height, fps, duration,
    backgroundColor: safeColor(input.background_color, '#0B0F10', 'background_color'),
    scenes,
  };
}

async function resolveApprovedAsset(layer, options, core, manifest) {
  const id = String(layer.asset_id ?? '');
  const asset = (options.assets ?? []).find((candidate) =>
    (id && String(candidate.id) === id) || (!id && candidate.file_path && layer.content && path.resolve(String(candidate.file_path)) === path.resolve(layer.content)));
  if (!asset || !(options.assetRoot || options.assetRoots?.length)) fail('ASSET_NOT_MAPPED', `O asset ${id || '(sem asset_id)'} do layer ${layer.id} não está mapeado para um arquivo aprovado do projeto.`);
  if (typeof asset.file_path !== 'string' || /^(?:https?:|data:|file:)/i.test(asset.file_path)) fail('UNSAFE_ASSET_PATH', `URL externa ou data URL não é permitida como caminho de asset: ${asset.file_path}.`);
  const roots = [...new Set([...(options.assetRoots ?? []), ...(options.assetRoot ? [options.assetRoot] : [])])];
  const canonicalRoots = (await Promise.all(roots.map((root) => realpath(root).catch(() => null)))).filter(Boolean);
  const sourcePath = path.resolve(asset.file_path);
  const resolvedPath = await realpath(sourcePath).catch(() => null);
  if (!resolvedPath || !canonicalRoots.some((root) => resolvedPath === root || resolvedPath.startsWith(`${root}${path.sep}`))) {
    fail('UNSAFE_ASSET_PATH', `O asset do layer ${layer.id} precisa ser um arquivo real dentro da raiz de assets do projeto.`);
  }
  if (sourcePath !== resolvedPath) fail('UNSAFE_ASSET_PATH', `O asset ${id} usa symlink; o adaptador permite somente arquivos regulares do projeto.`);
  const metadata = await stat(resolvedPath);
  if (!metadata.isFile() || metadata.size <= 0 || metadata.size > 100 * 1024 * 1024) fail('UNSAFE_ASSET_PATH', `O asset ${id} está vazio ou excede o limite de 100 MB.`);
  const extension = path.extname(resolvedPath).toLowerCase();
  const mime = IMAGE_EXTENSIONS.get(extension);
  if (!mime) fail('UNSUPPORTED_ASSET', `Formato de asset não suportado em ${id}: ${extension || '(sem extensão)'}.`);
  let bytes = await readFile(resolvedPath);
  if (mime === 'image/svg+xml') {
    let sanitized;
    try { sanitized = core.assertSafeSvg(bytes.toString('utf8'), { strict: true }); }
    catch (error) { fail('UNSAFE_SVG', `O MOTION Core rejeitou o SVG ${id}: ${error.message}`); }
    bytes = Buffer.from(sanitized, 'utf8');
  }
  const sha256 = createHash('sha256').update(bytes).digest('hex');
  manifest.assets.push({ id, name: String(asset.name ?? path.basename(resolvedPath)), mime_type: mime, bytes: bytes.length, sha256 });
  return `data:${mime};base64,${bytes.toString('base64')}`;
}

// Ids from the pre-MOTION-Core canvas renderer. They are not in the Core catalog, but old projects
// may still carry them on layers that have a native rendering (text, shape, image, chart...).
const LEGACY_COMPONENT_IDS = new Set([
  'animatedgrid', 'animatedarray', 'animatedchart', 'progresscounter', 'animatedbar', 'diagramnode',
  'animatedconnector', 'featurecard', 'screenshotshowcase', 'logoreveal', 'shapereveal', 'comparisonchart',
]);
const NATIVE_LAYER_TYPES = new Set(['text', 'shape', 'badge', 'circle', 'gradient', 'image', 'screenshot', 'svg', 'chart', 'icon']);

// Decides whether a layer goes through the MOTION Core component path.
// - Core catalog id: yes. layer_type "component" or typewriter: yes (validated, errors are structured).
// - Legacy id on a natively renderable layer: no; render natively and record a diagnostic.
// - Any other component_type (unknown id): yes, so componentConfigFor raises UNSUPPORTED_COMPONENT.
function usesCoreComponent(layer, core, manifest) {
  if (layer.layer_type === 'component' || layer.animation?.effect === 'typewriter') return true;
  const id = String(layer.component_type ?? '');
  if (!id) return false;
  if (core.listMotionComponents().some((descriptor) => descriptor.id === id)) return true;
  if (LEGACY_COMPONENT_IDS.has(id.toLowerCase()) && NATIVE_LAYER_TYPES.has(layer.layer_type)) {
    manifest.diagnostics.push({
      layer_id: layer.id,
      code: 'LEGACY_COMPONENT_RENDERED_NATIVELY',
      message: `component_type legado "${id}" não existe no MOTION Core 1.1.1; o layer ${layer.id} foi renderizado como ${layer.layer_type}.`,
    });
    return false;
  }
  return true;
}

function componentConfigFor(layer, composition, core) {
  let component = String(layer.component_type ?? '');
  let componentData = layer.component_data;
  if (layer.animation?.effect === 'typewriter' && layer.layer_type === 'text') {
    component = 'kinetic-text-reveal';
    componentData = { ...(componentData ?? {}), text: layer.content, revealBy: 'word' };
  }
  if (!core.listMotionComponents().some((descriptor) => descriptor.id === component)) {
    fail('UNSUPPORTED_COMPONENT', `O componente "${component || '(vazio)'}" não existe no catálogo público do MOTION Core 1.1.1.`, { layerId: layer.id, component });
  }
  const base = componentData && typeof componentData === 'object' && !Array.isArray(componentData) ? componentData : {};
  return {
    ...base,
    component,
    instanceId: `layer-${layer.id}`.replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64),
    duration: layer.duration_sec,
    fps: composition.fps,
    aspectRatio: `${composition.width}:${composition.height}`,
    transparent: true,
    theme: {
      primary: safeColor(layer.color, '#15F5BA'),
      accent: safeColor(layer.color, '#15F5BA'),
      background: 'transparent',
      surface: safeColor(layer.background_color, '#141A1C'),
      text: safeColor(layer.color, '#F3F4F6'),
      muted: '#94A3B8',
    },
  };
}

function buildText(layer) {
  const size = finite(layer.font_size, 48, `${layer.id}.font_size`, { min: 1, max: 1000 });
  const weight = String(layer.font_weight ?? '700');
  if (!/^(?:[1-9]00|normal|bold)$/.test(weight)) fail('INVALID_COMPOSITION', `Peso da fonte inválido no layer ${layer.id}.`);
  const alignment = ({ left: 'start', center: 'middle', right: 'end' })[layer.text_align ?? 'left'];
  if (!alignment) fail('INVALID_COMPOSITION', `Alinhamento do texto inválido no layer ${layer.id}.`);
  const x = layer.x + (alignment === 'start' ? 0 : alignment === 'middle' ? layer.width / 2 : layer.width);
  const y = layer.y + Math.min(size, layer.height);
  const color = safeColor(layer.color, '#F3F4F6', `${layer.id}.color`);
  return xmlTag('text', {
    x, y, fill: color, 'font-size': size, 'font-family': escAttr(String(layer.font_family ?? 'Geist, sans-serif')),
    'font-weight': weight, 'text-anchor': alignment, 'dominant-baseline': 'hanging',
    'data-motion-text-layer': layer.id,
  }, escText(layer.content));
}

function buildGradient(layer, index) {
  const gradient = layer.gradient;
  if (!gradient || !Array.isArray(gradient.stops) || gradient.stops.length < 2 || gradient.stops.length > 8) {
    fail('INVALID_COMPOSITION', `O layer de gradiente ${layer.id} precisa conter de 2 a 8 paradas.`);
  }
  const gradientId = `gradient-${index}`;
  const type = gradient.type === 'radial' ? 'radialGradient' : 'linearGradient';
  const stops = gradient.stops.map((stop, stopIndex) => {
    const position = finite(stop.position, stopIndex / (gradient.stops.length - 1), `${layer.id}.gradient.stop`, { min: 0, max: 1 });
    return `<stop offset="${position * 100}%" stop-color="${escAttr(safeColor(stop.color, '#15F5BA'))}"/>`;
  }).join('');
  const angle = finite(gradient.angle, 0, `${layer.id}.gradient.angle`, { min: -360, max: 360 });
  const definition = type === 'radialGradient'
    ? `<radialGradient id="${gradientId}">${stops}</radialGradient>`
    : `<linearGradient id="${gradientId}" gradientTransform="rotate(${angle})">${stops}</linearGradient>`;
  return { definition, fill: `url(#${gradientId})` };
}

function buildChart(layer) {
  const values = layer.component_data?.items ?? layer.component_data?.values;
  if (!Array.isArray(values) || values.length < 1 || values.length > 24) fail('INVALID_CHART_DATA', `O chart ${layer.id} precisa conter de 1 a 24 valores em component_data.items ou values.`);
  const normalized = values.map((value, index) => {
    const item = typeof value === 'number' ? { value, label: String(index + 1) } : value;
    if (!item || typeof item !== 'object') fail('INVALID_CHART_DATA', `O valor ${index} do chart ${layer.id} está inválido.`);
    return { value: finite(item.value, NaN, `${layer.id}.value[${index}]`, { min: 0 }), label: String(item.label ?? index + 1) };
  });
  const max = Math.max(1, ...normalized.map((item) => item.value));
  const gap = 8;
  const barWidth = Math.max(1, (layer.width - gap * (normalized.length - 1)) / normalized.length);
  return normalized.map((item, index) => {
    const height = Math.max(2, (layer.height - 28) * item.value / max);
    const x = layer.x + index * (barWidth + gap);
    const y = layer.y + layer.height - height - 22;
    return `<g data-chart-value="${item.value}" data-chart-index="${index}"><rect x="${x}" y="${y}" width="${barWidth}" height="${height}" rx="5" fill="${escAttr(safeColor(layer.color, '#15F5BA'))}"/><text x="${x + barWidth / 2}" y="${layer.y + layer.height - 2}" text-anchor="middle" fill="#F3F4F6" font-size="14">${escText(item.label)}</text></g>`;
  }).join('');
}

async function buildLayerMarkup(layer, index, dataUrl, core, composition, manifest, componentFrames, defs) {
  const cx = layer.x + layer.width / 2;
  const cy = layer.y + layer.height / 2;
  const scale = layer.scale;
  const baseTransform = `translate(${cx} ${cy}) rotate(${layer.rotation}) scale(${scale}) translate(${-cx} ${-cy})`;
  let body = '';

  if (usesCoreComponent(layer, core, manifest)) {
    const config = componentConfigFor(layer, composition, core);
    // image-reveal loads its picture through an <image href>. The page CSP only allows data: URLs
    // and the Core caps `src` at 2048 characters, so the approved asset is injected after the Core
    // validated a short placeholder. Paths and external URLs are never loaded.
    let assetToken = null;
    if (config.component === 'image-reveal') {
      if (!dataUrl) fail('ASSET_NOT_MAPPED', `O componente image-reveal do layer ${layer.id} precisa de um asset aprovado (asset_id); caminhos e URLs externas não são carregados.`, { layerId: layer.id });
      assetToken = `asset:${String(layer.asset_id ?? layer.id).replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64)}`;
      config.src = assetToken;
    }
    let componentHtml;
    try {
      const validated = core.validateComponentConfig(config);
      componentHtml = core.generateComponentHtml(validated);
      if (assetToken) componentHtml = componentHtml.split(assetToken).join(dataUrl);
    } catch (error) {
      fail('INVALID_COMPONENT_CONFIG', `O MOTION Core rejeitou a configuração do layer ${layer.id}: ${error.message}`, { layerId: layer.id });
    }
    const frameIndex = componentFrames.push({ index, layerId: layer.id }) - 1;
    manifest.components.push({ layer_id: layer.id, component: config.component, package: '@technomanceer/motion-core', version: '1.1.1', instance_id: config.instanceId, config });
    const escapedHtml = escAttr(componentHtml);
    body = `<foreignObject x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" data-motion-component="${escAttr(config.component)}"><iframe title="${escAttr(layer.name)}" data-motion-component-frame="${frameIndex}" sandbox="allow-scripts allow-same-origin" srcdoc="${escapedHtml}" style="border:0;width:100%;height:100%"></iframe></foreignObject>`;
  } else if (layer.layer_type === 'text') {
    body = buildText(layer);
  } else if (layer.layer_type === 'shape' || layer.layer_type === 'badge' || layer.layer_type === 'circle' || layer.layer_type === 'gradient') {
    const fill = layer.layer_type === 'gradient' ? buildGradient(layer, index) : null;
    if (fill) defs.push(fill.definition);
    const radius = layer.layer_type === 'circle' ? Math.min(layer.width, layer.height) / 2 : finite(layer.border_radius, 8, `${layer.id}.border_radius`, { min: 0, max: 10000 });
    const shapeColor = safeColor(layer.background_color ?? layer.color, '#15F5BA', `${layer.id}.background_color`);
    const border = finite(layer.border_width, 0, `${layer.id}.border_width`, { min: 0, max: 1000 });
    const rect = layer.layer_type === 'circle'
      ? `<circle cx="${cx}" cy="${cy}" r="${radius}" fill="${fill?.fill ?? shapeColor}" stroke="${escAttr(safeColor(layer.border_color, shapeColor))}" stroke-width="${border}"/>`
      : `<rect x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" rx="${radius}" fill="${fill?.fill ?? shapeColor}" stroke="${escAttr(safeColor(layer.border_color, shapeColor))}" stroke-width="${border}"/>`;
    const label = layer.content && layer.layer_type !== 'gradient'
      ? `<text x="${cx}" y="${cy}" text-anchor="middle" dominant-baseline="central" fill="#0B0F10" font-size="${Math.max(12, layer.height * 0.42)}" font-weight="700">${escText(layer.content)}</text>`
      : '';
    body = `${rect}${label}`;
  } else if (layer.layer_type === 'image' || layer.layer_type === 'screenshot') {
    body = `<image x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" href="${escAttr(dataUrl)}" preserveAspectRatio="xMidYMid slice" data-motion-image="${escAttr(layer.asset_id)}" data-motion-alt="${escAttr(layer.name)}"/>`;
  } else if (layer.layer_type === 'svg') {
    if (dataUrl) {
      body = `<image x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" href="${escAttr(dataUrl)}" preserveAspectRatio="xMidYMid meet" data-motion-image="${escAttr(layer.asset_id ?? layer.id)}"/>`;
    } else {
      let safeSvg;
      try { safeSvg = core.assertSafeSvg(layer.content, { strict: true }); }
      catch (error) { fail('UNSAFE_SVG', `O MOTION Core rejeitou o SVG inline do layer ${layer.id}: ${error.message}`); }
      const viewBox = safeSvg.match(/<svg\b[^>]*\bviewBox=["']([^"']+)["']/i)?.[1];
      if (!viewBox) fail('INVALID_SVG', `O SVG inline do layer ${layer.id} precisa ter viewBox.`);
      const inner = safeSvg.replace(/^.*?<svg\b[^>]*>/is, '').replace(/<\/svg>\s*$/i, '');
      body = `<svg x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" viewBox="${escAttr(viewBox)}" preserveAspectRatio="xMidYMid meet" data-inline-svg="${escAttr(layer.id)}">${inner}</svg>`;
    }
  } else if (layer.layer_type === 'chart') {
    body = buildChart(layer);
  } else if (layer.layer_type === 'icon') {
    const iconSpec = String(layer.component_data?.icon ?? layer.content ?? '');
    const [prefix, name] = iconSpec.split(':');
    if (prefix !== 'lucide' || !name) fail('INVALID_ICON', `Ícone ${iconSpec} inválido; use um ícone lucide:<nome> disponível no MOTION Core.`);
    const { packs } = await core.loadIconPacks({ cwd: process.cwd() });
    const pack = packs.find((candidate) => candidate.prefix === prefix);
    if (!pack) fail('INVALID_ICON', 'O MOTION Core não carregou seu pacote público lucide.');
    let iconSvg;
    try { iconSvg = core.renderIcon(pack, name, { size: Math.round(Math.min(layer.width, layer.height)), color: safeColor(layer.color, '#15F5BA'), idPrefix: `icon-${index}` }); }
    catch (error) { fail('INVALID_ICON', `O MOTION Core rejeitou o ícone ${iconSpec}: ${error.message}`); }
    try { iconSvg = core.assertSafeSvg(iconSvg, { strict: true }); }
    catch (error) { fail('INVALID_ICON', `O MOTION Core produziu um SVG de ícone inseguro: ${error.message}`); }
    const viewBox = iconSvg.match(/<svg\b[^>]*\bviewBox=["']([^"']+)["']/i)?.[1];
    const inner = iconSvg.replace(/^.*?<svg\b[^>]*>/is, '').replace(/<\/svg>\s*$/i, '');
    body = `<svg x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" viewBox="${escAttr(viewBox)}" preserveAspectRatio="xMidYMid meet">${inner}</svg>`;
    manifest.icons.push(core.iconProvenance(pack, name));
  }

  let timing = null;
  if (layer.animation) {
    const animation = layer.animation;
    const start = layer.start_time + animation.delay_sec;
    const duration = animation.duration_sec;
    const easing = animation.easing;
    if (animation.effect === 'fade_in' || animation.effect === 'glow') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'fade', start, duration, from: 0, to: 1, easing };
    } else if (animation.effect === 'slide_up') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'translate', start, duration, from: [0, Math.round(layer.height * 0.12)], to: [0, 0], fade: true, easing };
    } else if (animation.effect === 'zoom_in' || animation.effect === 'bounce') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'pop', start, duration, from: animation.effect === 'bounce' ? 0.72 : 0.55, easing };
    } else if (animation.effect === 'pulse') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'pulse', start, duration, amplitude: 0.1, cycles: 2, easing: 'linear' };
    } else if (animation.effect === 'wipe') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'reveal', start, duration, direction: 'up', easing };
    }
  }
  if (timing) manifest.timeline.push(timing);
  const begin = layer.start_time;
  const end = Math.min(layer.start_time + layer.duration_sec, composition.duration);
  const sceneLayer = `<g data-motion-layer="${index}" data-layer-id="${escAttr(layer.id)}" data-layer-type="${escAttr(layer.layer_type)}" data-layer-start="${begin}" data-layer-end="${end}" data-base-transform="${escAttr(baseTransform)}" transform="${escAttr(baseTransform)}" style="visibility:hidden"><g opacity="${layer.opacity}">${body}</g></g>`;
  return sceneLayer;
}

/** Convert editable ToolsOnDesk Scene Graph JSON into a self-contained MOTION CLI HTML input. */
// The export HTML imports two MOTION Core modules by bare specifier; the MOTION CLI serves them
// through an import map. A preview inside the app webview has no such server, so `preview: true`
// embeds the very same module sources (frame.js, svg-motion.js) instead. Behaviour is identical:
// only how the modules are resolved changes (verified by tests/motion_preview_parity.test.mjs).
async function inlineCoreModule(coreRoot, relativePath, namespace, names) {
  const file = path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core', relativePath);
  let source;
  try { source = await readFile(file, 'utf8'); }
  catch (error) { fail('MOTION_CORE_REQUIRED', `Não foi possível ler ${relativePath} do MOTION Core: ${error.message}`); }
  const body = source
    .replace(/^export default [^\n]*;\s*$/gm, '')
    .replace(/^export (?=(?:async function|function|const|let|class)\b)/gm, '');
  if (/^\s*(?:export|import)\b/m.test(body) || /\bimport\s*\(/.test(body)) {
    fail('MOTION_CORE_PREVIEW_UNSUPPORTED', `O módulo ${relativePath} do MOTION Core usa uma forma de import/export que o preview não consegue embutir.`);
  }
  // The vendored sources mention `</script>` in comments; inside an inline <script> that would end
  // the block early. Escaping keeps comments and strings equivalent.
  const safeBody = body.replace(/<\/(script)/gi, '<\\/$1').replace(/<!--/g, '<\\!--');
  return `const ${namespace}=(()=>{${safeBody}\nreturn {${names.join(',')}};})();`;
}

export async function compositionToMotionHtml(input, options = {}) {
  const composition = normalizeComposition(input);
  const core = await loadCore(options.coreRoot);
  const manifest = {
    schema: 'toolsondesk-motion-project@1',
    composition_id: composition.id,
    title: composition.title,
    motion: { package: '@technomanceer/motion-core', version: '1.1.1', callback: 'Core object + Skill positional normalized' },
    dimensions: { width: composition.width, height: composition.height, fps: composition.fps, duration_sec: composition.duration },
    layerIds: [], assets: [], components: [], icons: [], timeline: [], diagnostics: [],
  };
  const componentFrames = [];
  const defs = [];
  const sceneMarkup = [];
  const frameMetadata = [];
  let layerCounter = 0;
  for (const scene of composition.scenes) {
    const sceneLayerMarkup = [];
    for (const layer of scene.layers) {
      const index = layerCounter++;
      manifest.layerIds.push(layer.id);
      const assetType = ['image', 'screenshot'].includes(layer.layer_type) || (layer.layer_type === 'svg' && layer.asset_id) || layer.component_type === 'image-reveal';
      const dataUrl = assetType ? await resolveApprovedAsset(layer, options, core, manifest) : null;
      const effectiveLayer = { ...layer, start_time: scene.start_time + layer.start_time };
      const layerHtml = await buildLayerMarkup(effectiveLayer, index, dataUrl, core, composition, manifest, componentFrames, defs);
      sceneLayerMarkup.push(layerHtml);
      frameMetadata.push({ index, sceneStart: scene.start_time, sceneEnd: scene.start_time + scene.duration_sec, layerStart: effectiveLayer.start_time, layerEnd: Math.min(effectiveLayer.start_time + layer.duration_sec, composition.duration) });
    }
    sceneMarkup.push(`<g data-motion-scene="${escAttr(scene.id)}" data-scene-start="${scene.start_time}" data-scene-end="${scene.start_time + scene.duration_sec}" style="visibility:hidden">${sceneLayerMarkup.join('')}</g>`);
  }
  const normalizer = motionFrameContractSource();
  let moduleImports = "import { createMotionDriver } from '@technomanceer/motion-core/frame';import { createSvgMotion } from '@technomanceer/motion-core/svg-motion';";
  // Export keeps the original eager call (the CLI waits for readiness itself). In the app preview
  // the component iframes may still be loading, so the first frame waits for __MOTION_READY__.
  const firstFrame = 'window.__onFrame__({frame:0,time:0,progress:0,fps:composition.fps,totalFrames:composition.totalFrames,seed:0});';
  let initialFrame = firstFrame;
  let driveInit = '';
  if (options.preview) {
    initialFrame = `window.__MOTION_READY__.then(()=>{${firstFrame}});`;
    driveInit = `<script>window.__MOTION_DRIVEN__=true;window.__MOTION__={fps:${composition.fps},totalFrames:${Math.ceil(composition.duration * composition.fps)},seed:1,frame:0,time:0,progress:0};</script>`;
    const frame = await inlineCoreModule(options.coreRoot, 'design-system/frame.js', '__motionFrameModule', ['createMotionDriver']);
    const svg = await inlineCoreModule(options.coreRoot, 'design-system/svg-motion.js', '__motionSvgModule', ['createSvgMotion']);
    moduleImports = `${frame}${svg}const {createMotionDriver}=__motionFrameModule;const {createSvgMotion}=__motionSvgModule;`;
  }
  const html = `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline' http://127.0.0.1:*; frame-src data:; connect-src 'none'"><title>${escText(composition.title)}</title>${driveInit}<style>html,body{margin:0;width:100%;height:100%;overflow:hidden;background:${escAttr(composition.backgroundColor)}}svg{display:block;width:100vw;height:100vh;font-family:Geist,Arial,sans-serif}iframe{display:block;background:transparent}</style></head><body><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${composition.width} ${composition.height}" role="img" aria-label="${escAttr(composition.title)}" data-motion-composition="${escAttr(composition.id)}"><defs>${defs.join('')}</defs><rect width="${composition.width}" height="${composition.height}" fill="${escAttr(composition.backgroundColor)}"/>${sceneMarkup.join('')}</svg><script>${normalizer}</script><script type="module">${moduleImports}const composition={fps:${composition.fps},totalFrames:${Math.ceil(composition.duration * composition.fps)},duration:${composition.duration}};const timeline=${JSON.stringify(manifest.timeline)};const svgMotion=createSvgMotion(document.querySelector('svg'),timeline);const frameMetadata=${JSON.stringify(frameMetadata)};const componentFrames=${JSON.stringify(componentFrames)};window.__MOTION_READY__=Promise.all([document.fonts.ready,...Array.from(document.querySelectorAll('[data-motion-component-frame]')).map(frame=>new Promise(resolve=>{const started=Date.now();const check=()=>{if(typeof frame.contentWindow?.__onFrame__==='function'||Date.now()-started>5000)resolve();else setTimeout(check,10)};check()}))]);window.__onFrame__=async(...args)=>{const state=window.__normalizeMotionFrameArgs(...args);const driver=createMotionDriver({frame:state.frame,time:state.time,fps:state.fps,totalFrames:state.totalFrames,seed:state.seed});svgMotion.seek(state);for(const scene of document.querySelectorAll('[data-motion-scene]')){const t=driver.t;const active=t>=Number(scene.dataset.sceneStart)&&t<=Number(scene.dataset.sceneEnd);scene.style.visibility=active?'visible':'hidden'}for(const meta of frameMetadata){const group=document.querySelector('[data-motion-layer="'+meta.index+'"]');if(!group)continue;const t=driver.t;const active=t>=meta.sceneStart&&t<=meta.sceneEnd&&t>=meta.layerStart&&t<=meta.layerEnd;group.style.visibility=active?'visible':'hidden'}await Promise.all(Array.from(document.querySelectorAll('[data-motion-component-frame]')).map(async(frame)=>{const child=frame.contentWindow;if(typeof child?.__onFrame__!=='function')throw new Error('MOTION Core component frame callback indisponível.');await child.__onFrame__(state)}));window.__MOTION_STATE__={...state,time:driver.t,components:componentFrames.length}};${initialFrame}</script></body></html>`;
  manifest.sha256 = createHash('sha256').update(html).digest('hex');
  return { html, manifest };
}
