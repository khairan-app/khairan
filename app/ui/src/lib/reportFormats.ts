// The formats a summary can be written in, as the lists of a project and of a meeting offer them.
import type { ReportTemplate } from './types';

/** Whether `format`, that of a project or a meeting, is not among those of this computer: it was made on another
 *  one (sync), or deleted here. The list then shows it as an option of its own, not as an empty choice. */
export function isUnknownFormat(format: string | null | undefined, formats: readonly ReportTemplate[]): boolean {
  return !!format && formats.length > 0 && !formats.some((x) => x.id === format);
}
