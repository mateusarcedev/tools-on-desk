import React, { useEffect, useRef, useState, useCallback } from 'react';
import { MotionComposition, MotionPreview } from '../../../types/creative';
import { Button } from '../../common/Button';
import { Icon } from '../../common/Icon';
import { CanvasDiagnostic, renderMotionCanvasFrame } from '../../../services/motionCanvasRenderer';
import { TauriService } from '../../../services/tauri';
import {
  DesktopRequiredError,
  MotionIssue,
  classifyMotionError,
  issueFromDesktopRequired,
} from '../../../services/motionPreviewErrors';
import { convertFileSrc } from '@tauri-apps/api/core';

interface MotionPlayerProps {
  composition: MotionComposition;
  onExportMp4?: () => void;
  onExportRemotion?: () => void;
  renderedVideoPath?: string | null;
  /** Authored package JSON: the engine preview is built from it (no canvas approximation). */
  authoredJson?: string;
}

export const MotionPlayer: React.FC<MotionPlayerProps> = ({
  composition,
  onExportMp4,
  onExportRemotion,
  renderedVideoPath,
  authoredJson,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [isPlaying, setIsPlaying] = useState<boolean>(false);
  const [currentTime, setCurrentTime] = useState<number>(0);
  const [renderError, setRenderError] = useState<string | null>(null);

  // Engine preview: the exact page the exporter renders, seeked by timeline time (stateless).
  type EngineState =
    | { status: 'idle' | 'loading' }
    | { status: 'ready'; preview: MotionPreview }
    | { status: 'failed'; issue: MotionIssue };
  const [engine, setEngine] = useState<EngineState>({ status: 'idle' });
  const [engineReady, setEngineReady] = useState(false);
  const [canvasDiagnostics, setCanvasDiagnostics] = useState<CanvasDiagnostic[]>([]);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const authoredSeekSequence = useRef(0);
  const pendingAuthoredSeek = useRef<{ requestId: number; frame: number; timeout: number } | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const [stageWidth, setStageWidth] = useState(0);

  const duration = composition.duration_sec || 5.0;
  const isLoop = true;

  useEffect(() => {
    if (renderedVideoPath) setIsPlaying(false);
  }, [renderedVideoPath]);

  // Animation frame loop
  const animFrameRef = useRef<number | null>(null);
  const lastTimestampRef = useRef<number | null>(null);

  // Render a single frame onto the canvas using shared Motion Canvas Renderer
  const renderFrame = useCallback(
    (timeSec: number) => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      if (authoredJson) {
        // No canvas approximation of authored code: only the sandboxed engine preview is shown.
        ctx.fillStyle = composition.background_color || '#0B0F10';
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        return;
      }
      try {
        const diagnostics = renderMotionCanvasFrame(ctx, composition, timeSec, canvas.width, canvas.height);
        setCanvasDiagnostics((previous) => {
          const key = (items: CanvasDiagnostic[]) => items.map((d) => `${d.layerId}:${d.kind}:${d.componentType}`).join('|');
          return key(previous) === key(diagnostics) ? previous : diagnostics;
        });
        setRenderError(null);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        ctx.fillStyle = '#0B0F10';
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        setRenderError((previous) => (previous === message ? previous : message));
        setIsPlaying(false);
      }
    },
    [composition, authoredJson]
  );

  // Playback tick
  const tick = useCallback(
    (timestamp: number) => {
      if (!lastTimestampRef.current) lastTimestampRef.current = timestamp;
      const deltaSec = (timestamp - lastTimestampRef.current) / 1000;
      lastTimestampRef.current = timestamp;

      setCurrentTime((prev) => {
        let next = prev + deltaSec;
        if (next >= duration) {
          if (isLoop) {
            next = 0;
          } else {
            setIsPlaying(false);
            return duration;
          }
        }
        return next;
      });

      animFrameRef.current = requestAnimationFrame(tick);
    },
    [duration, isLoop]
  );

  useEffect(() => {
    if (isPlaying) {
      lastTimestampRef.current = null;
      animFrameRef.current = requestAnimationFrame(tick);
    } else {
      if (animFrameRef.current) {
        cancelAnimationFrame(animFrameRef.current);
      }
    }
    return () => {
      if (animFrameRef.current) {
        cancelAnimationFrame(animFrameRef.current);
      }
    };
  }, [isPlaying, tick]);

  const engineActive = engine.status === 'ready' && engineReady && !renderedVideoPath;

  // A mounted iframe is not evidence of a working preview. The authored bridge must confirm that
  // its first composition frame completed; otherwise the user sees a bounded, explicit failure.
  useEffect(() => {
    if (renderedVideoPath || engine.status !== 'ready' || engineReady) return;
    const timeout = window.setTimeout(() => {
      setEngine({
        status: 'failed',
        issue: classifyMotionError('O preview não confirmou a inicialização e o primeiro frame em 12 segundos. Verifique erros do runtime MOTION/WebKitGTK e abra novamente o projeto.', 'preview'),
      });
      setEngineReady(false);
    }, 12_000);
    return () => window.clearTimeout(timeout);
  }, [engine.status, engineReady, renderedVideoPath]);

  // Build the exact exporter page whenever the composition changes (debounced, newest wins).
  useEffect(() => {
    if (renderedVideoPath) return;
    let cancelled = false;
    setEngineReady(false);
    setEngine({ status: 'loading' });
    const timer = setTimeout(async () => {
      try {
        const preview = await TauriService.getMotionPreview({
          composition_json: JSON.stringify(composition),
          output_filename: 'preview.mp4',
          format: 'mp4',
          quality: 'standard',
          ...(authoredJson ? { authored_json: authoredJson } : {}),
        });
        if (!cancelled) setEngine({ status: 'ready', preview });
      } catch (error) {
        if (cancelled) return;
        setEngine({
          status: 'failed',
          issue: error instanceof DesktopRequiredError
            ? issueFromDesktopRequired(error)
            : classifyMotionError(error, 'preview'),
        });
      }
    }, 400);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [composition, renderedVideoPath, authoredJson]);

  // Seek the engine page to a time. Calls are coalesced so the last requested time always wins and
  // the picture depends only on that time, never on how we got there.
  const seekState = useRef<{ busy: boolean; latest: number | null }>({ busy: false, latest: null });
  const seekEngine = useCallback(
    (timeSec: number) => {
      if (engine.status !== 'ready') return;
      if (authoredJson) {
        // Authored code runs in an opaque-origin iframe: seek by message, never by direct access.
        const { fps, durationSec } = engine.preview;
        const totalFrames = Math.max(1, Math.ceil(durationSec * fps));
        const frame = Math.min(totalFrames - 1, Math.max(0, Math.floor(timeSec * fps)));
        const target = iframeRef.current?.contentWindow;
        if (!target) {
          setEngine({ status: 'failed', issue: classifyMotionError('O iframe do preview autoral foi fechado durante a busca na timeline.', 'preview') });
          setEngineReady(false);
          return;
        }
        if (pendingAuthoredSeek.current) window.clearTimeout(pendingAuthoredSeek.current.timeout);
        const requestId = ++authoredSeekSequence.current;
        const timeout = window.setTimeout(() => {
          if (pendingAuthoredSeek.current?.requestId !== requestId) return;
          pendingAuthoredSeek.current = null;
          setEngine({ status: 'failed', issue: classifyMotionError(`O preview não confirmou o frame ${frame} solicitado pela timeline.`, 'preview') });
          setEngineReady(false);
        }, 5_000);
        pendingAuthoredSeek.current = { requestId, frame, timeout };
        target.postMessage({ type: 'motion-seek', requestId, state: { frame, time: frame / fps, progress: frame / totalFrames, fps, totalFrames, seed: 1 } }, '*');
        return;
      }
      const win = iframeRef.current?.contentWindow as (Window & {
        __onFrame__?: (state: unknown) => Promise<void>;
        __MOTION__?: unknown;
        __MOTION_STATE__?: { frame?: number };
      }) | null | undefined;
      if (!win || typeof win.__onFrame__ !== 'function') return;
      const { fps, durationSec } = engine.preview;
      const totalFrames = Math.max(1, Math.ceil(durationSec * fps));
      seekState.current.latest = timeSec;
      if (seekState.current.busy) return;
      const run = async () => {
        seekState.current.busy = true;
        try {
          while (seekState.current.latest !== null) {
            const t = seekState.current.latest;
            seekState.current.latest = null;
            const frame = Math.min(totalFrames - 1, Math.max(0, Math.floor(t * fps)));
            const state = { frame, time: frame / fps, progress: frame / totalFrames, fps, totalFrames, seed: 1 };
            win.__MOTION__ = state;
            await win.__onFrame__!(state);
            const rendered = win.__MOTION_STATE__;
            if (!rendered || Number(rendered.frame) !== frame) {
              throw new Error(`O runtime não confirmou a composição do frame ${frame}.`);
            }
          }
        } catch (error) {
          setEngine({ status: 'failed', issue: classifyMotionError(error, 'preview') });
          setEngineReady(false);
        } finally {
          seekState.current.busy = false;
        }
      };
      void run();
    },
    [engine, authoredJson],
  );

  useEffect(() => {
    if (!authoredJson) return;
    const onMessage = (e: MessageEvent) => {
      if (e.source !== iframeRef.current?.contentWindow || !e.data || typeof e.data !== 'object') return;
      if (e.data.type === 'motion-ready') {
        if (e.data.frame !== 0 || e.data.initialized !== true) {
          setEngine({ status: 'failed', issue: classifyMotionError('O preview autoral informou inicialização sem confirmar um primeiro frame válido.', 'preview') });
          setEngineReady(false);
          return;
        }
        setEngineReady(true);
      }
      if (e.data.type === 'motion-seeked') {
        const pending = pendingAuthoredSeek.current;
        if (!pending || e.data.requestId !== pending.requestId) return;
        window.clearTimeout(pending.timeout);
        pendingAuthoredSeek.current = null;
        if (Number(e.data.frame) !== pending.frame) {
          setEngine({ status: 'failed', issue: classifyMotionError(`O preview confirmou o frame ${String(e.data.frame)} quando a timeline pediu ${pending.frame}.`, 'preview') });
          setEngineReady(false);
        }
      }
      if (e.data.type === 'motion-error') {
        if (pendingAuthoredSeek.current && e.data.requestId !== undefined && e.data.requestId !== pendingAuthoredSeek.current.requestId) return;
        if (pendingAuthoredSeek.current) window.clearTimeout(pendingAuthoredSeek.current.timeout);
        pendingAuthoredSeek.current = null;
        setEngine({ status: 'failed', issue: classifyMotionError(String(e.data.message), 'preview') });
        setEngineReady(false);
      }
    };
    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, [authoredJson]);

  useEffect(() => () => {
    if (pendingAuthoredSeek.current) window.clearTimeout(pendingAuthoredSeek.current.timeout);
    pendingAuthoredSeek.current = null;
  }, []);

  const handleEngineLoad = useCallback(async () => {
    if (authoredJson) return; // readiness arrives by postMessage
    const win = iframeRef.current?.contentWindow as (Window & {
      __MOTION_READY__?: Promise<unknown>;
      __onFrame__?: (state: unknown) => Promise<void>;
      __MOTION__?: { frame?: number };
      __MOTION_STATE__?: { frame?: number };
    }) | null | undefined;
    try {
      if (!win) throw new Error('O iframe do preview MOTION não está disponível.');
      const callbackDeadline = Date.now() + 10_000;
      while ((!win.__MOTION_READY__ || typeof win.__onFrame__ !== 'function') && Date.now() < callbackDeadline) {
        await new Promise((resolve) => window.setTimeout(resolve, 50));
      }
      if (!win.__MOTION_READY__ || typeof win.__onFrame__ !== 'function') {
        throw new Error('O runtime MOTION não expôs os callbacks de inicialização e composição em 10 segundos.');
      }
      let readinessTimeout: number | undefined;
      try {
        await Promise.race([
          win.__MOTION_READY__,
          new Promise<never>((_, reject) => {
            readinessTimeout = window.setTimeout(() => reject(new Error('O runtime MOTION não concluiu a inicialização em 10 segundos.')), 10_000);
          }),
        ]);
      } finally {
        if (readinessTimeout !== undefined) window.clearTimeout(readinessTimeout);
      }
      const { fps, durationSec } = engine.status === 'ready' ? engine.preview : { fps: composition.fps, durationSec: duration };
      const totalFrames = Math.max(1, Math.ceil(durationSec * fps));
      const frame = 0;
      const state = { frame, time: 0, progress: 0, fps, totalFrames, seed: 1 };
      win.__MOTION__ = state;
      await win.__onFrame__(state);
      if (win.__MOTION_STATE__?.frame !== frame) {
        throw new Error('O runtime MOTION terminou sem confirmar o primeiro frame renderizado.');
      }
      setEngineReady(true);
    } catch (error) {
      setEngine({ status: 'failed', issue: classifyMotionError(error, 'preview') });
      setEngineReady(false);
    }
  }, [authoredJson, composition.fps, duration, engine]);

  useEffect(() => {
    if (engineActive) seekEngine(currentTime);
    else renderFrame(currentTime);
  }, [currentTime, renderFrame, seekEngine, engineActive]);

  // Fit the native-size engine page to the available width without changing its layout.
  useEffect(() => {
    const element = stageRef.current;
    if (!element) return;
    const measure = () => setStageWidth(element.clientWidth);
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [engine.status]);

  const togglePlay = () => {
    if (currentTime >= duration) {
      setCurrentTime(0);
    }
    setIsPlaying((prev) => !prev);
  };

  const handleRestart = () => {
    setCurrentTime(0);
    if (!isPlaying) {
      if (engineActive) seekEngine(0);
      else renderFrame(0);
    }
  };

  const formatTimecode = (sec: number) => {
    const mins = Math.floor(sec / 60);
    const secs = Math.floor(sec % 60);
    const ms = Math.floor((sec % 1) * 100);
    return `${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}.${ms.toString().padStart(2, '0')}`;
  };

  const authoredPreviewPending = Boolean(authoredJson) && engine.status !== 'failed' && !engineReady;
  const authoredPreviewFailed = Boolean(authoredJson) && engine.status === 'failed';

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        backgroundColor: '#0B0F10',
        borderRadius: 12,
        border: '1px solid var(--line)',
        overflow: 'hidden',
      }}
    >
      {/* Player Header / Metric bar */}
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          padding: '8px 16px',
          backgroundColor: 'var(--surface)',
          borderBottom: '1px solid var(--line)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span
            style={{
              width: 8,
              height: 8,
              borderRadius: '50%',
              backgroundColor: isPlaying ? 'var(--mint)' : 'var(--muted)',
            }}
          />
          <span style={{ fontSize: 13, fontWeight: 600, color: 'var(--fg)' }}>
            {composition.title || 'Motion Design Composition'}
          </span>
          <span
            style={{
              fontSize: 11,
              color: 'var(--muted)',
              fontFamily: 'var(--font-mono, monospace)',
            }}
          >
            {composition.width} × {composition.height} ({composition.fps} fps)
          </span>
        </div>

        <div style={{ display: 'flex', gap: 8 }}>
          {onExportRemotion && (
            <Button variant="ghost" size="sm" onClick={onExportRemotion}>
              Exportar TSX (Remotion)
            </Button>
          )}
          {onExportMp4 && (
            <Button variant="primary" size="sm" onClick={onExportMp4}>
              <Icon name="video" size={14} /> Renderizar MP4
            </Button>
          )}
        </div>
      </div>

      {/* The exported file is the authoritative preview after a MOTION render. */}
      <div
        style={{
          flex: 1,
          minHeight: 380,
          maxHeight: 520,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          backgroundColor: '#050708',
          position: 'relative',
          padding: 16,
        }}
      >
        {renderedVideoPath ? (
          <video
            key={renderedVideoPath}
            controls
            playsInline
            preload="metadata"
            src={convertFileSrc(renderedVideoPath)}
            style={{
              maxWidth: '100%',
              maxHeight: 480,
              aspectRatio: `${composition.width} / ${composition.height}`,
              objectFit: 'contain',
              borderRadius: 6,
              boxShadow: '0 8px 30px rgba(0,0,0,0.7)',
              border: '1px solid var(--line)',
              background: '#050708',
            }}
          />
        ) : (
          <>
            {engine.status === 'ready' && (
              <div
                ref={stageRef}
                data-testid="motion-engine-stage"
                style={{ width: '100%', display: engineActive ? 'flex' : 'none', justifyContent: 'center' }}
              >
                {(() => {
                  const { width, height } = engine.preview;
                  const scale = Math.min(Math.max((stageWidth || width) / width, 0.05), 480 / height, 2);
                  return (
                    <div style={{ width: width * scale, height: height * scale, boxShadow: '0 8px 30px rgba(0,0,0,0.7)', border: '1px solid var(--line)', borderRadius: 6, overflow: 'hidden' }}>
                      <iframe
                        ref={iframeRef}
                        title="Prévia do Motion Studio"
                        data-testid="motion-engine-frame"
                        sandbox={authoredJson ? 'allow-scripts' : 'allow-scripts allow-same-origin'}
                        srcDoc={engine.preview.html}
                        onLoad={handleEngineLoad}
                        style={{ width, height, border: 0, display: 'block', transformOrigin: '0 0', transform: `scale(${scale})`, background: '#0B0F10' }}
                      />
                    </div>
                  );
                })()}
              </div>
            )}
            <canvas
              ref={canvasRef}
              width={composition.width || 1080}
              height={composition.height || 1080}
              style={{
                display: engineActive || authoredJson ? 'none' : 'block',
                maxWidth: '100%',
                maxHeight: 480,
                objectFit: 'contain',
                borderRadius: 6,
                boxShadow: '0 8px 30px rgba(0,0,0,0.7)',
                border: '1px solid var(--line)',
              }}
            />
          </>
        )}
        {!renderedVideoPath && !authoredJson && (
          <span style={{ position: 'absolute', left: 24, bottom: 24, padding: '5px 8px', borderRadius: 6, background: 'rgba(11,15,16,.84)', color: 'var(--muted)', fontSize: 11 }}>
            {engineActive
              ? 'Prévia fiel · mesmo motor da exportação, posicionada pelo tempo da timeline.'
              : engine.status === 'loading'
                ? 'Gerando a prévia fiel com o motor do Motion Studio...'
                : 'Prévia aproximada (canvas) · o MP4 homologado aparece aqui após o MOTION renderizar.'}
          </span>
        )}
        {!renderedVideoPath && authoredPreviewPending && (
          <div
            role="status"
            data-testid="motion-preview-pending"
            style={{ position: 'absolute', inset: 16, display: 'grid', placeContent: 'center', gap: 8, padding: 24, border: '1px solid var(--line)', borderRadius: 8, backgroundColor: 'rgba(11, 15, 16, 0.96)', color: 'var(--fg)', textAlign: 'center' }}
          >
            <strong>Inicializando o preview autoral</strong>
            <span style={{ color: 'var(--muted)' }}>
              {engine.status === 'loading'
                ? 'Preparando o pacote autoral no runtime MOTION…'
                : 'Aguardando a primeira composição renderizada pelo runtime MOTION/WebKitGTK…'}
            </span>
          </div>
        )}
        {!renderedVideoPath && authoredPreviewFailed && engine.status === 'failed' && (
          <div
            role="alert"
            data-testid="motion-preview-authoring-error"
            style={{ position: 'absolute', inset: 16, display: 'grid', placeContent: 'center', gap: 8, padding: 24, border: '1px solid #EF4444', borderRadius: 8, backgroundColor: 'rgba(11, 15, 16, 0.97)', color: 'var(--fg)', textAlign: 'center' }}
          >
            <strong>O preview autoral não iniciou ou não confirmou o frame da timeline</strong>
            <span style={{ color: 'var(--muted)' }}>{engine.issue.message}{engine.issue.hint ? ` ${engine.issue.hint}` : ''}</span>
          </div>
        )}
        {renderError && (
          <div
            role="alert"
            style={{
              position: 'absolute',
              inset: 16,
              display: 'grid',
              placeContent: 'center',
              gap: 8,
              padding: 24,
              border: '1px solid var(--line)',
              borderRadius: 8,
              backgroundColor: 'rgba(11, 15, 16, 0.94)',
              color: 'var(--fg)',
              textAlign: 'center',
            }}
          >
            <strong>Prévia indisponível</strong>
            <span style={{ color: 'var(--muted)' }}>{renderError}</span>
          </div>
        )}
      </div>

      {!renderedVideoPath && engine.status === 'ready' && engine.preview.diagnostics.some((d) => d.message) && (
        <div
          role="note"
          data-testid="motion-preview-notes"
          style={{ padding: '8px 16px', background: 'var(--surface)', borderTop: '1px solid var(--line)', display: 'grid', gap: 4, fontSize: 12, color: 'var(--fg-dim)' }}
        >
          {engine.preview.diagnostics
            .filter((d) => d.message)
            .map((d, i) => (
              <div key={`${d.kind ?? d.code ?? 'note'}-${i}`} data-kind={d.kind ?? d.code}>
                ℹ {d.message}
              </div>
            ))}
        </div>
      )}

      {!renderedVideoPath && (engine.status === 'failed' || canvasDiagnostics.length > 0) && (
        <div
          role="status"
          data-testid="motion-preview-issue"
          style={{ padding: '10px 16px', background: 'var(--surface)', borderTop: '1px solid var(--line)', display: 'grid', gap: 4, fontSize: 12, color: 'var(--fg)' }}
        >
          {engine.status === 'failed' && (
            <div data-testid="motion-engine-issue" data-category={engine.issue.category}>
              <strong>{engine.issue.title}.</strong> {engine.issue.message}
              {engine.issue.hint ? ` ${engine.issue.hint}` : ''}
              {authoredJson
                ? ''
                : engine.issue.category !== 'desktop-required' && engine.issue.category !== 'runtime-unavailable'
                  ? ' Mostrando a prévia aproximada (canvas).'
                  : ' Mostrando a prévia aproximada (canvas), sem os componentes do MOTION Core.'}
            </div>
          )}
          {canvasDiagnostics.map((d) => (
            <div key={`${d.layerId}-${d.kind}`} data-testid="motion-canvas-diagnostic" data-kind={d.kind}>
              <strong>{d.kind === 'core' ? 'Prévia aproximada' : d.kind === 'missing_asset' ? 'Asset pendente' : 'Componente desconhecido'}:</strong> camada “{d.layerName}” — {d.message}
            </div>
          ))}
        </div>
      )}

      {!renderedVideoPath && <div
        style={{
          padding: '12px 16px',
          backgroundColor: 'var(--surface)',
          borderTop: '1px solid var(--line)',
          display: 'flex',
          flexDirection: 'column',
          gap: 10,
        }}
      >
        {/* Progress Slider */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <input
            type="range"
            min={0}
            max={duration}
            step={0.01}
            value={currentTime}
            onChange={(e) => {
              const val = parseFloat(e.target.value);
              setCurrentTime(val);
              if (engineActive) seekEngine(val);
              else renderFrame(val);
            }}
            style={{
              flex: 1,
              accentColor: 'var(--mint)',
              cursor: 'pointer',
            }}
          />
          <span
            style={{
              fontSize: 12,
              fontFamily: 'var(--font-mono, monospace)',
              color: 'var(--fg)',
              minWidth: 120,
              textAlign: 'right',
            }}
          >
            {formatTimecode(currentTime)} / {formatTimecode(duration)}
          </span>
        </div>

        {/* Buttons Row */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Button variant="secondary" size="sm" onClick={togglePlay}>
              <Icon name={isPlaying ? 'pause' : 'play'} size={14} />
              {isPlaying ? 'Pausar' : 'Reproduzir'}
            </Button>
            <Button variant="ghost" size="sm" onClick={handleRestart}>
              <Icon name="retry" size={14} /> Reiniciar
            </Button>
          </div>

          <div
            style={{
              fontSize: 11,
              color: 'var(--muted)',
              fontFamily: 'var(--font-mono, monospace)',
            }}
          >
            Preview de edição · Scene Graph do ToolsOnDesk
          </div>
        </div>
      </div>}
    </div>
  );
};
