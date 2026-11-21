import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { compositionToMotionHtml } from './motion_composition_adapter.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const runtimeRoot = process.argv[2];
if (!runtimeRoot) throw new Error('Passe o diretório do runtime MOTION gerenciado como argumento.');
for (const sourceName of ['big-o-60s.json', 'toolsondesk-ad-20s.json']) {
  const source = JSON.parse(await readFile(path.join(root, 'exports/mission_10_3/sources', sourceName), 'utf8'));
  const assets = source.assets.map((asset) => ({
    ...asset,
    file_path: path.join(root, 'exports/mission_10_3/assets', path.basename(asset.file_path)),
  }));
  const result = await compositionToMotionHtml(source.scene_graph, {
    coreRoot: runtimeRoot,
    assetRoot: path.join(root, 'exports/mission_10_3/assets'),
    assets,
  });
  process.stdout.write(JSON.stringify({
    source: sourceName,
    dimensions: result.manifest.dimensions,
    layers: result.manifest.layerIds.length,
    coreComponents: result.manifest.components.map((component) => component.component),
    approvedAssets: result.manifest.assets.map((asset) => ({ id: asset.id, sha256: asset.sha256 })),
    htmlSha256: result.manifest.sha256,
  }) + '\n');
}
