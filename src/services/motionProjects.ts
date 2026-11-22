import type { AuthoredPackage, CreativeProject, MotionComposition, MotionProjectSource } from '../types/creative';

export interface OpenedMotionProject {
  projectId: string;
  title: string;
  briefing: string;
  composition: MotionComposition;
  authored: AuthoredPackage | null;
  authoredOrigin: { agent: string; model: string | null; skills: string[] } | null;
  renderedVideoPath: string | null;
  projectType: string;
  style: string;
  aspectRatio: string;
}

/**
 * Reopens a saved Motion project exactly as stored (`data_json` = MotionProjectSource). The
 * composition is not "fixed" here: invalid layers stay as they are and are reported by the real
 * validator, so nothing the user made is silently changed or lost.
 */
export function openMotionProject(project: CreativeProject, recoveredAuthored?: AuthoredPackage | null): OpenedMotionProject {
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
  const authored = (source.authored as AuthoredPackage | undefined) ?? recoveredAuthored ?? null;
  const authoredOrigin = source.agent
    ? {
        agent: source.agent.id,
        model: source.agent.model ?? null,
        skills: authored?.producer_skill ? [authored.producer_skill, 'motion-director'] : [source.agent.skill],
      }
    : null;
  return {
    projectId: project.id,
    title: project.title,
    briefing: source.original_prompt ?? source.briefing ?? project.prompt ?? '',
    composition,
    authored,
    authoredOrigin,
    renderedVideoPath: authored ? null : project.output_path ?? null,
    projectType: project.project_type,
    style: project.style ?? '',
    aspectRatio: project.aspect_ratio,
  };
}
