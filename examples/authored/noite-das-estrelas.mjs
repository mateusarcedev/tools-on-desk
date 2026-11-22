// Homologation fixture for the AUTHORED composition path (M18).
// It plays the role of a producer agent's output so the whole pipeline (static validation →
// sandboxed execution → critic → MOTION CLI render → MP4) can be exercised without paid agents.
// FICTIONAL briefing (test data, not a real organisation):
//   Observatório Lumen · evento "Noite das Estrelas" · sábado, 20h · Praça Central ·
//   entrada gratuita · chamada: "Traga sua família". Approved image: asset id "demo-lua".
export const BRIEFING = 'Dados de teste (organização fictícia): Observatório Lumen. Evento: Noite das Estrelas. Quando: sábado, 20h. Onde: Praça Central. Entrada gratuita. Chamada: Traga sua família.';

const styles = `
#stage{font-family:"DejaVu Sans","Liberation Sans",Arial,sans-serif;color:#F4F1FF}
.layer{position:absolute;inset:0}
svg.full{position:absolute;left:0;top:0;width:1080px;height:1920px}
.title{position:absolute;left:86px;width:908px;top:300px;font-size:118px;font-weight:800;line-height:1.02;letter-spacing:-2px}
.title .ch{display:inline-block;will-change:transform}
.kicker{position:absolute;left:86px;width:908px;top:236px;font-size:30px;letter-spacing:6px;color:#9FE8FF;font-weight:700}
.facts{position:absolute;left:86px;width:908px;top:1240px}
.fact{display:flex;align-items:center;gap:28px;margin-bottom:34px;font-size:58px;font-weight:700}
.fact .dot{width:22px;height:22px;border-radius:50%;background:#FFC86B;flex:none}
.photo{position:absolute;left:190px;top:420px;width:700px;height:700px;border-radius:50%;overflow:hidden;box-shadow:0 0 120px rgba(120,180,255,.35)}
.photo img{width:100%;height:100%;object-fit:cover;transform-origin:50% 50%}
.cta{position:absolute;left:86px;width:908px;top:1120px;text-align:center}
.cta .brand{font-size:44px;letter-spacing:8px;color:#9FE8FF;font-weight:700}
.cta .event{font-size:104px;font-weight:800;line-height:1.05;margin-top:18px}
.cta .free{display:inline-block;margin-top:36px;padding:22px 46px;border-radius:999px;background:#FFC86B;color:#1A1033;font-size:50px;font-weight:800}
.cta .family{font-size:44px;margin-top:30px;color:#D9D2FF}
`;

const markup = `
<svg class="full" viewBox="0 0 1080 1920" aria-hidden="true">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0B0626"/><stop offset="0.55" stop-color="#1B0F4A"/><stop offset="1" stop-color="#3A1C5E"/></linearGradient>
    <radialGradient id="planet" cx="0.35" cy="0.3" r="0.8"><stop offset="0" stop-color="#FFE1A8"/><stop offset="0.5" stop-color="#E0844F"/><stop offset="1" stop-color="#5A1F3D"/></radialGradient>
    <radialGradient id="glow" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="#7FB7FF" stop-opacity="0.55"/><stop offset="1" stop-color="#7FB7FF" stop-opacity="0"/></radialGradient>
    <clipPath id="wipe2"><circle id="wipe2c" cx="540" cy="960" r="0"/></clipPath>
    <clipPath id="wipe3"><circle id="wipe3c" cx="540" cy="1500" r="0"/></clipPath>
  </defs>
  <rect width="1080" height="1920" fill="url(#sky)"/>
  <g id="camera">
    <g id="stars-far"></g><g id="stars-mid"></g><g id="stars-near"></g>
    <circle id="halo" cx="760" cy="1500" r="520" fill="url(#glow)"/>
    <g id="planet-g"><ellipse id="ring-back" cx="760" cy="1500" rx="430" ry="90" fill="none" stroke="#FFC86B" stroke-opacity="0.55" stroke-width="10"/>
      <circle cx="760" cy="1500" r="260" fill="url(#planet)"/>
      <path id="ring-front" d="M330 1500 A430 90 0 0 0 1190 1500" fill="none" stroke="#FFC86B" stroke-width="14" stroke-linecap="round"/></g>
  </g>
  <g id="scene2" clip-path="url(#wipe2)">
    <rect width="1080" height="1920" fill="#120A33"/>
    <g id="orbits" fill="none" stroke="#9FE8FF" stroke-width="3" stroke-opacity="0.7">
      <circle class="orbit" cx="540" cy="770" r="410"/><circle class="orbit" cx="540" cy="770" r="470"/><circle class="orbit" cx="540" cy="770" r="530"/>
    </g>
  </g>
  <g id="scene3" clip-path="url(#wipe3)">
    <rect width="1080" height="1920" fill="#0B0626" fill-opacity="0.55"/>
    <g id="constellation" stroke="#FFC86B" stroke-width="4" fill="none" stroke-linecap="round"><path id="const-path" d="M200 520 L360 380 L540 460 L720 300 L880 420 L760 640 L540 760 L320 690 Z"/></g>
    <g id="const-stars" fill="#FFF6D6"></g>
  </g>
</svg>
<div class="layer" id="s1">
  <div class="kicker" id="kicker">OBSERVATÓRIO LUMEN APRESENTA</div>
  <div class="title" id="title"></div>
</div>
<div class="layer" id="s2" style="opacity:0">
  <div class="photo" id="photo"><img id="photo-img" src="asset:demo-lua" alt="Lua vista pelo telescópio"></div>
  <div class="facts" id="facts">
    <div class="fact"><span class="dot"></span><span>Sábado, 20h</span></div>
    <div class="fact"><span class="dot"></span><span>Praça Central</span></div>
    <div class="fact"><span class="dot"></span><span>Telescópios para todos</span></div>
  </div>
</div>
<div class="layer" id="s3" style="opacity:0">
  <div class="cta" id="cta">
    <div class="brand">OBSERVATÓRIO LUMEN</div>
    <div class="event">Noite das Estrelas</div>
    <div class="free" id="free">Entrada gratuita</div>
    <div class="family">Traga sua família</div>
  </div>
</div>
`;

