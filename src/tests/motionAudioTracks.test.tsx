import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MotionAudioTracksPanel } from '../components/creative/motion/MotionAudioTracksPanel';
import { TauriService } from '../services/tauri';

afterEach(() => vi.restoreAllMocks());

describe('Motion audio roles', () => {
  it('imports a real voice file as narration and keeps it separate from screen copy and music', async () => {
    vi.spyOn(TauriService, 'selectFile').mockResolvedValue('/home/user/narracao.wav');
    vi.spyOn(TauriService, 'importCreativeAsset').mockResolvedValue({
      id: 'voice-1', project_id: 'project-1', name: 'narracao.wav', asset_type: 'audio',
      file_path: '/managed/assets/voice-1.wav', file_size_bytes: 1000, width: null, height: null,
      duration_sec: null, mime_type: 'audio/wav', created_at: '2026-11-22T00:00:00Z',
    });
    const onChange = vi.fn();
    render(<MotionAudioTracksPanel tracks={[]} projectId="project-1" onChange={onChange} />);

    fireEvent.click(screen.getByRole('button', { name: 'Importar narração gravada' }));

    await waitFor(() => expect(onChange).toHaveBeenCalledWith([expect.objectContaining({
      kind: 'narration',
      file_path: '/managed/assets/voice-1.wav',
      volume: 1,
      loop_audio: false,
      start_time: 0,
    })]));
    expect(TauriService.importCreativeAsset).toHaveBeenCalledWith('/home/user/narracao.wav', 'project-1');
    expect(screen.getByText(/prévia de edição é silenciosa/i)).toBeInTheDocument();
  });

  it('labels the unsupported local voice synthesis and exposes empty audio state', () => {
    render(<MotionAudioTracksPanel tracks={[]} onChange={vi.fn()} />);
    expect(screen.getByTestId('motion-audio-empty')).toHaveTextContent('Nenhuma voz, trilha ou efeito importado');
    expect(screen.getByText(/não tem TTS em português configurado/i)).toBeInTheDocument();
  });

  it('exposes synchronized duration and fade controls for each imported role', () => {
    const tracks = [{
      kind: 'narration' as const,
      file_path: '/managed/narracao.wav',
      volume: 1,
      loop_audio: false,
      start_time: 0,
      duration_sec: 20,
      fade_in_sec: 0.2,
      fade_out_sec: 0.5,
    }];
    const onChange = vi.fn();
    render(<MotionAudioTracksPanel tracks={tracks} durationSec={30} onChange={onChange} />);

    expect(screen.getByRole('spinbutton', { name: 'Duração Narração (s)' })).toHaveValue(20);
    expect(screen.getByRole('spinbutton', { name: 'Fade in Narração (s)' })).toHaveValue(0.2);
    expect(screen.getByRole('spinbutton', { name: 'Fade out Narração (s)' })).toHaveValue(0.5);

    fireEvent.change(screen.getByRole('spinbutton', { name: 'Duração Narração (s)' }), { target: { value: '18' } });
    expect(onChange).toHaveBeenCalledWith([expect.objectContaining({ duration_sec: 18 })]);
  });
});
