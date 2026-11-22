import React, { useState } from 'react';
import type { MotionAudioTrack } from '../../../types/creative';
import { TauriService } from '../../../services/tauri';
import { Button } from '../../common/Button';

interface Props {
  tracks: MotionAudioTrack[];
  durationSec?: number;
  projectId?: string | null;
  onChange: (tracks: MotionAudioTrack[]) => void;
}

const roles = [
  { kind: 'narration', label: 'Importar narração gravada', volume: 1, loop: false },
  { kind: 'music', label: 'Importar trilha musical', volume: 0.22, loop: true },
  { kind: 'sfx', label: 'Importar efeito sonoro', volume: 0.8, loop: false },
] as const;

const labels: Record<string, string> = { narration: 'Narração', music: 'Trilha musical', sfx: 'Efeito sonoro' };

export const MotionAudioTracksPanel: React.FC<Props> = ({ tracks, durationSec = 180, projectId, onChange }) => {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const importTrack = async (kind: typeof roles[number]['kind']) => {
    setBusy(true);
    setError(null);
    try {
      const selected = await TauriService.selectFile({
        title: `Selecionar ${labels[kind].toLowerCase()}`,
        extensions: ['mp3', 'wav', 'aac', 'm4a', 'flac', 'ogg'],
      });
      if (!selected) return;
      const asset = await TauriService.importCreativeAsset(selected, projectId ?? undefined);
      const role = roles.find((item) => item.kind === kind)!;
      onChange([...tracks, {
        kind,
        file_path: asset.file_path,
        volume: role.volume,
        loop_audio: role.loop,
        start_time: 0,
        duration_sec: null,
        fade_in_sec: 0,
        fade_out_sec: 0,
      }]);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  };

  const update = (index: number, patch: Partial<MotionAudioTrack>) => {
    onChange(tracks.map((track, current) => {
      if (current !== index) return track;
      const startTime = Math.min(Math.max(0, durationSec - 0.1), Math.max(0, patch.start_time ?? track.start_time));
      const available = Math.max(0.1, durationSec - startTime);
      const requestedDuration = patch.duration_sec !== undefined ? patch.duration_sec : track.duration_sec ?? null;
      const duration = requestedDuration === null ? null : Math.min(available, Math.max(0.1, requestedDuration));
      const fadeLimit = duration ?? available;
      return {
        ...track,
        ...patch,
        start_time: startTime,
        duration_sec: duration,
        fade_in_sec: Math.min(fadeLimit, Math.max(0, patch.fade_in_sec ?? track.fade_in_sec)),
        fade_out_sec: Math.min(fadeLimit, Math.max(0, patch.fade_out_sec ?? track.fade_out_sec)),
      };
    }));
  };

  return (
    <section data-testid="motion-audio-tracks" aria-label="Roteiro e áudio" style={{ display: 'grid', gap: 10, padding: 16, borderRadius: 10, border: '1px solid var(--line)', background: 'var(--surface)' }}>
      <div>
        <h4 style={{ margin: 0, fontSize: 14, color: 'var(--fg)' }}>Roteiro, voz e som</h4>
        <p style={{ margin: '6px 0 0', color: 'var(--fg-dim)', fontSize: 12, lineHeight: 1.5 }}>
          A narração escrita fica no storyboard; textos na tela ficam nas cenas. Este fluxo não tem TTS em português configurado. Importe uma gravação licenciada ou exporte sem voz após confirmar. A prévia de edição é silenciosa; o áudio importado entra na mixagem do MP4.
        </p>
      </div>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        {roles.map((role) => (
          <Button key={role.kind} size="sm" variant={role.kind === 'narration' ? 'primary' : 'secondary'} disabled={busy} onClick={() => void importTrack(role.kind)}>
            {role.label}
          </Button>
        ))}
      </div>
      {tracks.map((track, index) => (
        <div key={`${track.file_path}-${index}`} data-testid="motion-audio-track" style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'center', padding: 10, borderRadius: 8, background: 'var(--bg)', border: '1px solid var(--line)' }}>
          <div style={{ minWidth: 140, flex: '1 1 160px' }}>
            <strong style={{ display: 'block', fontSize: 12 }}>{labels[track.kind] ?? 'Áudio'}</strong>
            <span style={{ display: 'block', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', color: 'var(--muted)', fontSize: 11 }} title={track.file_path}>{track.file_path.split(/[\\/]/).pop()}</span>
          </div>
          <label style={{ display: 'grid', minWidth: 96, gap: 2, fontSize: 10, color: 'var(--muted)' }}>
            Volume
            <input aria-label={`Volume ${labels[track.kind] ?? 'áudio'}`} type="range" min="0" max="1" step="0.05" value={track.volume} onChange={(event) => update(index, { volume: Number(event.target.value) })} />
          </label>
          <label style={{ display: 'grid', minWidth: 74, gap: 2, fontSize: 10, color: 'var(--muted)' }}>
            Início (s)
            <input aria-label={`Início ${labels[track.kind] ?? 'áudio'}`} type="number" min="0" max={Math.max(0, durationSec - 0.1)} step="0.1" value={track.start_time} onChange={(event) => update(index, { start_time: Math.min(Math.max(0, durationSec - 0.1), Math.max(0, Number(event.target.value) || 0)) })} style={{ width: 72 }} />
          </label>
          <label style={{ display: 'grid', minWidth: 82, gap: 2, fontSize: 10, color: 'var(--muted)' }}>
            Duração (s)
            <input aria-label={`Duração ${labels[track.kind] ?? 'áudio'} (s)`} type="number" min="0.1" max={Math.max(0.1, durationSec - track.start_time)} step="0.1" placeholder="até o fim" value={track.duration_sec ?? ''} onChange={(event) => {
              const raw = event.target.value;
              const max = Math.max(0.1, durationSec - track.start_time);
              update(index, { duration_sec: raw === '' ? null : Math.min(max, Math.max(0.1, Number(raw) || 0.1)) });
            }} style={{ width: 78 }} />
          </label>
          <label style={{ display: 'grid', minWidth: 76, gap: 2, fontSize: 10, color: 'var(--muted)' }}>
            Fade in (s)
            <input aria-label={`Fade in ${labels[track.kind] ?? 'áudio'} (s)`} type="number" min="0" max={track.duration_sec ?? Math.max(0, durationSec - track.start_time)} step="0.1" value={track.fade_in_sec} onChange={(event) => {
              const max = track.duration_sec ?? Math.max(0, durationSec - track.start_time);
              update(index, { fade_in_sec: Math.min(max, Math.max(0, Number(event.target.value) || 0)) });
            }} style={{ width: 72 }} />
          </label>
          <label style={{ display: 'grid', minWidth: 76, gap: 2, fontSize: 10, color: 'var(--muted)' }}>
            Fade out (s)
            <input aria-label={`Fade out ${labels[track.kind] ?? 'áudio'} (s)`} type="number" min="0" max={track.duration_sec ?? Math.max(0, durationSec - track.start_time)} step="0.1" value={track.fade_out_sec} onChange={(event) => {
              const max = track.duration_sec ?? Math.max(0, durationSec - track.start_time);
              update(index, { fade_out_sec: Math.min(max, Math.max(0, Number(event.target.value) || 0)) });
            }} style={{ width: 72 }} />
          </label>
          {track.kind === 'music' && (
            <label style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 10, color: 'var(--muted)' }}>
              <input type="checkbox" checked={track.loop_audio} onChange={(event) => update(index, { loop_audio: event.target.checked })} />
              Loop
            </label>
          )}
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => onChange(tracks.filter((_, current) => current !== index))}>Remover</Button>
        </div>
      ))}
      {tracks.length === 0 && <div data-testid="motion-audio-empty" style={{ color: 'var(--muted)', fontSize: 12 }}>Nenhuma voz, trilha ou efeito importado.</div>}
      {error && <div role="alert" style={{ color: 'var(--danger, #ef4444)', fontSize: 12 }}>{error}</div>}
    </section>
  );
};
