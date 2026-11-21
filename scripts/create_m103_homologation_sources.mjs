import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const destination = path.join(root, 'exports/mission_10_3/sources');
await mkdir(destination, { recursive: true });

const theme = { primary: '#15F5BA', accent: '#36FFCE', background: 'transparent', surface: '#141A1C', text: '#F3F4F6', muted: '#94A3B8' };
function layer(sceneDuration, id, type, content, rect, options = {}) {
  return {
    id,
    layer_type: type,
    name: options.name ?? id,
    content,
    start_time: options.start_time ?? 0,
    duration_sec: options.duration_sec ?? sceneDuration,
    x: rect[0], y: rect[1], width: rect[2], height: rect[3],
    opacity: options.opacity ?? 1,
    scale: options.scale ?? 1,
    rotation: options.rotation ?? 0,
    color: options.color ?? '#F3F4F6',
    background_color: options.background_color,
    gradient: options.gradient,
    border_radius: options.border_radius,
    border_width: options.border_width,
    border_color: options.border_color,
    font_size: options.font_size,
    font_family: options.font_family ?? 'Geist, Arial, sans-serif',
    font_weight: options.font_weight ?? '700',
    text_align: options.text_align ?? 'left',
    animation: options.animation,
    asset_id: options.asset_id,
    component_type: options.component_type,
    component_data: options.component_data,
    z_index: options.z_index ?? 1,
  };
}
const text = (d, id, content, rect, o = {}) => layer(d, id, 'text', content, rect, { font_size: 48, ...o });
const shape = (d, id, rect, color, o = {}) => layer(d, id, 'shape', '', rect, { background_color: color, border_radius: 16, ...o });
const comp = (d, id, component, data, rect, o = {}) => layer(d, id, 'component', '', rect, {
  component_type: component,
  component_data: { ...data, theme, aspectRatio: `${o.compositionWidth ?? 1080}:${o.compositionHeight ?? 1920}` },
  color: '#15F5BA',
  ...o,
});
const enter = (effect = 'slide_up', delay = 0.05, duration = 0.7) => ({ effect, easing: 'ease_out', delay_sec: delay, duration_sec: duration });
const scene = (id, title, start_time, duration_sec, layers) => ({ id, title, start_time, duration_sec, layers });

