// Where a planned meeting takes place, when it is a call: a phone cannot hear it, a computer can.
const HOSTS: [RegExp, string][] = [
  [/(^|\.)teams\.(microsoft|live)\.com$/, 'Teams'],
  [/(^|\.)zoom\.us$/, 'Zoom'],
  [/^meet\.google\.com$/, 'Google Meet'],
  [/(^|\.)webex\.com$/, 'Webex'],
  [/(^|\.)slack\.com$/, 'Slack'],
];
const APPS: Record<string, string> = { teams: 'Teams', zoom: 'Zoom', meet: 'Google Meet', webex: 'Webex', slack: 'Slack' };

/** The name of the app of a call, from its link; `null` for another link. */
export function callName(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const host = new URL(url).hostname.toLowerCase();
    return HOSTS.find(([re]) => re.test(host))?.[1] ?? null;
  } catch {
    return null;
  }
}
export const callAppName = (app: string | null | undefined): string | null => (app ? (APPS[app.toLowerCase()] ?? app) : null);
