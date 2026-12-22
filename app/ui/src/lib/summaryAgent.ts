// A summary whose agent is not installed (#1310): read from the agents' `installed` state, never
// from the text of an error.

import { api } from './api';
import type { AgentInfo, Meeting } from './types';

export interface MissingSummaryAgent {
  /** The agent the summary would use. */
  agent: AgentInfo;
  /** The other installed agents the user may pick for this summary (the local AI apart). */
  others: AgentInfo[];
  /** Confidential project: nothing but the local AI is offered. */
  confidential: boolean;
}

/**
 * The missing agent of the meeting's summary (the project's choice, or else the settings'), `null`
 * when it is installed, and for a confidential meeting: only the local AI writes its summary.
 */
export async function missingSummaryAgent(meeting: Pick<Meeting, 'project_id' | 'confidential'>): Promise<MissingSummaryAgent | null> {
  if (meeting.confidential) return null;
  const [settings, agents, project] = await Promise.all([
    api.getSettings(),
    api.detectAgents(),
    meeting.project_id ? api.getProject(meeting.project_id) : null,
  ]);
  const id = project?.agent?.summary.agent.trim() || settings.agent.tiers.summary.agent.trim() || settings.agent.provider;
  const agent = agents.find((a) => a.id === id);
  if (!agent || agent.installed) return null;
  const confidential = !!project?.confidential;
  const others = confidential ? [] : agents.filter((a) => a.installed && !a.error && a.id !== 'custom' && a.id !== 'local');
  return { agent, others, confidential };
}
