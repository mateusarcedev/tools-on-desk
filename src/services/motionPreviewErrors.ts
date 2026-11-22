import { LEGACY_COMPONENT_IDS } from './motionComponents';

export type MotionIssueCategory =
  | 'component-invalid'
  | 'component-unknown'
  | 'component-legacy'
  | 'resource-missing'
  | 'runtime-unavailable'
  | 'desktop-required'
  | 'preview-error'
  | 'export-error';

export interface MotionIssue {
  category: MotionIssueCategory;
  /** Short, plain-language headline. */
  title: string;
  /** Detail from the engine (already user-readable Portuguese). */
  message: string;
  /** What the user can do next. */
  hint?: string;
  /** Structured engine code, when the backend provided one. */
  code?: string;
}

// `[CODE] message`, possibly after a prefix such as "MOTION falhou na etapa source (...):".
const CODE_PREFIX = /\[([A-Z][A-Z0-9_]{3,})\]\s*/;

/**
 * Turns a raw backend/engine error (`[CODE] message`) into something a person can act on.
 * Preview and export share the classification so the same cause reads the same everywhere.
 */
export function classifyMotionError(raw: unknown, phase: 'preview' | 'export' = 'preview'): MotionIssue {
  const text = raw instanceof Error ? raw.message : String(raw ?? '');
  const match = CODE_PREFIX.exec(text);
  const code = match?.[1];
  const message = match ? text.slice(match.index! + match[0].length) : text;
  const base = { message, code } as const;

  switch (code) {
    case 'UNSUPPORTED_COMPONENT': {
      const quoted = /"([^"]+)"/.exec(message)?.[1]?.toLowerCase();
      if (quoted && (LEGACY_COMPONENT_IDS as readonly string[]).includes(quoted)) {
        return {
          ...base,
          category: 'component-legacy',
          title: 'Componente legado sem equivalente no MOTION Core',
          hint: 'Troque a camada por um dos 8 componentes do MOTION Core ou use uma camada de texto/forma.',
        };
      }
      return {
        ...base,
        category: 'component-unknown',
        title: 'Componente desconhecido',
        hint: 'O identificador não existe no catálogo do MOTION Core 1.1.1. Escolha um componente da lista.',
      };
    }
    case 'UNSUPPORTED_LAYER':
      return { ...base, category: 'component-unknown', title: 'Tipo de camada desconhecido', hint: 'Use texto, forma, imagem, gráfico, ícone ou componente.' };
    case 'INVALID_COMPONENT_CONFIG':
    case 'INVALID_COMPOSITION':
    case 'INVALID_CHART_DATA':
      return { ...base, category: 'component-invalid', title: 'Parâmetros do componente inválidos', hint: 'Corrija o valor indicado na mensagem e tente de novo.' };
    case 'ASSET_NOT_MAPPED':
    case 'UNSAFE_ASSET_PATH':
    case 'UNSUPPORTED_ASSET':
    case 'UNSAFE_SVG':
    case 'INVALID_SVG':
      return { ...base, category: 'resource-missing', title: 'Recurso ausente ou inválido', hint: 'Selecione uma imagem aprovada na biblioteca do projeto para esta camada.' };
    case 'MOTION_RUNTIME_UNAVAILABLE':
    case 'MOTION_CORE_REQUIRED':
    case 'MOTION_CORE_VERSION':
      return { ...base, category: 'runtime-unavailable', title: 'Motion Studio não está pronto', hint: 'Abra o Setup e use "Preparar Motion Studio".' };
    default:
      return phase === 'export'
        ? { ...base, category: 'export-error', title: 'Falha na exportação', hint: 'Os arquivos temporários foram preservados para diagnóstico.' }
        : { ...base, category: 'preview-error', title: 'Erro na prévia', hint: 'Reproduza novamente ou reinicie a prévia.' };
  }
}

/** Thrown by `TauriService` when an operation needs the desktop app and runs in a plain browser. */
export class DesktopRequiredError extends Error {
  readonly code = 'DESKTOP_REQUIRED';
  constructor(feature: string) {
    super(`${feature} só está disponível no aplicativo desktop ToolsOnDesk.`);
    this.name = 'DesktopRequiredError';
  }
}

export function issueFromDesktopRequired(error: DesktopRequiredError): MotionIssue {
  return {
    category: 'desktop-required',
    title: 'Disponível apenas no aplicativo desktop',
    message: error.message,
    code: error.code,
  };
}
