import { describe, it, expect, vi } from 'vitest';
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { DownloadsScreen } from '../components/screens/DownloadsScreen';
import { TauriService } from '../services/tauri';

vi.mock('../services/tauri', () => ({
  TauriService: {
    getYtDlpStatus: vi.fn().mockResolvedValue({
      version: '2025.01.26',
      path: '/usr/bin/yt-dlp',
      origin: 'Sistema (PATH)',
      isAvailable: true,
    }),
    fetchDownloadInfo: vi.fn(),
    startDownload: vi.fn().mockResolvedValue('task-123'),
    selectFolder: vi.fn(),
  },
}));

describe('DownloadsScreen - Functional & Security Audit', () => {
  it('renders correctly and loads yt-dlp status', async () => {
    const onShowToast = vi.fn();
    render(<DownloadsScreen onShowToast={onShowToast} />);

    expect(screen.getByText(/02 · downloads multiplataforma/i)).toBeInTheDocument();
    expect(screen.getByText('Downloads de Mídia & Áudio')).toBeInTheDocument();
    expect(screen.getByPlaceholderText(/Cole o link/i)).toBeInTheDocument();

    await waitFor(() => {
      expect(TauriService.getYtDlpStatus).toHaveBeenCalled();
    });
  });

  it('detects platforms dynamically as user types valid URLs', () => {
    const onShowToast = vi.fn();
    render(<DownloadsScreen onShowToast={onShowToast} />);

    const input = screen.getByPlaceholderText(/Cole o link/i);

    fireEvent.change(input, { target: { value: 'https://youtube.com/shorts/abc123xyz' } });
    expect(screen.getByText('YouTube Shorts')).toBeInTheDocument();

    fireEvent.change(input, { target: { value: 'https://instagram.com/reel/Cxyz987/' } });
    expect(screen.getByText('Instagram Reels')).toBeInTheDocument();

    fireEvent.change(input, { target: { value: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ' } });
    expect(screen.getAllByText('YouTube').length).toBeGreaterThanOrEqual(2);
  });

  it('detects and flags SSRF attempts on the client side', () => {
    const onShowToast = vi.fn();
    render(<DownloadsScreen onShowToast={onShowToast} />);

    const input = screen.getByPlaceholderText(/Cole o link/i);

    fireEvent.change(input, { target: { value: 'http://localhost:8080/secret.mp4' } });
    expect(screen.getByText(/Bloqueio de segurança/i)).toBeInTheDocument();

    fireEvent.change(input, { target: { value: 'http://127.0.0.1:3000/video.mp4' } });
    expect(screen.getByText(/Bloqueio de segurança/i)).toBeInTheDocument();

    fireEvent.change(input, { target: { value: 'http://192.168.1.100/stream' } });
    expect(screen.getByText(/Bloqueio de segurança/i)).toBeInTheDocument();

    fireEvent.change(input, { target: { value: 'http://10.0.0.5/media' } });
    expect(screen.getByText(/Bloqueio de segurança/i)).toBeInTheDocument();
  });

  it('switches between video and audio-only download modes', () => {
    const onShowToast = vi.fn();
    render(<DownloadsScreen onShowToast={onShowToast} />);

    // Default mode is Vídeo
    expect(screen.getByText('Qualidade de vídeo')).toBeInTheDocument();

    // Switch to Somente áudio
    const audioTab = screen.getByText('Somente áudio');
    fireEvent.click(audioTab);

    expect(screen.getByText('Formato de áudio')).toBeInTheDocument();
    expect(screen.getByText('MP3')).toBeInTheDocument();
  });

  it('handles batch download mode URL input and counts', () => {
    const onShowToast = vi.fn();
    render(<DownloadsScreen onShowToast={onShowToast} />);

    const batchSwitch = screen.getByText(/Download em lote/i);
    fireEvent.click(batchSwitch);

    const textarea = screen.getByPlaceholderText(/Cole os links das mídias aqui/i);
    expect(textarea).toBeInTheDocument();

    fireEvent.change(textarea, {
      target: {
        value:
          'https://www.youtube.com/watch?v=1\nhttps://www.youtube.com/watch?v=2\nhttps://www.youtube.com/watch?v=3',
      },
    });

    expect(screen.getByText('3 link(s) detectado(s)')).toBeInTheDocument();
  });
});