const script = `
const E = MotionKit.easings, lerp = MotionKit.lerp, c01 = MotionKit.clamp01;
const NS = 'http://www.w3.org/2000/svg';
const $ = (id) => document.getElementById(id);
const win = (t, a, d) => c01((t - a) / d);
// Deterministic PRNG (mulberry32): the star field is the same on every run.
let seed = 20261122;
const rnd = () => { seed = (seed + 0x6d2b79f5) >>> 0; let x = seed; x = Math.imul(x ^ (x >>> 15), x | 1); x ^= x + Math.imul(x ^ (x >>> 7), x | 61); return ((x ^ (x >>> 14)) >>> 0) / 4294967296; };
for (const [id, n, rmax] of [['stars-far', 140, 1.6], ['stars-mid', 70, 2.6], ['stars-near', 28, 4.2]]) {
  const g = $(id);
  for (let i = 0; i < n; i++) { const c = document.createElementNS(NS, 'circle'); c.setAttribute('cx', (rnd() * 1080).toFixed(1)); c.setAttribute('cy', (rnd() * 2100 - 90).toFixed(1)); c.setAttribute('r', (0.6 + rnd() * rmax).toFixed(2)); c.setAttribute('fill', '#FFFFFF'); c.setAttribute('data-tw', rnd().toFixed(3)); g.appendChild(c); }
}
const pts = [[200,520],[360,380],[540,460],[720,300],[880,420],[760,640],[540,760],[320,690]];
for (const [x, y] of pts) { const c = document.createElementNS(NS, 'circle'); c.setAttribute('cx', x); c.setAttribute('cy', y); c.setAttribute('r', 10); $('const-stars').appendChild(c); }
const title = $('title');
for (const word of ['Noite', 'das', 'Estrelas']) { const w = document.createElement('div'); for (const ch of word) { const s = document.createElement('span'); s.className = 'ch'; s.textContent = ch; w.appendChild(s); } title.appendChild(w); }
const chars = Array.from(title.querySelectorAll('.ch'));
const facts = Array.from(document.querySelectorAll('.fact'));
const orbits = Array.from(document.querySelectorAll('.orbit'));
const constPath = $('const-path'); const constLen = constPath.getTotalLength();
const twinkles = Array.from(document.querySelectorAll('[data-tw]'));

function onFrame(t) {
  // Camera: slow tilt-up through the parallax layers for the whole film.
  const cam = E.inOutSine(win(t, 0, 12));
  $('stars-far').setAttribute('transform', 'translate(0 ' + (cam * 40).toFixed(2) + ')');
  $('stars-mid').setAttribute('transform', 'translate(0 ' + (cam * 110).toFixed(2) + ')');
  $('stars-near').setAttribute('transform', 'translate(0 ' + (cam * 220).toFixed(2) + ')');
  for (const s of twinkles) { const ph = Number(s.getAttribute('data-tw')); s.setAttribute('opacity', (0.45 + 0.55 * (0.5 + 0.5 * Math.sin(t * 3 + ph * 20))).toFixed(3)); }
  // Scene 1: planet rises, ring breathes, title revealed char by char through a vertical mask.
  const rise = E.outCubic(win(t, 0.2, 1.8));
  $('planet-g').setAttribute('transform', 'translate(0 ' + lerp(520, 0, rise).toFixed(2) + ') rotate(' + (-8 + 4 * Math.sin(t * 0.6)).toFixed(2) + ' 760 1500)');
  $('halo').setAttribute('opacity', (0.4 + 0.6 * rise).toFixed(3));
  $('kicker').style.opacity = E.outQuad(win(t, 0.3, 0.6)).toFixed(3);
  $('kicker').style.transform = 'translateY(' + lerp(30, 0, E.outCubic(win(t, 0.3, 0.6))).toFixed(2) + 'px)';
  chars.forEach((c, i) => { const p = E.outBack(win(t, 0.6 + i * 0.045, 0.55)); c.style.transform = 'translateY(' + lerp(140, 0, p).toFixed(2) + 'px) rotate(' + lerp(12, 0, p).toFixed(2) + 'deg)'; c.style.opacity = c01(p * 1.4).toFixed(3); c.style.clipPath = 'inset(0 0 ' + ((1 - c01(p)) * 100).toFixed(1) + '% 0)'; });
  const out1 = E.inOutCubic(win(t, 3.4, 0.6));
  $('s1').style.opacity = (1 - out1).toFixed(3);
  $('s1').style.transform = 'translateY(' + lerp(0, -90, out1).toFixed(2) + 'px)';
  // Transition 1→2: radial wipe from the centre.
  $('wipe2c').setAttribute('r', (E.inOutCubic(win(t, 3.6, 0.9)) * 1150).toFixed(1));
  // Scene 2: photo in a circular mask with Ken Burns, orbits drawing on, facts staggered.
  const s2 = win(t, 3.9, 0.5);
  $('s2').style.opacity = (c01(s2) * (1 - E.inOutCubic(win(t, 7.6, 0.5)))).toFixed(3);
  const photoIn = E.outCubic(win(t, 4.0, 0.9));
  $('photo').style.transform = 'scale(' + lerp(0.6, 1, photoIn).toFixed(4) + ')';
  $('photo-img').style.transform = 'scale(' + lerp(1.25, 1.05, E.inOutSine(win(t, 4.0, 4))).toFixed(4) + ') translateX(' + lerp(-20, 20, win(t, 4, 4)).toFixed(2) + 'px)';
  orbits.forEach((o, i) => { const L = 2 * Math.PI * Number(o.getAttribute('r')); const p = E.outCubic(win(t, 4.2 + i * 0.25, 1.3)); o.setAttribute('stroke-dasharray', L.toFixed(1) + ' ' + L.toFixed(1)); o.setAttribute('stroke-dashoffset', ((1 - p) * L).toFixed(1)); o.setAttribute('transform', 'rotate(' + (t * (8 + i * 4)).toFixed(2) + ' 540 770)'); });
  facts.forEach((f, i) => { const p = E.outCubic(win(t, 5.0 + i * 0.35, 0.6)); f.style.opacity = p.toFixed(3); f.style.transform = 'translateX(' + lerp(-120, 0, p).toFixed(2) + 'px)'; });
  // Transition 2→3: radial wipe from the bottom.
  $('wipe3c').setAttribute('r', (E.inOutCubic(win(t, 7.7, 0.9)) * 2000).toFixed(1));
  // Scene 3: constellation draws on, CTA builds up, "free" pill pops.
  const draw = E.inOutCubic(win(t, 7.9, 1.6));
  constPath.setAttribute('stroke-dasharray', constLen.toFixed(1) + ' ' + constLen.toFixed(1));
  constPath.setAttribute('stroke-dashoffset', ((1 - draw) * constLen).toFixed(1));
  $('s3').style.opacity = c01(win(t, 8.0, 0.4)).toFixed(3);
  $('const-stars').setAttribute('opacity', E.outQuad(win(t, 7.8, 0.5)).toFixed(3));
  Array.from($('cta').children).forEach((el, i) => { const p = E.outCubic(win(t, 8.2 + i * 0.3, 0.6)); el.style.opacity = p.toFixed(3); el.style.transform = 'translateY(' + lerp(60, 0, p).toFixed(2) + 'px)'; });
  // Scene 3 keeps breathing during the reading hold: slow zoom + pulsing constellation stars.
  const hold = win(t, 8, 4);
  $('constellation').setAttribute('transform', 'translate(540 540) scale(' + lerp(0.94, 1.06, E.inOutSine(hold)).toFixed(4) + ') translate(-540 -540)');
  $('const-stars').setAttribute('transform', 'translate(540 540) scale(' + lerp(0.94, 1.06, E.inOutSine(hold)).toFixed(4) + ') translate(-540 -540)');
  Array.from($('const-stars').children).forEach((c, i) => c.setAttribute('r', (8 + 5 * (0.5 + 0.5 * Math.sin(t * 4 + i * 1.3))).toFixed(2)));
  $('cta').style.transform = 'scale(' + lerp(1, 1.04, E.inOutSine(win(t, 9.6, 2.4))).toFixed(4) + ')';
  const pop = E.outBack(win(t, 9.1, 0.5));
  $('free').style.transform = 'scale(' + lerp(0.6, 1, pop).toFixed(4) + ')';
}
`;

export const PACKAGE = {
  schema: 'toolsondesk-authored@1',
  title: 'Noite das Estrelas (demo fictícia)',
  producer_skill: 'explainer-motion',
  width: 1080, height: 1920, fps: 30, duration_sec: 12,
  background: '#0B0626',
  styles, markup, script,
  scenes: [
    { id: 'abertura', start: 0, end: 4, purpose: 'Céu, planeta e título revelado' },
    { id: 'detalhes', start: 4, end: 8, purpose: 'Foto aprovada, órbitas e informações do evento' },
    { id: 'chamada', start: 8, end: 12, purpose: 'Constelação e chamada' },
  ],
};
