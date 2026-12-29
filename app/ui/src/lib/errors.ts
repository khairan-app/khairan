// Failures of the backend's commands (docs/contracts.md §5): a message for people, never matched
// on, and for the failures the interface tells apart, a stable code.

/** A failed command: its message (in the interface language) and its code, if it has one. */
export class ApiError extends Error {
  readonly code: string | null;
  constructor(message: string, code: string | null = null) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
  }
}

/** Code of a protected `.steno` file read without its password. */
export const PASSWORD_REQUIRED = 'password_required';
/** Code of `update_memo` made on an older revision of the note than the stored one (#1152). */
export const MEMO_CONFLICT = 'memo_conflict';
/** Code of a command that the website's demo does not have (`src/demo/backend.ts`): what it says is told, not reported as a failure. */
export const UNAVAILABLE = 'unavailable';
/** Code of `device_sync_set_space` given a folder the user's other devices, not linked to this computer, already use. */
export const SPACE_OF_OTHERS = 'space_of_others';

/** The code of a failed command, if it has one. */
export function errorCode(e: unknown): string | null {
  return e instanceof ApiError ? e.code : null;
}

/** A backend's failure as an `ApiError`: a string, an `Error`, or `{ message, code }` (Tauri, fake backend). */
export function apiError(e: unknown): ApiError {
  if (e instanceof ApiError) return e;
  if (typeof e === 'string') return new ApiError(e);
  if (e instanceof Error) return new ApiError(e.message);
  if (e && typeof e === 'object' && typeof (e as { message?: unknown }).message === 'string') {
    const { message, code } = e as { message: string; code?: unknown };
    return new ApiError(message, typeof code === 'string' ? code : null);
  }
  return new ApiError(String(e));
}