const bigOScenes = [];
{
  const d = 6;
  bigOScenes.push(scene('opening', 'O que é Big O?', 0, d, [
    text(d, 'opening-eyebrow', 'ALGORITMOS · GUIA VISUAL', [0.08, 0.08, 0.84, 0.055], { font_size: 23, color: '#94A3B8', animation: enter('fade_in') }),
    text(d, 'opening-title-line-one', 'O QUE É', [0.08, 0.25, 0.84, 0.12], { font_size: 94, color: '#F3F4F6', animation: enter() }),
    text(d, 'opening-title-line-two', 'BIG O?', [0.08, 0.37, 0.84, 0.15], { font_size: 122, color: '#15F5BA', animation: enter('zoom_in', 0.22, 0.85) }),
    text(d, 'opening-subtitle', 'Como o custo cresce com a entrada.', [0.08, 0.59, 0.82, 0.08], { font_size: 31, color: '#D1D5DB', font_weight: '400', animation: enter('fade_in', 0.55) }),
    layer(d, 'opening-gradient-rule', 'gradient', '', [0.08, 0.82, 0.84, 0.009], {
      border_radius: 2,
      gradient: { type: 'linear', angle: 0, stops: [
        { color: '#15F5BA', position: 0 },
        { color: '#1F292B', position: 0.55 },
        { color: '#0B0F10', position: 1 },
      ] },
    }),
    text(d, 'opening-footer', 'TEMPO · ESPAÇO · ESCALA', [0.08, 0.85, 0.84, 0.05], { font_size: 20, color: '#15F5BA' }),
  ]));
}
{
  const d = 9;
  bigOScenes.push(scene('constant', 'O(1) · custo constante', 6, d, [
    text(d, 'constant-kicker', '01 / CUSTO CONSTANTE', [0.08, 0.08, 0.84, 0.06], { font_size: 22, color: '#15F5BA' }),
    text(d, 'constant-title', 'O(1)', [0.08, 0.2, 0.84, 0.18], { font_size: 136, color: '#F3F4F6', animation: enter('zoom_in') }),
    text(d, 'constant-description', 'O tamanho da lista não muda o custo.', [0.08, 0.42, 0.82, 0.08], { font_size: 29, color: '#D1D5DB', font_weight: '400' }),
    comp(d, 'constant-counter', 'animated-counter', { label: 'OPERAÇÕES', from: 0, value: 1, suffix: ' passo', duration: 2.4 }, [0.08, 0.59, 0.84, 0.2]),
    text(d, 'constant-example', 'Exemplo: acessar array[42]', [0.08, 0.85, 0.84, 0.055], { font_size: 23, color: '#94A3B8' }),
  ]));
}
{
  const d = 9;
  bigOScenes.push(scene('logarithmic', 'O(log n) · busca binária', 15, d, [
    text(d, 'log-kicker', '02 / CRESCIMENTO LOGARÍTMICO', [0.08, 0.08, 0.84, 0.06], { font_size: 22, color: '#15F5BA' }),
    text(d, 'log-title', 'O(log n)', [0.08, 0.19, 0.84, 0.14], { font_size: 88, color: '#F3F4F6' }),
    text(d, 'log-description', 'A cada passo, descarte metade da busca.', [0.08, 0.35, 0.82, 0.08], { font_size: 29, color: '#D1D5DB', font_weight: '400' }),
    comp(d, 'log-timeline', 'timeline-sequence', { title: 'Busca binária · intervalo restante', events: [{ time: 0.6, label: 'n' }, { time: 2.3, label: 'n/2' }, { time: 4.0, label: 'n/4' }, { time: 5.7, label: 'n/8' }, { time: 7.2, label: 'encontrado' }], duration: 8, theme }, [0.08, 0.51, 0.84, 0.3]),
    text(d, 'log-note', '1.000.000 itens → cerca de 20 etapas', [0.08, 0.85, 0.84, 0.055], { font_size: 23, color: '#94A3B8' }),
  ]));
}
{
  const d = 10;
  bigOScenes.push(scene('linear', 'O(n) · busca linear', 24, d, [
    text(d, 'linear-kicker', '03 / CRESCIMENTO LINEAR', [0.08, 0.08, 0.84, 0.06], { font_size: 22, color: '#15F5BA' }),
    text(d, 'linear-title', 'O(n)', [0.08, 0.19, 0.84, 0.14], { font_size: 100, color: '#F3F4F6' }),
    text(d, 'linear-description', 'Um passo a mais por item acrescentado.', [0.08, 0.35, 0.84, 0.08], { font_size: 29, color: '#D1D5DB', font_weight: '400' }),
    comp(d, 'linear-ranking', 'animated-ranking', { title: 'Trabalho cresce com a entrada', max: 100, items: [{ label: '10 itens', value: 10 }, { label: '30 itens', value: 30 }, { label: '60 itens', value: 60 }, { label: '100 itens', value: 100 }], duration: 6, theme }, [0.08, 0.51, 0.84, 0.29]),
    text(d, 'linear-example', 'Exemplo: verificar cada item uma vez', [0.08, 0.85, 0.84, 0.05], { font_size: 23, color: '#94A3B8' }),
  ]));
}
{
  const d = 10;
  bigOScenes.push(scene('nlogn', 'O(n log n) · ordenação eficiente', 34, d, [
    text(d, 'nlog-kicker', '04 / LINEARITMÍCO', [0.08, 0.08, 0.84, 0.06], { font_size: 22, color: '#15F5BA' }),
    text(d, 'nlog-title', 'O(n log n)', [0.08, 0.19, 0.84, 0.14], { font_size: 78, color: '#F3F4F6' }),
    text(d, 'nlog-description', 'Dividir para ordenar mantém o custo sob controle.', [0.08, 0.35, 0.84, 0.08], { font_size: 29, color: '#D1D5DB', font_weight: '400' }),
    comp(d, 'nlog-comparison', 'comparison-panel', { title: 'Comparação para 1.000 itens', max: 100, items: [{ label: 'Merge sort', value: 68 }, { label: 'Insertion sort', value: 100 }], duration: 6, theme }, [0.08, 0.5, 0.84, 0.3]),
    text(d, 'nlog-note', 'Ordene grandes listas sem comparar todos os pares.', [0.08, 0.84, 0.84, 0.05], { font_size: 22, color: '#94A3B8' }),
  ]));
}
{
  const d = 10;
  const matrixLayers = [
    text(d, 'quadratic-kicker', '05 / CRESCIMENTO QUADRÁTICO', [0.08, 0.07, 0.84, 0.06], { font_size: 22, color: '#15F5BA' }),
    text(d, 'quadratic-title', 'O(n²)', [0.08, 0.17, 0.84, 0.13], { font_size: 86, color: '#F3F4F6' }),
    text(d, 'quadratic-description', '8 × 8 células: 64 pares de trabalho.', [0.08, 0.32, 0.84, 0.08], { font_size: 27, color: '#D1D5DB', font_weight: '400' }),
  ];
  const size = 8;
  const cellWidth = 88 / 1080;
  const cellHeight = 88 / 1920;
  const gapX = 12 / 1080;
  const gapY = 12 / 1920;
  const gridWidth = size * cellWidth + (size - 1) * gapX;
  const gridX = (1 - gridWidth) / 2;
  const gridY = 0.455;
  for (let row = 0; row < size; row += 1) {
    for (let column = 0; column < size; column += 1) {
      const index = row * size + column;
      const activeRow = row === Math.floor(index / size);
      matrixLayers.push(shape(d, `n2-cell-${row}-${column}`, [gridX + column * (cellWidth + gapX), gridY + row * (cellHeight + gapY), cellWidth, cellHeight], activeRow ? '#15F5BA' : '#1F292B', {
        border_radius: 5,
        opacity: activeRow ? 0.9 : 0.68,
        animation: { effect: 'zoom_in', easing: 'ease_out', delay_sec: index * 0.045, duration_sec: 0.25 },
        z_index: 2,
      }));
    }
  }
  matrixLayers.push(text(d, 'quadratic-note', 'Cada item é comparado a todos os outros.', [0.08, 0.89, 0.84, 0.05], { font_size: 23, color: '#94A3B8' }));
  bigOScenes.push(scene('quadratic', 'O(n²) · loops aninhados', 44, d, matrixLayers));
}
{
  const d = 6;
  bigOScenes.push(scene('close', 'Resumo · escolha o algoritmo certo', 54, d, [
    text(d, 'close-kicker', 'RESUMO', [0.08, 0.08, 0.84, 0.06], { font_size: 22, color: '#15F5BA' }),
    text(d, 'close-title', 'PENSE NA ESCALA.', [0.08, 0.19, 0.84, 0.12], { font_size: 64, color: '#F3F4F6', animation: enter('slide_up') }),
    comp(d, 'close-ranking', 'animated-ranking', { title: 'Custo relativo · do mais leve ao mais caro', max: 100, items: [{ label: 'O(1)', value: 4 }, { label: 'O(log n)', value: 14 }, { label: 'O(n)', value: 34 }, { label: 'O(n log n)', value: 62 }, { label: 'O(n²)', value: 100 }], duration: 4, theme }, [0.08, 0.36, 0.84, 0.37]),
    text(d, 'close-footer', 'BIG O · COMPLEXIDADE EM 60 SEGUNDOS', [0.08, 0.86, 0.84, 0.05], { font_size: 20, color: '#94A3B8' }),
  ]));
}

