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
      expect(line).toHaveTextContent('Não é preciso instalar Node.js, npm, FFmpeg nem Chromium');
      expect(line).toHaveTextContent('integridade');
    });
  });

  describe('MOTION Studio per-component readiness (desktop backend)', () => {
    const comp = (id: string, name: string, status: string, detail: string, action?: string) => ({ id, name, status, detail, action });
    const allReadyComponents = () => [
      comp('node', 'Ambiente de execução (Node.js)', 'ready', 'Node.js v24.22.3 gerenciado pelo aplicativo.'),
      comp('motion-core', 'MOTION Core', 'ready', 'MOTION Core 1.1.1.'),
      comp('npm-deps', 'Pacotes do Motion Studio (npm)', 'ready', 'Pacotes oficiais fixados e verificados.'),
      comp('chromium', 'Navegador de renderização (Chromium)', 'ready', 'Chromium 159.0.8154.6 instalado e verificado.'),
      comp('ffmpeg', 'FFmpeg', 'ready', 'ffmpeg version n8.1.3 (gerenciado pelo aplicativo)'),
      comp('ffprobe', 'ffprobe', 'ready', 'ffprobe version n8.1.3 (gerenciado pelo aplicativo)'),
    ];

    async function openTools(readiness: unknown) {
      vi.spyOn(TauriService, 'getMotionReadiness').mockResolvedValue(readiness as never);
      render(<SetupCenterModal isOpen={true} onClose={vi.fn()} onFinished={vi.fn()} onShowToast={vi.fn()} />);
      fireEvent.click(screen.getByText('Verificar meu computador'));
      await waitFor(() => expect(screen.getByText('Verificação do Sistema')).toBeInTheDocument());
      fireEvent.click(screen.getByText('Continuar para Ferramentas'));
      return screen.findByTestId('motion-components');
    }

    it('lists every component and says ready only when all of them are ready', async () => {
      const list = await openTools({ platform: 'linux-x86_64', ready: true, components: allReadyComponents() });
      expect(list.querySelectorAll('li')).toHaveLength(6);
      expect(screen.getByTestId('motion-readiness')).toHaveTextContent('Pronto para gerar vídeos.');
      expect(screen.queryByText('Preparar Motion Studio')).not.toBeInTheDocument();
      expect(screen.getByText('Testar renderização')).toBeInTheDocument();
    });

    it('does not claim readiness when a component is missing and offers to prepare it', async () => {
      const components = allReadyComponents();
      components[3] = comp('chromium', 'Navegador de renderização (Chromium)', 'missing', 'Será baixado uma vez.', 'Use "Preparar Motion Studio".');
      await openTools({ platform: 'linux-x86_64', ready: false, components });
      expect(screen.getByTestId('motion-readiness')).not.toHaveTextContent('Pronto para gerar vídeos.');
      expect(screen.getByTestId('motion-readiness')).toHaveTextContent('Veja abaixo o que falta');
      expect(screen.getByTestId('motion-component-chromium')).toHaveTextContent('Será baixado uma vez.');
      expect(screen.getByText('Preparar Motion Studio')).toBeInTheDocument();
      expect(screen.queryByText('Testar renderização')).not.toBeInTheDocument();
    });

    it('shows Linux system-library instructions and does not offer a pointless download', async () => {
      const hint = 'Faltam bibliotecas do sistema exigidas pelo navegador de renderização: libnss3.so. Peça a um administrador o comando: sudo apt-get install -y libnss3';
      const components = allReadyComponents();
      components[3] = comp('chromium', 'Navegador de renderização (Chromium)', 'blocked', hint, 'Instale as bibliotecas indicadas e use "Verificar novamente".');
      await openTools({ platform: 'linux-x86_64', ready: false, components });
      expect(screen.getByTestId('motion-component-chromium')).toHaveTextContent('sudo apt-get install -y libnss3');
      expect(screen.queryByText('Preparar Motion Studio')).not.toBeInTheDocument();
      expect(screen.getByText('Verificar novamente')).toBeInTheDocument();
    });

    it('runs the real render probe on demand and shows its outcome', async () => {
      const probe = vi.spyOn(TauriService, 'probeMotionRender').mockResolvedValue({ passed: true, message: 'Teste concluído: vídeo H.264 de teste gerado e lido.' });
      await openTools({ platform: 'linux-x86_64', ready: true, components: allReadyComponents() });
      fireEvent.click(screen.getByText('Testar renderização'));
      await waitFor(() => expect(probe).toHaveBeenCalled());
      expect(await screen.findByTestId('motion-probe')).toHaveTextContent('Teste concluído');
    });

    it('lets the user cancel a running preparation', async () => {
      const cancel = vi.spyOn(TauriService, 'cancelDependencyInstall').mockResolvedValue(true);
      let finish: () => void = () => {};
      vi.spyOn(TauriService, 'installDependency').mockImplementation(() => new Promise<void>((resolve) => { finish = resolve; }));
      const components = allReadyComponents();
      components[3] = comp('chromium', 'Navegador de renderização (Chromium)', 'missing', 'Será baixado uma vez.');
      await openTools({ platform: 'linux-x86_64', ready: false, components });
      fireEvent.click(screen.getByText('Preparar Motion Studio'));
      fireEvent.click(await screen.findByText('Cancelar'));
      await waitFor(() => expect(cancel).toHaveBeenCalledWith('motion-studio'));
      finish();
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
