import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { compositionToMotionHtml } from './motion_composition_adapter.mjs';

const [action, runtimeRoot, inputPath, outputPath, manifestPath, assetRootPath] = process.argv.slice(2);

if (!runtimeRoot || !action) {
  throw new Error('Uso: motion_adapter_cli.mjs <composition|contact-sheet> <runtime> ...');
}

if (action === 'composition') {
  if (!inputPath || !outputPath || !manifestPath) throw new Error('composition requer source.json, composition.html e manifest.json.');
  const input = JSON.parse(await readFile(inputPath, 'utf8'));
  const source = input.source ?? input;
  const composition = source.scene_graph ?? source.composition ?? source;
  const { html, manifest } = await compositionToMotionHtml(composition, {
    coreRoot: runtimeRoot,
    assetRoot: assetRootPath,
    assetRoots: input.asset_roots,
    assets: input.assets ?? source.assets ?? [],
  });
  await writeFile(outputPath, html, { encoding: 'utf8', flag: 'wx' });
  await writeFile(manifestPath, JSON.stringify(manifest, null, 2), { encoding: 'utf8', flag: 'wx' });
  process.stdout.write(JSON.stringify({ status: 'PASS', html: path.resolve(outputPath), manifest: path.resolve(manifestPath), layers: manifest.layerIds.length }) + '\n');
  process.exit(0);
}

if (action === 'contact-sheet') {
  if (!inputPath || !outputPath) throw new Error('contact-sheet requer frames e caminho de saída.');
  const corePath = path.join(runtimeRoot, 'node_modules/@technomanceer/motion-core/index.js');
  const core = await import(pathToFileURL(corePath).href);
  const result = await core.buildContactSheet(inputPath, outputPath, { title: 'ToolsOnDesk · MOTION Studio' });
  process.stdout.write(JSON.stringify({ status: 'PASS', result }) + '\n');
  process.exit(0);
}

throw new Error(`Ação MOTION não suportada: ${action}`);
