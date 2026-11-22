import type { AgentAvailability, AgentInfo } from '../types/creative';

export const AVAILABILITY_LABEL: Record<AgentAvailability, string> = {
  ready: 'Instalado e autenticado',
  unauthenticated: 'Instalado, não autenticado',
  auth_unverified: 'Instalado (login não verificável)',
  not_found: 'Não encontrado',
  other_environment: 'Detectado em outro ambiente',
  unsupported: 'Integração não suportada',
  check_error: 'Erro de verificação',
};

export type AgentTone = 'ok' | 'warn' | 'muted' | 'err';

export function availabilityTone(a: AgentAvailability): AgentTone {
  switch (a) {
    case 'ready':
      return 'ok';
    case 'auth_unverified':
    case 'unauthenticated':
    case 'other_environment':
      return 'warn';
    case 'check_error':
      return 'err';
    default:
      return 'muted';
  }
}

export function groupAgents(list: AgentInfo[]): { local: AgentInfo[]; api: AgentInfo[] } {
  return {
    local: list.filter((a) => (a.kind ?? 'local') === 'local'),
    api: list.filter((a) => a.kind === 'api'),
  };
}

/** Agente local que pode executar tarefas (autenticado ou com login não verificável). */
export function isRunnableLocalAgent(a: AgentInfo): boolean {
  return (a.kind ?? 'local') === 'local' && a.selectable === true;
}

/** Prefere um agente confirmado (ready); depois um com login não verificável; nunca um indisponível. */
export function pickDefaultAgent(list: AgentInfo[], preferredId?: string | null): AgentInfo | null {
  const runnable = list.filter(isRunnableLocalAgent);
  return (
    runnable.find((a) => a.id === preferredId) ??
    runnable.find((a) => a.availability === 'ready') ??
    runnable[0] ??
    null
  );
}

export function newRunId(): string {
  return `run-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}
