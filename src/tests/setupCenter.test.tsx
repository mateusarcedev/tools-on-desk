import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { SetupCenterModal } from '../components/setup/SetupCenterModal';
import { SettingsScreen } from '../components/screens/SettingsScreen';
import { TauriService } from '../services/tauri';

describe('Setup Center & Dependency Management Tests', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders SetupCenterModal in Welcome step with all modules', () => {
    const handleClose = vi.fn();
    const handleFinished = vi.fn();
    const handleToast = vi.fn();

    render(
      <SetupCenterModal
        isOpen={true}
        onClose={handleClose}
        onFinished={handleFinished}
        onShowToast={handleToast}
      />
    );

    expect(screen.getByText('Vamos preparar seu ToolsOnDesk')).toBeInTheDocument();
    expect(screen.getByText('Downloads')).toBeInTheDocument();
    expect(screen.getByText('Documentos')).toBeInTheDocument();
    expect(screen.getByText('Áudio')).toBeInTheDocument();
    expect(screen.getByText('Vídeo')).toBeInTheDocument();
    expect(screen.getByText('Imagens')).toBeInTheDocument();
    expect(screen.getByText('Poster Studio')).toBeInTheDocument();

    expect(screen.getByText('Verificar meu computador')).toBeInTheDocument();
    expect(screen.getByText('Configurar depois')).toBeInTheDocument();
  });

  it('navigates from Welcome to System Check when clicking "Verificar meu computador"', async () => {
    const handleClose = vi.fn();
    const handleFinished = vi.fn();
    const handleToast = vi.fn();

    render(
      <SetupCenterModal
        isOpen={true}
        onClose={handleClose}
        onFinished={handleFinished}
        onShowToast={handleToast}
      />
    );

    const verifyBtn = screen.getByText('Verificar meu computador');
    fireEvent.click(verifyBtn);

    await waitFor(() => {
      expect(screen.getByText('Verificação do Sistema')).toBeInTheDocument();
    });

    expect(screen.getByText(/Sistema Operacional/i)).toBeInTheDocument();
    expect(screen.getByText(/Espaço Livre em Disco/i)).toBeInTheDocument();
  });

  it('navigates through tool setup and ready steps', async () => {
    const handleClose = vi.fn();
    const handleFinished = vi.fn();
    const handleToast = vi.fn();

    render(
      <SetupCenterModal
        isOpen={true}
        onClose={handleClose}
        onFinished={handleFinished}
        onShowToast={handleToast}
      />
    );

    // Step 1 -> 2
    fireEvent.click(screen.getByText('Verificar meu computador'));
    await waitFor(() => {
      expect(screen.getByText('Verificação do Sistema')).toBeInTheDocument();
    });

    // Step 2 -> 3
    fireEvent.click(screen.getByText('Continuar para Ferramentas'));
    await waitFor(() => {
      expect(screen.getByText('Configuração das Ferramentas')).toBeInTheDocument();
    });

    expect(screen.getByText(/Ferramentas de Áudio e Vídeo/i)).toBeInTheDocument();
    expect(screen.getByText(/Motor de Downloads/i)).toBeInTheDocument();
    expect(screen.getByText(/LibreOffice/i)).toBeInTheDocument();

    // Step 3 -> 4
    fireEvent.click(screen.getByText('Concluir Configuração'));
    await waitFor(() => {
      expect(screen.getByText('Tudo pronto para começar!')).toBeInTheDocument();
    });

    const startBtn = screen.getByText('Começar a usar o ToolsOnDesk');
    fireEvent.click(startBtn);

    await waitFor(() => {
      expect(handleFinished).toHaveBeenCalled();
    });
  });

  it('offers the pinned managed MOTION Studio dependency in tool setup', async () => {
    const install = vi.spyOn(TauriService, 'installDependency').mockResolvedValue();
    render(
      <SetupCenterModal
        isOpen={true}
        onClose={vi.fn()}
        onFinished={vi.fn()}
        onShowToast={vi.fn()}
      />
    );

    fireEvent.click(screen.getByText('Verificar meu computador'));
    await waitFor(() => expect(screen.getByText('Verificação do Sistema')).toBeInTheDocument());
    fireEvent.click(screen.getByText('Continuar para Ferramentas'));

    expect(await screen.findByText('MOTION Studio 1.1.1')).toBeInTheDocument();
    fireEvent.click(screen.getByText('Preparar Motion Studio'));
    await waitFor(() => expect(install).toHaveBeenCalledWith('motion-studio'));
  });

  describe('MOTION Studio readiness messaging', () => {
    const dep = (id: string, status: string, errorMessage?: string) => ({
      id, name: id, description: '', category: 'audio_video', status, origin: 'managed',
      isManaged: true, canInstall: true, canUpdate: false, canRemove: false, errorMessage,
    });

    async function openTools(dependencies: ReturnType<typeof dep>[]) {
      const base = await TauriService.getSystemDiagnostics();
      vi.spyOn(TauriService, 'getSystemDiagnostics').mockResolvedValue({ ...base, dependencies } as never);
      render(<SetupCenterModal isOpen={true} onClose={vi.fn()} onFinished={vi.fn()} onShowToast={vi.fn()} />);
      fireEvent.click(screen.getByText('Verificar meu computador'));
      await waitFor(() => expect(screen.getByText('Verificação do Sistema')).toBeInTheDocument());
      fireEvent.click(screen.getByText('Continuar para Ferramentas'));
      return screen.findByTestId('motion-readiness');
    }

    it('says the app is ready to generate videos only when MOTION and FFmpeg are both ready', async () => {
      const line = await openTools([dep('ffmpeg', 'ready'), dep('ffprobe', 'ready'), dep('motion-studio', 'ready')]);
      expect(line).toHaveTextContent('Pronto para gerar vídeos.');
      expect(screen.queryByText('Preparar Motion Studio')).not.toBeInTheDocument();
    });

    it('explains that FFmpeg is missing when MOTION itself is ready', async () => {
      const line = await openTools([dep('ffmpeg', 'not_installed'), dep('ffprobe', 'not_installed'), dep('motion-studio', 'ready')]);
      expect(line).toHaveTextContent('falta o FFmpeg');
      expect(line).not.toHaveTextContent('Pronto para gerar vídeos.');
    });

    it('shows the plain-language recovery message of an interrupted preparation', async () => {
      const message = 'A preparação do Motion Studio ficou incompleta (possivelmente interrompida).';
      const line = await openTools([dep('ffmpeg', 'ready'), dep('ffprobe', 'ready'), dep('motion-studio', 'not_installed', message)]);
      expect(line).toHaveTextContent(message);
      expect(screen.getByText('Preparar Motion Studio')).toBeInTheDocument();
    });

    it('tells a first-time user that no Node.js or npm is needed and what will be downloaded', async () => {
      const line = await openTools([dep('ffmpeg', 'ready'), dep('ffprobe', 'ready'), dep('motion-studio', 'not_installed')]);
      expect(line).toHaveTextContent('Não é preciso instalar Node.js nem npm');
      expect(line).toHaveTextContent('integridade');
    });
  });

  it('allows dismissing setup via "Configurar depois"', async () => {
    const handleClose = vi.fn();
    const handleFinished = vi.fn();
    const handleToast = vi.fn();

    const spyComplete = vi.spyOn(TauriService, 'completeFirstRun').mockResolvedValue();

    render(
      <SetupCenterModal
        isOpen={true}
        onClose={handleClose}
        onFinished={handleFinished}
        onShowToast={handleToast}
      />
    );

    const dismissBtn = screen.getByText('Configurar depois');
    fireEvent.click(dismissBtn);

    await waitFor(() => {
      expect(spyComplete).toHaveBeenCalledWith('dismissed');
      expect(handleClose).toHaveBeenCalled();
    });
  });

  it('renders Ferramentas e Dependências section in SettingsScreen', async () => {
    const handleUpdate = vi.fn();
    const handleToast = vi.fn();
    const handleOpenSetup = vi.fn();

    render(
      <SettingsScreen
        settings={{
          themePref: 'Escuro',
          maxConcurrency: 2,
          downloadFolder: 'C:\\Downloads',
          exportFolder: 'C:\\Documents',
          notifications: true,
          autoUpdate: true,
          saveInSameFolder: false,
          language: 'Português',
        }}
        onUpdateSettings={handleUpdate}
        onShowToast={handleToast}
        onOpenSetupCenter={handleOpenSetup}
      />
    );

    await waitFor(() => {
      expect(screen.getByText('Ferramentas e Dependências')).toBeInTheDocument();
      expect(screen.getByText('Reabrir Assistente de Configuração')).toBeInTheDocument();
    });

    const setupBtn = screen.getByText('Reabrir Assistente de Configuração');
    fireEvent.click(setupBtn);
    expect(handleOpenSetup).toHaveBeenCalled();
  });
});
