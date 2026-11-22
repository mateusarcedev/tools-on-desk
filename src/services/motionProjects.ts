import type { CreativeProject, MotionComposition, MotionProjectSource } from '../types/creative';

export interface OpenedMotionProject {
  projectId: string;
  title: string;
  briefing: string;
  composition: MotionComposition;
}

/**
 * Reopens a saved Motion project exactly as stored (`data_json` = MotionProjectSource). The
 * composition is not "fixed" here: invalid layers stay as they are and are reported by the real
 * validator, so nothing the user made is silently changed or lost.
 */
export function openMotionProject(project: CreativeProject): OpenedMotionProject {
  if (project.project_type !== 'motion') throw new Error('Este projeto não é um projeto Motion.');
  let source: Partial<MotionProjectSource>;
  try {
    source = JSON.parse(project.data_json || 'null') ?? {};
  } catch {
    throw new Error('Os dados salvos deste projeto estão corrompidos (JSON inválido); o arquivo foi mantido como está.');
  }
  const composition = source.scene_graph;
  if (!composition || !Array.isArray(composition.scenes)) {
    throw new Error('Este projeto ainda não tem uma composição salva para abrir no Motion Studio.');
  }
  return { projectId: project.id, title: project.title, briefing: source.briefing ?? project.prompt ?? '', composition };
}