const assets = [
  { id: 'm103-toolsondesk-logo', name: 'Logo ToolsOnDesk', file_path: 'assets/logo-toolsondesk.svg', mime_type: 'image/svg+xml', sha256: '' },
  { id: 'm103-creative-overview', name: 'Screenshot real · Creative Studio', file_path: 'assets/creative-studio-overview.png', mime_type: 'image/png', sha256: '' },
  { id: 'm103-creative-motion', name: 'Screenshot real · Motion Design', file_path: 'assets/creative-studio-motion.png', mime_type: 'image/png', sha256: '' },
];

const adScenes = [];
{
  const d = 4;
  adScenes.push(scene('brand-opening', 'Mais criação. Menos troca de ferramentas.', 0, d, [
    layer(d, 'ad-logo-open', 'image', '', [0.08, 0.08, 0.38, 0.16], { asset_id: 'm103-toolsondesk-logo', animation: enter('fade_in'), z_index: 3 }),
    text(d, 'ad-open-line-one', 'CRIE MAIS.', [0.08, 0.35, 0.74, 0.13], { font_size: 91, color: '#F3F4F6', animation: enter() }),
    text(d, 'ad-open-line-two', 'EM UM SÓ LUGAR.', [0.08, 0.49, 0.84, 0.16], { font_size: 76, color: '#15F5BA', animation: enter('zoom_in', 0.18, 0.8) }),
    comp(d, 'ad-open-tag', 'kinetic-text-reveal', { text: 'Conheça o ToolsOnDesk Creative Studio.', revealBy: 'word', duration: 3, theme, aspectRatio: '16:9' }, [0.08, 0.72, 0.72, 0.12], { compositionWidth: 1920, compositionHeight: 1080 }),
    shape(d, 'ad-open-rule', [0.08, 0.9, 0.84, 0.008], '#1F292B', { border_radius: 2 }),
  ]));
}
{
  const d = 5;
  adScenes.push(scene('creative-suite', 'Suas ferramentas criativas, organizadas.', 4, d, [
    text(d, 'ad-suite-kicker', 'UM WORKSPACE PARA CRIAR', [0.08, 0.1, 0.26, 0.07], { font_size: 19, color: '#15F5BA' }),
    text(d, 'ad-suite-title-one', 'Tudo que você', [0.08, 0.25, 0.25, 0.12], { font_size: 41, color: '#F3F4F6' }),
    text(d, 'ad-suite-title-two', 'precisa. Aqui.', [0.08, 0.36, 0.25, 0.14], { font_size: 47, color: '#15F5BA' }),
    text(d, 'ad-suite-copy-line-one', 'Projetos, assets', [0.08, 0.55, 0.24, 0.05], { font_size: 21, color: '#D1D5DB', font_weight: '400' }),
    text(d, 'ad-suite-copy-line-two', 'e ferramentas', [0.08, 0.60, 0.24, 0.05], { font_size: 21, color: '#D1D5DB', font_weight: '400' }),
    text(d, 'ad-suite-copy-line-three', 'para criar.', [0.08, 0.65, 0.24, 0.05], { font_size: 21, color: '#D1D5DB', font_weight: '400' }),
    shape(d, 'ad-suite-frame', [0.35, 0.18, 0.59, 0.62], '#141A1C', { border_radius: 22, border_width: 2, border_color: '#1F292B' }),
    layer(d, 'ad-suite-screenshot', 'screenshot', '', [0.36, 0.19, 0.57, 0.60], { asset_id: 'm103-creative-overview', border_radius: 16, animation: enter('zoom_in', 0.1, 0.75), z_index: 3 }),
    text(d, 'ad-suite-caption', 'Creative Studio · visão geral', [0.36, 0.83, 0.58, 0.05], { font_size: 18, color: '#94A3B8', text_align: 'right' }),
  ]));
}
{
  const d = 6;
  adScenes.push(scene('motion-workflow', 'Do briefing à prévia no mesmo projeto.', 9, d, [
    text(d, 'ad-motion-kicker', 'IDEIA → STORYBOARD → COMPOSIÇÃO → VÍDEO', [0.08, 0.1, 0.26, 0.07], { font_size: 19, color: '#15F5BA' }),
    text(d, 'ad-motion-title-one', 'Edite cada', [0.08, 0.25, 0.25, 0.12], { font_size: 44, color: '#F3F4F6' }),
    text(d, 'ad-motion-title-two', 'etapa.', [0.08, 0.38, 0.25, 0.12], { font_size: 62, color: '#15F5BA' }),
    text(d, 'ad-motion-copy-line-one', 'Briefing e storyboard', [0.08, 0.54, 0.24, 0.05], { font_size: 19, color: '#D1D5DB', font_weight: '400' }),
    text(d, 'ad-motion-copy-line-two', 'editáveis. Render local.', [0.08, 0.59, 0.24, 0.05], { font_size: 19, color: '#D1D5DB', font_weight: '400' }),
    text(d, 'ad-motion-copy-line-three', 'Vídeo pronto para rever.', [0.08, 0.64, 0.24, 0.05], { font_size: 19, color: '#D1D5DB', font_weight: '400' }),
    shape(d, 'ad-motion-frame', [0.35, 0.18, 0.59, 0.62], '#141A1C', { border_radius: 22, border_width: 2, border_color: '#1F292B' }),
    layer(d, 'ad-motion-screenshot', 'screenshot', '', [0.36, 0.19, 0.57, 0.60], { asset_id: 'm103-creative-motion', animation: enter('slide_up', 0.12, 0.75), z_index: 3 }),
    text(d, 'ad-motion-caption', 'Motion Design · briefing editável', [0.36, 0.83, 0.58, 0.05], { font_size: 18, color: '#94A3B8', text_align: 'right' }),
  ]));
}
{
  const d = 5;
  adScenes.push(scene('closing', 'ToolsOnDesk · seu estúdio criativo local.', 15, d, [
    layer(d, 'ad-close-logo', 'image', '', [0.32, 0.13, 0.36, 0.2], { asset_id: 'm103-toolsondesk-logo', animation: enter('zoom_in', 0.1, 0.8), z_index: 3 }),
    text(d, 'ad-close-title', 'DA IDEIA AO VÍDEO.', [0.08, 0.43, 0.84, 0.13], { font_size: 67, color: '#F3F4F6', text_align: 'center' }),
    text(d, 'ad-close-copy', 'Crie. Edite. Renderize localmente.', [0.08, 0.59, 0.84, 0.08], { font_size: 32, color: '#D1D5DB', text_align: 'center', font_weight: '400' }),
    shape(d, 'ad-close-cta-card', [0.31, 0.73, 0.38, 0.11], '#15F5BA', { border_radius: 20, animation: enter('slide_up', 0.28, 0.6), z_index: 1 }),
    text(d, 'ad-close-cta', 'TOOLS ON DESK', [0.32, 0.755, 0.36, 0.06], { font_size: 28, color: '#0B0F10', text_align: 'center', z_index: 3 }),
  ]));
}

