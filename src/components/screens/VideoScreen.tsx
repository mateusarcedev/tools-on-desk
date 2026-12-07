import React, { useState, useEffect, useRef, useMemo } from 'react';
import { convertFileSrc, isTauri } from '@tauri-apps/api/core';
import { Icon } from '../common/Icon';
import { Button } from '../common/Button';
import { SegmentedControl } from '../common/SegmentedControl';
import { Switch } from '../common/Switch';
import { DropZone } from '../common/DropZone';
import { TauriService } from '../../services/tauri';
import { MediaInfo } from '../../types/audio';
import { VideoThumbnail } from '../../types/video';

interface VideoScreenProps {
  onShowToast: (msg: string, kind?: 'ok' | 'err' | 'warn') => void;
}

export const VideoScreen: React.FC<VideoScreenProps> = ({ onShowToast }) => {
  const [activeTool, setActiveTool] = useState('trim');
  const [files, setFiles] = useState<string[]>([]);
  const [mediaInfo, setMediaInfo] = useState<MediaInfo | null>(null);

  // Video Player state
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const timelineRef = useRef<HTMLDivElement | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [volume, setVolume] = useState(1);
  const [isMuted, setIsMuted] = useState(false);
  const [playbackError, setPlaybackError] = useState(false);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [zoomLevel, setZoomLevel] = useState<1 | 2 | 4>(1);

  // Filmstrip thumbnails
  const [thumbnails, setThumbnails] = useState<VideoThumbnail[]>([]);
  const [loadingThumbnails, setLoadingThumbnails] = useState(false);
  const [draggingMarker, setDraggingMarker] = useState<'in' | 'out' | 'playhead' | null>(null);

  // Conversion options
  const [format, setFormat] = useState('MP4');
  const [codec, setCodec] = useState('H.264 (AVC)');
  const [resolution, setResolution] = useState('1080p');
  const [crf, setCrf] = useState(23);
  const [mute, setMute] = useState(false);

  // Compression options
  const [compressPreset, setCompressPreset] = useState('Equilibrado');

  // Extract Audio options
  const [audioFormat, setAudioFormat] = useState('MP3');
  const [audioBitrate, setAudioBitrate] = useState('320 kbps');

  // Trim options
  const [trimStart, setTrimStart] = useState(0);
  const [trimEnd, setTrimEnd] = useState(10);
  const [fastTrim, setFastTrim] = useState(true);

  // Frame Extract options
  const [frameTimestamp, setFrameTimestamp] = useState(1.0);
  const [frameFormat, setFrameFormat] = useState('JPG');

  const [processing, setProcessing] = useState(false);

  const tools = [
    { id: 'trim', label: 'Cortar trecho' },
    { id: 'convert', label: 'Converter' },
    { id: 'compress', label: 'Comprimir' },
    { id: 'extract', label: 'Extrair áudio' },
    { id: 'frames', label: 'Extrair frame' },
  ];

  const primaryFile = files[0] || '';
  const primaryName = primaryFile
    ? primaryFile.replace(/\\/g, '/').split('/').pop() || primaryFile
    : 'Nenhum vídeo carregado';

  const videoSrc = useMemo(() => {
    if (!primaryFile) return '';
    try {
      return isTauri() ? convertFileSrc(primaryFile) : primaryFile;
    } catch {
      return primaryFile;
    }
  }, [primaryFile]);

  // Load media info and generate thumbnails whenever primaryFile changes
  useEffect(() => {
    if (primaryFile) {
      setPlaybackError(false);
      setIsPlaying(false);
      setCurrentTime(0);
      setThumbnails([]);

      TauriService.probeMedia(primaryFile)
        .then((info) => {
          setMediaInfo(info);
          const dur = info.durationSeconds > 0 ? info.durationSeconds : 10;
          setDuration(dur);
          setTrimStart(0);
          setTrimEnd(dur);
          setFrameTimestamp(Math.min(1.0, dur / 2));

          // Generate thumbnails in background
          setLoadingThumbnails(true);
          TauriService.generateVideoThumbnails(primaryFile, 12)
            .then((thumbs) => {
              setThumbnails(thumbs);
            })
            .catch(() => {
              setThumbnails([]);
            })
            .finally(() => {
              setLoadingThumbnails(false);
            });
        })
        .catch(() => {
          setMediaInfo(null);
          setDuration(0);
        });
    } else {
      setMediaInfo(null);
      setDuration(0);
      setThumbnails([]);
    }
  }, [primaryFile]);

  // Keyboard shortcuts
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      const tag = target?.tagName?.toLowerCase();
      if (tag === 'input' || tag === 'textarea' || tag === 'select') return;

      if (e.code === 'Space') {
        e.preventDefault();
        togglePlay();
      } else if (e.code === 'ArrowLeft') {
        e.preventDefault();
        seekRelative(e.shiftKey ? -5 : -1);
      } else if (e.code === 'ArrowRight') {
        e.preventDefault();
        seekRelative(e.shiftKey ? 5 : 1);
      } else if (e.key === 'i' || e.key === 'I') {
        e.preventDefault();
        handleSetIn();
      } else if (e.key === 'o' || e.key === 'O') {
        e.preventDefault();
        handleSetOut();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [currentTime, duration, trimStart, trimEnd, isPlaying]);

  // Marker drag listener
  useEffect(() => {
    if (!draggingMarker) return;

    const handleMouseMove = (e: MouseEvent) => {
      if (!timelineRef.current || duration <= 0) return;
      const rect = timelineRef.current.getBoundingClientRect();
      const clientX = Math.max(rect.left, Math.min(rect.right, e.clientX));
      const posRatio = (clientX - rect.left) / rect.width;
      const newTime = Math.max(0, Math.min(duration, posRatio * duration));

      if (draggingMarker === 'in') {
        const validIn = Math.min(newTime, Math.max(0, trimEnd - 0.1));
        setTrimStart(parseFloat(validIn.toFixed(2)));
      } else if (draggingMarker === 'out') {
        const validOut = Math.max(newTime, Math.min(duration, trimStart + 0.1));
        setTrimEnd(parseFloat(validOut.toFixed(2)));
      } else if (draggingMarker === 'playhead') {
        seekTo(newTime);
      }
    };

    const handleMouseUp = () => {
      setDraggingMarker(null);
    };

    window.addEventListener('mousemove', handleMouseMove);
    window.addEventListener('mouseup', handleMouseUp);
    return () => {
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
    };
  }, [draggingMarker, duration, trimStart, trimEnd]);

  const togglePlay = () => {
    const video = videoRef.current;
    if (!video) return;

    if (video.paused || video.ended) {
      video.play().catch(() => {});
      setIsPlaying(true);
    } else {
      video.pause();
      setIsPlaying(false);
    }
  };

  const seekTo = (seconds: number) => {
    const video = videoRef.current;
    const clamped = Math.max(0, Math.min(duration || 1, seconds));
    if (video) {
      video.currentTime = clamped;
    }
    setCurrentTime(clamped);
  };

  const seekRelative = (delta: number) => {
    seekTo(currentTime + delta);
  };

  const handleSetIn = () => {
    const newIn = Math.min(currentTime, Math.max(0, trimEnd - 0.1));
    setTrimStart(parseFloat(newIn.toFixed(2)));
    onShowToast(`In marcado em ${formatTime(newIn, true)}`);
  };

  const handleSetOut = () => {
    const newOut = Math.max(currentTime, Math.min(duration || 9999, trimStart + 0.1));
    setTrimEnd(parseFloat(newOut.toFixed(2)));
    onShowToast(`Out marcado em ${formatTime(newOut, true)}`);
  };

  const handleGoToIn = () => {
    seekTo(trimStart);
  };

  const handleGoToOut = () => {
    seekTo(trimEnd);
  };

  const handleTimelineClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!timelineRef.current || duration <= 0) return;
    const rect = timelineRef.current.getBoundingClientRect();
    const posRatio = (e.clientX - rect.left) / rect.width;
    const newTime = Math.max(0, Math.min(duration, posRatio * duration));
    seekTo(newTime);
  };

  const toggleMute = () => {
    const video = videoRef.current;
    if (!video) return;
    const nextMuted = !isMuted;
    video.muted = nextMuted;
    setIsMuted(nextMuted);
  };

  const handleVolumeChange = (newVol: number) => {
    const video = videoRef.current;
    setVolume(newVol);
    if (video) {
      video.volume = newVol;
      if (newVol > 0 && isMuted) {
        video.muted = false;
        setIsMuted(false);
      }
    }
  };

  const toggleFullscreen = () => {
    const video = videoRef.current;
    if (!video) return;
    if (!document.fullscreenElement) {
      video.requestFullscreen?.().catch(() => {});
      setIsFullscreen(true);
    } else {
      document.exitFullscreen?.().catch(() => {});
      setIsFullscreen(false);
    }
  };

  const formatTime = (secs: number, withDecimals: boolean = false) => {
    if (isNaN(secs) || secs < 0) secs = 0;
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = Math.floor(secs % 60);
    const ms = Math.floor((secs % 1) * 10);
    const mm = m < 10 ? `0${m}` : `${m}`;
    const ss = s < 10 ? `0${s}` : `${s}`;
    if (h > 0) {
      const hh = h < 10 ? `0${h}` : `${h}`;
      return withDecimals ? `${hh}:${mm}:${ss}.${ms}` : `${hh}:${mm}:${ss}`;
    }
    return withDecimals ? `${mm}:${ss}.${ms}` : `${mm}:${ss}`;
  };

  const handleSelectFiles = async () => {
    const selected = await TauriService.selectFiles({
      multiple: true,
      extensions: ['mp4', 'mkv', 'mov', 'webm', 'avi', 'm4v'],
      title: 'Selecionar vídeos',
    });
    if (selected.length > 0) {
      setFiles((prev) => [...prev, ...selected]);
      onShowToast(`${selected.length} vídeo(s) adicionado(s)`);
    }
  };

  const handleRun = async () => {
    if (files.length === 0) {
      onShowToast('Adicione ao menos um vídeo para processar', 'warn');
      return;
    }

    setProcessing(true);
    try {
      if (activeTool === 'trim') {
        await TauriService.startVideoTrim({
          inputPath: primaryFile,
          startSeconds: trimStart,
          endSeconds: trimEnd,
          fastCopy: fastTrim,
        });
        onShowToast(`Corte de vídeo enfileirado! (Ctrl+J)`);
      } else if (activeTool === 'convert') {
        const vCodec = codec.includes('H.265')
          ? 'h265'
          : codec.includes('VP9')
          ? 'vp9'
          : 'h264';

        for (const f of files) {
          await TauriService.startVideoConvert({
            inputPath: f,
            format: format.toLowerCase(),
            videoCodec: vCodec,
            resolution: resolution === 'Original' ? undefined : resolution,
            crf,
            muteAudio: mute,
          });
        }
        onShowToast(`${files.length} conversão(ões) de vídeo enfileirada(s)! (Ctrl+J)`);
      } else if (activeTool === 'compress') {
        const presetCode =
          compressPreset === 'Qualidade alta'
            ? 'high'
            : compressPreset === 'Arquivo menor'
            ? 'small'
            : 'balanced';

        for (const f of files) {
          await TauriService.startVideoCompress({
            inputPath: f,
            preset: presetCode,
            crf,
            targetResolution: resolution === 'Original' ? undefined : resolution,
          });
        }
        onShowToast(`${files.length} compressão(ões) de vídeo iniciada(s)! (Ctrl+J)`);
      } else if (activeTool === 'extract') {
        const brNum = parseInt(audioBitrate.split(' ')[0], 10) || 320;
        for (const f of files) {
          await TauriService.startVideoExtractAudio({
            inputPath: f,
            format: audioFormat.toLowerCase(),
            bitrateKbps: brNum,
          });
        }
        onShowToast(`Extração de áudio iniciada para ${files.length} vídeo(s)! (Ctrl+J)`);
      } else if (activeTool === 'frames') {
        await TauriService.startVideoExtractFrame({
          inputPath: primaryFile,
          timestampSeconds: frameTimestamp,
          format: frameFormat.toLowerCase(),
        });
        onShowToast(`Extração de frame iniciada! (Ctrl+J)`);
      }
    } catch (err: any) {
      onShowToast(`Erro ao iniciar processamento: ${err}`, 'err');
    } finally {
      setProcessing(false);
    }
  };

  const vStream = mediaInfo?.videoStreams?.[0];
  const aStream = mediaInfo?.audioStreams?.[0];
  const fileSizeMb = mediaInfo?.sizeBytes
    ? (mediaInfo.sizeBytes / (1024 * 1024)).toFixed(1)
    : null;

  const inPercent = duration > 0 ? (trimStart / duration) * 100 : 0;
  const outPercent = duration > 0 ? (trimEnd / duration) * 100 : 100;
  const playheadPercent = duration > 0 ? (currentTime / duration) * 100 : 0;
  const trimDuration = Math.max(0, trimEnd - trimStart);

  return (
    <div
      style={{
        flex: 1,
        display: 'flex',
        flexDirection: 'column',
        overflow: 'hidden',
        background: 'var(--bg)',
      }}
    >
      {/* Top Toolbar */}
      <div
        style={{
          height: 48,
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '0 24px',
          borderBottom: '1px solid var(--line)',
          background: 'var(--bg-soft)',
        }}
      >
        <div style={{ display: 'flex', gap: 6 }}>
          {tools.map((t) => {
            const isSelected = activeTool === t.id;
            return (
              <button
                key={t.id}
                onClick={() => setActiveTool(t.id)}
                style={{
                  height: 30,
                  padding: '0 12px',
                  borderRadius: 7,
                  border: isSelected ? '1px solid var(--mint-edge)' : '1px solid transparent',
                  background: isSelected ? 'var(--mint-dim)' : 'transparent',
                  color: isSelected ? 'var(--mint)' : 'var(--fg-dim)',
                  fontSize: '12.5px',
                  fontWeight: 500,
                  cursor: 'pointer',
                  transition: 'all 0.15s ease',
                }}
              >
                {t.label}
              </button>
            );
          })}
        </div>

        {files.length > 0 && (
          <Button size="sm" variant="ghost" onClick={() => setFiles([])}>
            Limpar lista ({files.length})
          </Button>
        )}
      </div>

      <div
        style={{
          flex: 1,
          overflowY: 'auto',
          padding: 24,
          maxWidth: 960,
          margin: '0 auto',
          width: '100%',
          display: 'flex',
          flexDirection: 'column',
          gap: 20,
        }}
      >
        <DropZone
          onFilesSelected={(fl) => {
            const names = Array.from(fl).map((f) => (f as any).path || f.name);
            setFiles((prev) => [...prev, ...names]);
            onShowToast(`${names.length} vídeo(s) adicionado(s)`);
          }}
          accept="video/*"
          title="Arraste vídeos aqui para reproduzir, cortar ou converter"
          subtitle="Suporta MP4, MOV, MKV, WEBM, AVI e M4V"
        />

        <div style={{ display: 'flex', justifyContent: 'flex-start', gap: 10 }}>
          <Button size="sm" variant="ghost" onClick={handleSelectFiles}>
            Selecionar arquivos do disco...
          </Button>
        </div>

        {/* Video Player & Technical Info */}
        <div
          style={{
            background: 'var(--surface)',
            border: '1px solid var(--line)',
            borderRadius: 12,
            padding: 16,
            display: 'flex',
            flexDirection: 'column',
            gap: 12,
          }}
        >
          {/* Header Metadata */}
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8, fontSize: '13px' }}>
            <span style={{ fontWeight: 500, color: 'var(--fg)' }}>
              {primaryName}
            </span>
            <span style={{ fontFamily: 'var(--mono)', fontSize: '11px', color: 'var(--fg-faint)' }}>
              {mediaInfo && vStream
                ? `${vStream.width}×${vStream.height} · ${Math.round(vStream.fps)} fps · ${vStream.codecName.toUpperCase()} · ${aStream ? aStream.codecName.toUpperCase() : 'Sem áudio'}${fileSizeMb ? ` · ${fileSizeMb} MB` : ''} · ${formatTime(duration)}`
                : 'Nenhum vídeo carregado'}
            </span>
          </div>

          {/* Video Visualizer Container */}
          <div
            style={{
              position: 'relative',
              background: '#050708',
              borderRadius: 8,
              border: '1px solid var(--line)',
              minHeight: 220,
              maxHeight: 380,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              overflow: 'hidden',
            }}
          >
            {primaryFile ? (
              <>
                <video
                  ref={videoRef}
                  src={videoSrc}
                  playsInline
                  preload="metadata"
                  onTimeUpdate={() => {
                    if (videoRef.current) {
                      setCurrentTime(videoRef.current.currentTime);
                    }
                  }}
                  onLoadedMetadata={() => {
                    if (videoRef.current) {
                      const dur = videoRef.current.duration;
                      if (!isNaN(dur) && dur > 0) {
                        setDuration(dur);
                        if (trimEnd <= 0 || trimEnd > dur) {
                          setTrimEnd(dur);
                        }
                      }
                    }
                  }}
                  onPlay={() => setIsPlaying(true)}
                  onPause={() => setIsPlaying(false)}
                  onEnded={() => setIsPlaying(false)}
                  onError={() => {
                    setPlaybackError(true);
                  }}
                  style={{
                    maxWidth: '100%',
                    maxHeight: 380,
                    width: 'auto',
                    height: 'auto',
                    objectFit: 'contain',
                    display: playbackError ? 'none' : 'block',
                  }}
                />

                {/* Unsupported Codec Fallback Banner */}
                {playbackError && (
                  <div
                    style={{
                      padding: 24,
                      textAlign: 'center',
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                      gap: 10,
                      maxWidth: 480,
                    }}
                  >
                    <Icon name="alert" size={28} style={{ color: '#F59E0B' }} />
                    <strong style={{ fontSize: '13px', color: 'var(--fg)' }}>
                      Contêiner ou codec de reprodução não suportado diretamente pelo visualizador nativo
                    </strong>
                    <p style={{ fontSize: '12px', color: 'var(--fg-dim)', margin: 0, lineHeight: 1.5 }}>
                      O navegador do sistema não decodifica este contêiner ou codec (ex: MKV, HEVC ou perfil restrito) em tempo real.
                      Você ainda pode cortar ou converter o arquivo com total precisão: utilize a linha do tempo ou campos abaixo, ou converta para MP4 (H.264) na aba Converter.
                    </p>
                  </div>
                )}
              </>
            ) : (
              <div
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  gap: 8,
                  color: 'var(--fg-dim)',
                }}
              >
                <Icon name="video" size={40} style={{ opacity: 0.35 }} />
                <span style={{ fontSize: '12px' }}>Nenhum vídeo carregado</span>
              </div>
            )}
          </div>

          {/* Player Transport Controls */}
          {primaryFile && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 12,
                padding: '6px 4px',
                borderTop: '1px solid var(--line)',
                flexWrap: 'wrap',
              }}
            >
              {/* Playback Buttons */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={togglePlay}
                  title="Reproduzir / Pausar (Espaço)"
                  disabled={playbackError}
                >
                  <Icon name={isPlaying ? 'pause' : 'play'} size={15} />
                </Button>

                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => seekRelative(-5)}
                  title="Retroceder 5 segundos (Seta Esquerda)"
                >
                  -5s
                </Button>

                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => seekRelative(5)}
                  title="Avançar 5 segundos (Seta Direita)"
                >
                  +5s
                </Button>

                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => seekRelative(-0.1)}
                  title="Retroceder 1 frame"
                >
                  ◀
                </Button>

                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => seekRelative(0.1)}
                  title="Avançar 1 frame"
                >
                  ▶
                </Button>

                {/* Time Readout */}
                <span
                  style={{
                    fontFamily: 'var(--mono)',
                    fontSize: '12px',
                    color: 'var(--fg)',
                    marginLeft: 6,
                  }}
                >
                  {formatTime(currentTime, true)} / {formatTime(duration, false)}
                </span>
              </div>

              {/* Volume & Fullscreen */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <button
                  onClick={toggleMute}
                  title={isMuted ? 'Ativar som' : 'Silenciar'}
                  style={{
                    background: 'transparent',
                    border: 'none',
                    color: isMuted ? 'var(--fg-dim)' : 'var(--fg)',
                    cursor: 'pointer',
                    display: 'flex',
                    alignItems: 'center',
                    padding: 4,
                  }}
                >
                  <Icon name={isMuted || volume === 0 ? 'volumeX' : 'volume'} size={16} />
                </button>

                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  value={isMuted ? 0 : volume}
                  onChange={(e) => handleVolumeChange(parseFloat(e.target.value))}
                  style={{
                    width: 70,
                    accentColor: 'var(--mint)',
                    cursor: 'pointer',
                  }}
                  title={`Volume: ${Math.round((isMuted ? 0 : volume) * 100)}%`}
                />

                <Button
                  size="sm"
                  variant="ghost"
                  onClick={toggleFullscreen}
                  title="Tela cheia"
                  disabled={playbackError}
                >
                  <Icon name={isFullscreen ? 'minimize' : 'maximize'} size={15} />
                </Button>
              </div>
            </div>
          )}

          {/* Interactive Visual Timeline */}
          {primaryFile && duration > 0 && (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
                marginTop: 6,
              }}
            >
              {/* Timeline Header with In/Out Actions & Zoom */}
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  fontSize: '11.5px',
                  flexWrap: 'wrap',
                  gap: 8,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <Button size="sm" variant="ghost" onClick={handleSetIn} title="Marcar In [I]">
                    Marcar In [I]
                  </Button>
                  <Button size="sm" variant="ghost" onClick={handleSetOut} title="Marcar Out [O]">
                    Marcar Out [O]
                  </Button>
                  <Button size="sm" variant="ghost" onClick={handleGoToIn} title="Ir para In">
                    Ir para In
                  </Button>
                  <Button size="sm" variant="ghost" onClick={handleGoToOut} title="Ir para Out">
                    Ir para Out
                  </Button>
                </div>

                <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                  <span
                    style={{
                      fontFamily: 'var(--mono)',
                      fontSize: '11px',
                      color: 'var(--mint)',
                      background: 'var(--mint-dim)',
                      padding: '2px 8px',
                      borderRadius: 4,
                      border: '1px solid var(--mint-edge)',
                    }}
                  >
                    Corte: {formatTime(trimDuration, true)} ({trimStart.toFixed(1)}s → {trimEnd.toFixed(1)}s)
                  </span>

                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <span style={{ color: 'var(--fg-dim)', fontSize: '11px' }}>Zoom:</span>
                    {([1, 2, 4] as const).map((z) => (
                      <button
                        key={z}
                        onClick={() => setZoomLevel(z)}
                        style={{
                          height: 22,
                          padding: '0 6px',
                          borderRadius: 4,
                          fontSize: '11px',
                          fontFamily: 'var(--mono)',
                          border: zoomLevel === z ? '1px solid var(--mint-edge)' : '1px solid var(--line)',
                          background: zoomLevel === z ? 'var(--mint-dim)' : 'transparent',
                          color: zoomLevel === z ? 'var(--mint)' : 'var(--fg-dim)',
                          cursor: 'pointer',
                        }}
                      >
                        {z}x
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Scrollable Timeline Viewport */}
              <div
                style={{
                  overflowX: zoomLevel > 1 ? 'auto' : 'hidden',
                  borderRadius: 6,
                  border: '1px solid var(--line)',
                  background: '#000000',
                  padding: 2,
                }}
              >
                <div
                  ref={timelineRef}
                  onClick={handleTimelineClick}
                  style={{
                    position: 'relative',
                    height: 54,
                    width: `${zoomLevel * 100}%`,
                    cursor: 'pointer',
                    userSelect: 'none',
                    overflow: 'hidden',
                    display: 'flex',
                  }}
                >
                  {/* Filmstrip Thumbnails Track */}
                  <div
                    style={{
                      position: 'absolute',
                      inset: 0,
                      display: 'flex',
                      width: '100%',
                      height: '100%',
                    }}
                  >
                    {thumbnails.length > 0 ? (
                      thumbnails.map((t, idx) => (
                        <div
                          key={idx}
                          style={{
                            flex: 1,
                            height: '100%',
                            backgroundImage: `url(${t.dataUrl})`,
                            backgroundSize: 'cover',
                            backgroundPosition: 'center',
                            borderRight: '1px solid rgba(255,255,255,0.06)',
                          }}
                        />
                      ))
                    ) : (
                      <div
                        style={{
                          flex: 1,
                          height: '100%',
                          background: loadingThumbnails
                            ? 'linear-gradient(90deg, #141A1C 0%, #1e2629 50%, #141A1C 100%)'
                            : '#141A1C',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          color: 'var(--fg-dim)',
                          fontSize: '11px',
                        }}
                      >
                        {loadingThumbnails ? 'Gerando miniaturas da timeline...' : 'Timeline'}
                      </div>
                    )}
                  </div>

                  {/* Left Scrim (outside In) */}
                  <div
                    style={{
                      position: 'absolute',
                      left: 0,
                      top: 0,
                      bottom: 0,
                      width: `${inPercent}%`,
                      background: 'rgba(0, 0, 0, 0.65)',
                      pointerEvents: 'none',
                    }}
                  />

                  {/* Selected Range Highlight (Between In and Out) */}
                  <div
                    style={{
                      position: 'absolute',
                      left: `${inPercent}%`,
                      width: `${Math.max(0, outPercent - inPercent)}%`,
                      top: 0,
                      bottom: 0,
                      background: 'rgba(21, 245, 186, 0.18)',
                      borderTop: '2px solid var(--mint)',
                      borderBottom: '2px solid var(--mint)',
                      pointerEvents: 'none',
                    }}
                  />

                  {/* Right Scrim (outside Out) */}
                  <div
                    style={{
                      position: 'absolute',
                      left: `${outPercent}%`,
                      right: 0,
                      top: 0,
                      bottom: 0,
                      background: 'rgba(0, 0, 0, 0.65)',
                      pointerEvents: 'none',
                    }}
                  />

                  {/* In Marker Handle */}
                  <div
                    onMouseDown={(e) => {
                      e.stopPropagation();
                      setDraggingMarker('in');
                    }}
                    style={{
                      position: 'absolute',
                      left: `${inPercent}%`,
                      top: 0,
                      bottom: 0,
                      width: 14,
                      marginLeft: -7,
                      cursor: 'ew-resize',
                      zIndex: 10,
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                    }}
                    title={`In: ${formatTime(trimStart, true)} (arraste para ajustar)`}
                  >
                    <div
                      style={{
                        width: 12,
                        height: 14,
                        background: 'var(--mint)',
                        borderRadius: '2px 2px 0 0',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        fontSize: '8px',
                        fontWeight: 700,
                        color: '#000',
                      }}
                    >
                      [
                    </div>
                    <div style={{ width: 2, flex: 1, background: 'var(--mint)' }} />
                  </div>

                  {/* Out Marker Handle */}
                  <div
                    onMouseDown={(e) => {
                      e.stopPropagation();
                      setDraggingMarker('out');
                    }}
                    style={{
                      position: 'absolute',
                      left: `${outPercent}%`,
                      top: 0,
                      bottom: 0,
                      width: 14,
                      marginLeft: -7,
                      cursor: 'ew-resize',
                      zIndex: 10,
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                    }}
                    title={`Out: ${formatTime(trimEnd, true)} (arraste para ajustar)`}
                  >
                    <div
                      style={{
                        width: 12,
                        height: 14,
                        background: 'var(--mint)',
                        borderRadius: '2px 2px 0 0',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        fontSize: '8px',
                        fontWeight: 700,
                        color: '#000',
                      }}
                    >
                      ]
                    </div>
                    <div style={{ width: 2, flex: 1, background: 'var(--mint)' }} />
                  </div>

                  {/* Playhead Scrubber */}
                  <div
                    onMouseDown={(e) => {
                      e.stopPropagation();
                      setDraggingMarker('playhead');
                    }}
                    style={{
                      position: 'absolute',
                      left: `${playheadPercent}%`,
                      top: 0,
                      bottom: 0,
                      width: 12,
                      marginLeft: -6,
                      cursor: 'ew-resize',
                      zIndex: 15,
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                    }}
                    title={`Posição: ${formatTime(currentTime, true)}`}
                  >
                    <div
                      style={{
                        width: 0,
                        height: 0,
                        borderLeft: '5px solid transparent',
                        borderRight: '5px solid transparent',
                        borderTop: '6px solid #ffffff',
                      }}
                    />
                    <div style={{ width: 2, flex: 1, background: '#ffffff', boxShadow: '0 0 3px rgba(0,0,0,0.8)' }} />
                  </div>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Settings Box */}
        <div
          style={{
            background: 'var(--bg-soft)',
            border: '1px solid var(--line)',
            borderRadius: 12,
            padding: 20,
            display: 'flex',
            flexDirection: 'column',
            gap: 16,
          }}
        >
          {activeTool === 'trim' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 14 }}>
                <div>
                  <label style={{ fontSize: '11px', color: 'var(--fg-dim)', display: 'block', marginBottom: 4 }}>
                    Ponto inicial (segundos)
                  </label>
                  <input
                    type="number"
                    min={0}
                    max={trimEnd - 0.1}
                    step={0.1}
                    value={trimStart}
                    onChange={(e) => setTrimStart(Math.max(0, parseFloat(e.target.value) || 0))}
                    style={{
                      width: '100%',
                      background: 'var(--surface)',
                      border: '1px solid var(--line)',
                      color: 'var(--fg)',
                      padding: '6px 10px',
                      borderRadius: 6,
                      fontFamily: 'var(--mono)',
                      fontSize: '13px',
                    }}
                  />
                </div>

                <div>
                  <label style={{ fontSize: '11px', color: 'var(--fg-dim)', display: 'block', marginBottom: 4 }}>
                    Ponto final (segundos)
                  </label>
                  <input
                    type="number"
                    min={trimStart + 0.1}
                    max={duration || 9999}
                    step={0.1}
                    value={trimEnd}
                    onChange={(e) => setTrimEnd(Math.max(trimStart + 0.1, parseFloat(e.target.value) || (trimStart + 1)))}
                    style={{
                      width: '100%',
                      background: 'var(--surface)',
                      border: '1px solid var(--line)',
                      color: 'var(--fg)',
                      padding: '6px 10px',
                      borderRadius: 6,
                      fontFamily: 'var(--mono)',
                      fontSize: '13px',
                    }}
                  />
                </div>
              </div>

              <div
                style={{
                  background: 'var(--surface)',
                  padding: 12,
                  borderRadius: 8,
                  border: '1px solid var(--line)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 8,
                }}
              >
                <Switch
                  label="Corte rápido sem recodificação (-c copy)"
                  desc={
                    fastTrim
                      ? 'Stream copy instantâneo. O corte se alinha ao keyframe (I-frame) mais próximo sem reprocessar vídeo ou áudio.'
                      : 'Recodificação milimétrica quadro a quadro (H.264/AAC via FFmpeg).'
                  }
                  checked={fastTrim}
                  onChange={setFastTrim}
                />
              </div>
            </div>
          )}

          {activeTool === 'convert' && (
            <>
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(200px, 1fr))', gap: 14 }}>
                <div>
                  <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                    Contêiner de saída
                  </label>
                  <SegmentedControl
                    options={['MP4', 'MKV', 'WEBM']}
                    value={format}
                    onChange={setFormat}
                    size="sm"
                  />
                </div>

                <div>
                  <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                    Codec de vídeo
                  </label>
                  <SegmentedControl
                    options={['H.264 (AVC)', 'H.265 (HEVC)', 'VP9']}
                    value={codec}
                    onChange={setCodec}
                    size="sm"
                  />
                </div>

                <div>
                  <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                    Resolução
                  </label>
                  <SegmentedControl
                    options={['Original', '1080p', '720p', '480p']}
                    value={resolution}
                    onChange={setResolution}
                    size="sm"
                  />
                </div>
              </div>

              <div>
                <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '12px', marginBottom: 6 }}>
                  <span style={{ color: 'var(--fg-dim)' }}>Fator de taxa constante (CRF)</span>
                  <strong style={{ color: 'var(--fg)' }}>{crf} (recomendado: 20–28)</strong>
                </div>
                <input
                  type="range"
                  min={16}
                  max={36}
                  value={crf}
                  onChange={(e) => setCrf(Number(e.target.value))}
                  style={{ width: '100%', accentColor: 'var(--mint)' }}
                />
              </div>

              <Switch
                label="Remover faixa de áudio (Mudo)"
                checked={mute}
                onChange={setMute}
              />
            </>
          )}

          {activeTool === 'compress' && (
            <>
              <div>
                <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                  Preset de compressão
                </label>
                <SegmentedControl
                  options={['Qualidade alta', 'Equilibrado', 'Arquivo menor']}
                  value={compressPreset}
                  onChange={setCompressPreset}
                  size="sm"
                />
              </div>

              <div>
                <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                  Redimensionamento opcional
                </label>
                <SegmentedControl
                  options={['Original', '1080p', '720p', '480p']}
                  value={resolution}
                  onChange={setResolution}
                  size="sm"
                />
              </div>
            </>
          )}

          {activeTool === 'extract' && (
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 14 }}>
              <div>
                <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                  Formato de áudio extraído
                </label>
                <SegmentedControl
                  options={['MP3', 'WAV', 'AAC', 'FLAC']}
                  value={audioFormat}
                  onChange={setAudioFormat}
                  size="sm"
                />
              </div>

              <div>
                <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                  Taxa de bits
                </label>
                <SegmentedControl
                  options={['320 kbps', '256 kbps', '192 kbps', '128 kbps']}
                  value={audioBitrate}
                  onChange={setAudioBitrate}
                  size="sm"
                />
              </div>
            </div>
          )}

          {activeTool === 'frames' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 14 }}>
                <div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                    <label style={{ fontSize: '11px', color: 'var(--fg-dim)' }}>
                      Tempo do frame (segundos)
                    </label>
                    {duration > 0 && (
                      <button
                        onClick={() => setFrameTimestamp(parseFloat(currentTime.toFixed(2)))}
                        style={{
                          background: 'transparent',
                          border: 'none',
                          color: 'var(--mint)',
                          fontSize: '10.5px',
                          cursor: 'pointer',
                          padding: 0,
                          textDecoration: 'underline',
                        }}
                      >
                        Usar tempo atual ({formatTime(currentTime, true)})
                      </button>
                    )}
                  </div>
                  <input
                    type="number"
                    min={0}
                    max={duration || 9999}
                    step={0.1}
                    value={frameTimestamp}
                    onChange={(e) => setFrameTimestamp(parseFloat(e.target.value) || 0)}
                    style={{
                      width: '100%',
                      background: 'var(--surface)',
                      border: '1px solid var(--line)',
                      color: 'var(--fg)',
                      padding: '6px 10px',
                      borderRadius: 6,
                      fontFamily: 'var(--mono)',
                      fontSize: '13px',
                    }}
                  />
                </div>

                <div>
                  <label style={{ fontSize: '12px', color: 'var(--fg-dim)', display: 'block', marginBottom: 6 }}>
                    Formato de saída da imagem
                  </label>
                  <SegmentedControl
                    options={['JPG', 'PNG']}
                    value={frameFormat}
                    onChange={setFrameFormat}
                    size="sm"
                  />
                </div>
              </div>
            </div>
          )}

          {/* Action Button */}
          <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 8 }}>
            <Button variant="primary" onClick={handleRun} disabled={processing || files.length === 0}>
              {processing ? 'Enfileirando...' : `Processar ${tools.find((t) => t.id === activeTool)?.label || 'Vídeo'}`}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
};
