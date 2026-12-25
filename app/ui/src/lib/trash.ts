// What the trashes of notes and of meetings share: both keep for 30 days, then erase.
import { shortDate } from './format';

const TRASH_DAYS = 30;
const DAY_MS = 86_400_000;

/** The day something deleted at `deletedAt` is erased, and the days left until then. */
export function expiryInfo(deletedAt: string | null | undefined): { date: string; daysLeft: number } | null {
  if (!deletedAt) return null;
  const ms = Date.parse(deletedAt);
  if (!Number.isFinite(ms)) return null;
  const expiryMs = ms + TRASH_DAYS * DAY_MS;
  const daysLeft = Math.max(0, Math.ceil((expiryMs - Date.now()) / DAY_MS));
  return { date: shortDate(new Date(expiryMs).toISOString()), daysLeft };
}