const bigOComposition = {
  id: 'm103-big-o-60s', title: 'Big O · Complexity in 60 Seconds', width: 1080, height: 1920, fps: 30, duration_sec: 60,
  background_color: '#0B0F10', scenes: bigOScenes,
};
const adComposition = {
  id: 'm103-toolsondesk-ad-20s', title: 'ToolsOnDesk · Creative Studio', width: 1920, height: 1080, fps: 30, duration_sec: 20,
  background_color: '#0B0F10', scenes: adScenes,
};

const bigOSource = {
  schema_version: 1,
  briefing: 'Vídeo explicativo original de 60 segundos em 1080×1920 para apresentar Big O a estudantes e desenvolvedores. Mostrar O(1), O(log n), O(n), O(n log n) e O(n²), com comparações e visualizações de dados animadas, exemplos curtos e hierarquia visual acessível. Sem narração externa. Paleta ToolsOnDesk dark/menta.',
  storyboard: [
    { id: 'opening', title: 'O que é Big O?', start_time: 0, duration_sec: 6, narration: 'Como o custo de um algoritmo cresce com a entrada?', visual_description: 'Abertura com título cinético, grid técnico e introdução ao custo de execução.' },
    { id: 'constant', title: 'O(1)', start_time: 6, duration_sec: 9, narration: 'Uma consulta por índice tem custo constante.', visual_description: 'Contador animado de uma operação e exemplo de acesso direto.' },
    { id: 'logarithmic', title: 'O(log n)', start_time: 15, duration_sec: 9, narration: 'A busca binária descarta metade dos itens a cada etapa.', visual_description: 'Timeline de intervalos decrescentes em busca binária.' },
    { id: 'linear', title: 'O(n)', start_time: 24, duration_sec: 10, narration: 'Uma leitura adicional para cada novo item.', visual_description: 'Ranking animado que escala com o tamanho da entrada.' },
    { id: 'nlogn', title: 'O(n log n)', start_time: 34, duration_sec: 10, narration: 'Dividir para ordenar mantém o crescimento sob controle.', visual_description: 'Painel de comparação entre Merge sort e Insertion sort.' },
    { id: 'quadratic', title: 'O(n²)', start_time: 44, duration_sec: 10, narration: 'Loops aninhados comparam cada item aos demais.', visual_description: 'Matriz de 64 células revelada em onda para mostrar pares de trabalho.' },
    { id: 'close', title: 'Pense na escala', start_time: 54, duration_sec: 6, narration: 'Pense no crescimento antes de escolher o algoritmo.', visual_description: 'Ranking comparativo de todas as classes Big O.' },
  ],
  scene_graph: bigOComposition,
  assets: [],
  agent: { id: 'codex', name: 'Codex · Creative Studio', model: null, skill: 'explainer-motion' },
};
const adSource = {
  schema_version: 1,
  briefing: 'Comercial de 20 segundos, 1920×1080, para apresentar o ToolsOnDesk Creative Studio. Usar logotipo oficial e screenshots reais capturados do app. Demonstrar organização do Creative Studio e fluxo editável do Motion Design, com cards, transições, paleta escura/menta e CTA final. Render local no MOTION Studio.',
  storyboard: [
    { id: 'brand-opening', title: 'Mais criação em um só lugar', start_time: 0, duration_sec: 4, narration: null, visual_description: 'Logotipo oficial, título cinético e introdução do Creative Studio.' },
    { id: 'creative-suite', title: 'Workspace criativo', start_time: 4, duration_sec: 5, narration: null, visual_description: 'Screenshot real da visão geral em card com chamada sobre ferramentas organizadas.' },
    { id: 'motion-workflow', title: 'Fluxo Motion editável', start_time: 9, duration_sec: 6, narration: null, visual_description: 'Screenshot real da interface Motion Design em card com briefing, storyboard e prévia.' },
    { id: 'closing', title: 'Da ideia ao vídeo', start_time: 15, duration_sec: 5, narration: null, visual_description: 'Logo oficial, benefícios e CTA final.' },
  ],
  scene_graph: adComposition,
  assets,
  agent: { id: 'codex', name: 'Codex · Creative Studio', model: null, skill: 'explainer-motion' },
};

for (const [name, source] of [['big-o-60s.json', bigOSource], ['toolsondesk-ad-20s.json', adSource]]) {
  await writeFile(path.join(destination, name), JSON.stringify(source, null, 2));
}
const assetRoot = path.join(root, 'exports/mission_10_3/assets');
await readFile(path.join(assetRoot, 'creative-studio-overview.png'));
await readFile(path.join(assetRoot, 'creative-studio-motion.png'));
process.stdout.write(`Saved ${destination}/big-o-60s.json and ${destination}/toolsondesk-ad-20s.json\n`);
