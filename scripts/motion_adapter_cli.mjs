import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { compositionToMotionHtml, validateComposition } from './motion_composition_adapter.mjs';

const [action, runtimeRoot, inputPath, outputPath, manifestPath, assetRootPath] = process.argv.slice(2);

if (!runtimeRoot || !action) {
  throw new Error('Uso: motion_adapter_cli.mjs <composition|preview> <runtime> ...');
}

if (action === 'composition') {
  if (!inputPath || !outputPath || !manifestPath) throw new Error('composition requer source.json, composition.html e manifest.json.');
  let input, source, composition, html, manifest;
  try {
    input = JSON.parse(await readFile(inputPath, 'utf8'));
    source = input.source ?? input;
    composition = source.scene_graph ?? source.composition ?? source;
    // Same validation as the `validate` action: report every problem, first one as [CODE].
    const report = await validateComposition(composition, {
      coreRoot: runtimeRoot,
      assetRoot: assetRootPath,
      assetRoots: input.asset_roots,
      assets: input.assets ?? source.assets ?? [],
    });
    if (report.status !== 'PASS') {
      const [first, ...rest] = report.issues;
      process.stderr.write(`[${first.code}] ${first.message}${rest.length ? ` (+${rest.length} outro(s) problema(s))` : ''}\n`);
      process.exit(1);
    }
    ({ html, manifest } = await compositionToMotionHtml(composition, {
      coreRoot: runtimeRoot,
      assetRoot: assetRootPath,
      assetRoots: input.asset_roots,
      assets: input.assets ?? source.assets ?? [],
    }));
  } catch (error) {
    // One readable line (`[CODE] message`) instead of a Node stack trace; the app shows it to the user.
    process.stderr.write(`[${error?.code ?? 'ADAPTER_ERROR'}] ${String(error?.message ?? error)}\n`);
    process.exit(1);
  }
  await writeFile(outputPath, html, { encoding: 'utf8', flag: 'wx' });
  await writeFile(manifestPath, JSON.stringify(manifest, null, 2), { encoding: 'utf8', flag: 'wx' });
  process.stdout.write(JSON.stringify({ status: 'PASS', html: path.resolve(outputPath), manifest: path.resolve(manifestPath), layers: manifest.layerIds.length }) + '\n');
  process.exit(0);
}

if (action === 'preview') {
  // Same adapter and Core as the export, with the Core modules embedded so the app webview can
  // load the page without the MOTION CLI's static server. Always exits 0 and reports PASS/FAIL as
  // JSON so the app can show the exact reason (structured adapter error code) to the user.
  if (!inputPath || !outputPath) throw new Error('preview requer source.json e caminho do HTML.');
  try {
    const input = JSON.parse(await readFile(inputPath, 'utf8'));
    const source = input.source ?? input;
    const composition = source.scene_graph ?? source.composition ?? source;
    const { html, manifest } = await compositionToMotionHtml(composition, {
      coreRoot: runtimeRoot,
      preview: true,
      assetRoots: input.asset_roots,
      assets: input.assets ?? source.assets ?? [],
    });
    await writeFile(outputPath, html, 'utf8');
    process.stdout.write(JSON.stringify({
      status: 'PASS', html: path.resolve(outputPath), layers: manifest.layerIds.length,
      components: manifest.components.map((c) => c.component), diagnostics: manifest.diagnostics,
      dimensions: manifest.dimensions,
    }) + '\n');
  } catch (error) {
    let issues = [];
    try {
      const input = JSON.parse(await readFile(inputPath, 'utf8'));
      const source = input.source ?? input;
      issues = (await validateComposition(source.scene_graph ?? source.composition ?? source, {
        coreRoot: runtimeRoot, assetRoots: input.asset_roots, assets: input.assets ?? source.assets ?? [],
      })).issues;
    } catch { /* keep the original error */ }
    process.stdout.write(JSON.stringify({
      status: 'FAIL', code: error?.code ?? 'PREVIEW_ERROR', message: String(error?.message ?? error),
      layerId: error?.details?.layerId ?? null, issues,
    }) + '\n');
  }
  process.exit(0);
}

if (action === 'validate') {
  // Pre-render validation: prints {"status": "PASS"|"FAIL", "issues": [...]} and always exits 0.
  if (!inputPath) throw new Error('validate requer source.json.');
  let report;
  try {
    const input = JSON.parse(await readFile(inputPath, 'utf8'));
    const source = input.source ?? input;
    report = await validateComposition(source.scene_graph ?? source.composition ?? source, {
      coreRoot: runtimeRoot, assetRoots: input.asset_roots, assets: input.assets ?? source.assets ?? [],
    });
  } catch (error) {
    report = { status: 'FAIL', issues: [{ code: error?.code ?? 'ADAPTER_ERROR', message: String(error?.message ?? error), scene_id: null, layer_id: null, recovery: [] }] };
  }
  process.stdout.write(JSON.stringify(report) + '\n');
  process.exit(0);
}

throw new Error(`Ação MOTION não suportada: ${action}`);
