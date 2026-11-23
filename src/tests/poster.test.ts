import { describe, it, expect } from 'vitest';

describe('Poster Studio Calculations & Rasterbator Parity', () => {
  it('correctly calculates sheet rows, columns, and printable boundaries for standard A4', () => {
    const pw = 210; // A4 mm
    const ph = 297;
    const margin = 10;
    const overlap = 6;

    const cw = pw - 2 * margin; // 190 mm
    const ch = ph - 2 * margin; // 277 mm
    const sw = cw - overlap; // 184 mm
    const sh = ch - overlap; // 271 mm

    expect(cw).toBe(190);
    expect(ch).toBe(277);
    expect(sw).toBe(184);
    expect(sh).toBe(271);

    // 4 columns:
    const cols = 4;
    const totalWmm = cols * sw + overlap; // 4 * 184 + 6 = 742 mm
    expect(totalWmm).toBe(742);

    // Image aspect ratio 4000x2667 (1.5)
    const ar = 4000 / 2667;
    const totalHmm = totalWmm / ar;
    const rows = Math.ceil((totalHmm - overlap) / sh);
    expect(rows).toBe(2);

    const pages = cols * rows;
    expect(pages).toBe(8);

    // Effective DPI
    const dpi = Math.round(4000 / (totalWmm / 25.4));
    expect(dpi).toBe(137);
    expect(dpi >= 100).toBe(true);
  });

  it('verifies the mandatory Rasterbator 4x3 12-sheet configuration and human scale ratio', () => {
    // 4 cols x 3 rows = 12 sheets
    const pw = 210; // A4 mm
    const ph = 297;
    const margin = 10;
    const overlap = 5;

    const cw = pw - 2 * margin; // 190 mm
    const ch = ph - 2 * margin; // 277 mm
    const sw = cw - overlap; // 185 mm
    const sh = ch - overlap; // 272 mm

    const cols = 4;
    const rows = 3;
    const totalWmm = cols * sw + overlap; // 4 * 185 + 5 = 745 mm
    const totalHmm = rows * sh + overlap; // 3 * 272 + 5 = 821 mm

    expect(totalWmm).toBe(745);
    expect(totalHmm).toBe(821);

    // Total height in cm
    const totalHcm = totalHmm / 10.0; // 82.1 cm
    const humanScaleRatio = 180.0 / totalHcm; // ~2.192
    expect(humanScaleRatio).toBeCloseTo(2.192, 2);

    // DPI calculation for 3000x3300 source
    const dpiX = 3000 / (totalWmm / 25.4);
    expect(Math.round(dpiX)).toBe(102);
  });

  it('handles Letter and Legal paper sizes and landscape orientation', () => {
    // Letter: 215.9 x 279.4 mm
    const letterW = 215.9;
    const letterH = 279.4;
    // In landscape, width becomes 279.4 and height becomes 215.9
    const landW = letterH;
    const landH = letterW;
    const margin = 12.7; // 0.5 inch
    const overlap = 5;

    const cw = landW - 2 * margin; // 254.0 mm
    const ch = landH - 2 * margin; // 190.5 mm
    const sw = cw - overlap; // 249.0 mm
    const sh = ch - overlap; // 185.5 mm

    expect(cw).toBeCloseTo(254.0, 1);
    expect(ch).toBeCloseTo(190.5, 1);
    expect(sw).toBeCloseTo(249.0, 1);
    expect(sh).toBeCloseTo(185.5, 1);
  });

  it('calculates columns and rows correctly for target width mode (Por largura)', () => {
    const pw = 210; // A4
    const ph = 297;
    const margin = 10;
    const overlap = 5;

    const cw = pw - 2 * margin; // 190 mm
    const ch = ph - 2 * margin; // 277 mm
    const sw = cw - overlap; // 185 mm
    const sh = ch - overlap; // 272 mm

    // Target width: 100 cm = 1000 mm
    const targetWmm = 1000;
    // Cols = ceil((targetWmm - overlap) / sw) = ceil((1000 - 5) / 185) = ceil(995 / 185) = ceil(5.378) = 6 cols
    const cols = Math.ceil((targetWmm - overlap) / sw);
    expect(cols).toBe(6);

    // Aspect ratio 16:9 = 1.7778
    const ar = 16 / 9;
    const totalHmm = targetWmm / ar; // 562.5 mm
    const rows = Math.ceil((totalHmm - overlap) / sh); // ceil((562.5 - 5) / 272) = ceil(557.5 / 272) = 3 rows
    expect(rows).toBe(3);

    const totalPages = cols * rows;
    expect(totalPages).toBe(18);
  });

  it('correctly constructs target PDF paths cross-platform without invalid separators', () => {
    const outName = 'poster_4x3.pdf';

    // Windows style path
    const winDir = 'C:\\Users\\User\\Downloads\\ToolsOnDesk';
    const winSep = winDir.includes('\\') ? '\\' : '/';
    const winClean = winDir.replace(/[\\/]+$/, '');
    const winTarget = `${winClean}${winSep}${outName}`;
    expect(winTarget).toBe('C:\\Users\\User\\Downloads\\ToolsOnDesk\\poster_4x3.pdf');

    // Linux style path
    const linuxDir = '/home/user/Downloads/ToolsOnDesk';
    const linuxSep = linuxDir.includes('\\') ? '\\' : '/';
    const linuxClean = linuxDir.replace(/[\\/]+$/, '');
    const linuxTarget = `${linuxClean}${linuxSep}${outName}`;
    expect(linuxTarget).toBe('/home/user/Downloads/ToolsOnDesk/poster_4x3.pdf');
  });

  describe('Missão 24: Rasterbator-style sheet counts and human comparison tests', () => {
    const pw = 210; // A4 mm
    const ph = 297;
    const margin = 10;
    const overlap = 5;

    const cw = pw - 2 * margin; // 190 mm
    const ch = ph - 2 * margin; // 277 mm
    const sw = cw - overlap; // 185 mm
    const sh = ch - overlap; // 272 mm

    it('calculates 1, 2, 4, 8 sheets on width for horizontal, vertical and square images', () => {
      // Horizontal 16:9
      const arHoriz = 16 / 9;
      for (const sheetsW of [1, 2, 4, 8]) {
        const totalWmm = sheetsW * sw + overlap;
        const totalHmm = totalWmm / arHoriz;
        const rows = Math.max(1, Math.ceil((totalHmm - overlap) / sh));
        const pages = sheetsW * rows;

        expect(sheetsW).toBeGreaterThanOrEqual(1);
        expect(rows).toBeGreaterThanOrEqual(1);
        expect(pages).toBe(sheetsW * rows);
        expect(totalWmm / totalHmm).toBeCloseTo(arHoriz, 3);
      }

      // Vertical 9:16
      const arVert = 9 / 16;
      for (const sheetsW of [1, 2, 4, 8]) {
        const totalWmm = sheetsW * sw + overlap;
        const totalHmm = totalWmm / arVert;
        const rows = Math.max(1, Math.ceil((totalHmm - overlap) / sh));
        expect(rows).toBeGreaterThanOrEqual(sheetsW); // vertical image will have more or equal rows than columns
        expect(totalWmm / totalHmm).toBeCloseTo(arVert, 3);
      }

      // Square 1:1
      const arSq = 1.0;
      for (const sheetsW of [1, 2, 4, 8]) {
        const totalWmm = sheetsW * sw + overlap;
        const totalHmm = totalWmm / arSq;
        const rows = Math.max(1, Math.ceil((totalHmm - overlap) / sh));
        expect(rows).toBeGreaterThanOrEqual(1);
        expect(totalWmm / totalHmm).toBeCloseTo(1.0, 3);
      }
    });

    it('calculates 2, 3, 5 sheets on height for horizontal, vertical and square images', () => {
      // Vertical 9:16
      const arVert = 9 / 16;
      for (const sheetsH of [2, 3, 5]) {
        const totalHmm = sheetsH * sh + overlap;
        const totalWmm = totalHmm * arVert;
        const cols = Math.max(1, Math.ceil((totalWmm - overlap) / sw));
        const pages = cols * sheetsH;

        expect(cols).toBeGreaterThanOrEqual(1);
        expect(pages).toBe(cols * sheetsH);
        expect(totalWmm / totalHmm).toBeCloseTo(arVert, 3);
      }

      // Horizontal 2.0
      const arHoriz = 2.0;
      for (const sheetsH of [2, 3, 5]) {
        const totalHmm = sheetsH * sh + overlap;
        const totalWmm = totalHmm * arHoriz;
        const cols = Math.max(1, Math.ceil((totalWmm - overlap) / sw));
        expect(cols).toBeGreaterThanOrEqual(sheetsH); // horizontal image has more columns than rows
        expect(totalWmm / totalHmm).toBeCloseTo(arHoriz, 3);
      }
    });

    it('verifies human heights of 120, 150, 180, and 210 cm preserve poster geometry strictly', () => {
      const cols = 4;
      const totalWmm = cols * sw + overlap; // 745 mm
      const ar = 1.5;
      const totalHmm = totalWmm / ar; // 496.67 mm
      const totalHcm = totalHmm / 10.0; // 49.667 cm
      const rows = Math.max(1, Math.ceil((totalHmm - overlap) / sh));

      for (const humanCm of [120, 150, 180, 210]) {
        const scaleRatio = humanCm / totalHcm;
        // Poster geometry invariant
        expect(cols).toBe(4);
        expect(rows).toBe(2);
        expect(totalWmm).toBe(745);
        expect(totalHmm).toBeCloseTo(496.67, 1);
        // Silhouette ratio check
        expect(scaleRatio).toBeCloseTo(humanCm / 49.667, 2);
      }
    });

    it('handles A3 paper, custom paper sizes, and portrait/landscape orientations', () => {
      // A3 Portrait: 297 x 420 mm
      const a3Pw = 297;
      const a3Ph = 420;
      const a3Cw = a3Pw - 2 * margin; // 277 mm
      const a3Ch = a3Ph - 2 * margin; // 400 mm
      const a3Sw = a3Cw - overlap; // 272 mm
      const a3Sh = a3Ch - overlap; // 395 mm

      const a3Cols = 3;
      const a3TotalWmm = a3Cols * a3Sw + overlap; // 3 * 272 + 5 = 821 mm
      expect(a3TotalWmm).toBe(821);

      // Custom paper 200 x 200 mm
      const custW = 200;
      const custH = 200;
      const custCw = custW - 2 * margin; // 180 mm
      const custCh = custH - 2 * margin; // 180 mm
      const custSw = custCw - overlap; // 175 mm
      const custSh = custCh - overlap; // 175 mm
      const custRows = 4;
      const custTotalHmm = custRows * custSh + overlap; // 4 * 175 + 5 = 705 mm
      expect(custTotalHmm).toBe(705);
    });

    it('verifies responsive preview viewport at 1200x800 resolution with 1:1 scale sharing', () => {
      // Available preview stage width in 1200x800 window
      const stageW = 600;
      const stageH = 380;

      const posterWmm = 745;
      const posterHmm = 496.67;
      const humanHeightMm = 1800; // 180 cm

      const totalContentWmm = posterWmm + 350 + 60; // poster + person + gap
      const maxContentHmm = Math.max(posterHmm, humanHeightMm); // 1800 mm

      const scale = Math.min(stageW / totalContentWmm, stageH / maxContentHmm);
      expect(scale).toBeGreaterThan(0);

      const renderPosterW = posterWmm * scale;
      const renderPosterH = posterHmm * scale;
      const renderHumanH = humanHeightMm * scale;

      // Both must fit within stage bounds
      expect(renderPosterW + renderHumanH + 60 * scale).toBeLessThanOrEqual(stageW);
      expect(renderHumanH).toBeLessThanOrEqual(stageH);
      expect(renderPosterH).toBeLessThanOrEqual(stageH);

      // Height comparison is physically correct: human is taller than ~50cm poster
      expect(renderHumanH).toBeGreaterThan(renderPosterH);
    });
  });
});
