// The backend of the website's demo (#1663): the fake one of `lib/mock.ts`, with a world of its own
// (`world.ts`), behind a gate. A command works, has a fixed answer, or is refused in one sentence:
// one that nobody listed here is refused, never answered with what the tests simulate.
import type { Backend } from '../lib/api';
import { apiError, UNAVAILABLE } from '../lib/errors';
import { i18n, tIn, type Lang } from '../lib/i18n.svelte';
import { createMockBackend as fakeBackend } from '../lib/mock';
import type { DeviceSyncStatus, UpdateStatus } from '../lib/types';
import { toast } from '../lib/ui.svelte';
import { say, type DemoText } from './texts';
import { demoWorld } from './world';

const words = (s: string): string[] => s.trim().split(/\s+/);

/** What the fake backend does as the app would, in the memory of the page. */
export const WORKS: ReadonlySet<string> = new Set(words(`
  live_state dictation_state take_stop_prompt take_opened_files recording_import set_unsaved_changes notes_saved
  get_settings save_settings agent_capabilities local_model_status detect_agents list_report_templates

  list_meetings get_meeting get_transcript get_report_version edit_report restore_report_version rename_meeting
  set_meeting_tags tag_meetings list_tags set_confidential delete_meeting trash_meeting trash_meetings
  list_trashed_meetings restore_meeting restore_meetings permanently_delete_meeting empty_meeting_trash
  preview_delete_meetings delete_meetings delete_segment edit_segment rename_speaker get_meeting_context
  report_translation transcript_translation meeting_voices list_remembered_voices export_meeting
  add_note update_note restore_note delete_note mark_moment set_point_state carry_points undo_carry_points
  list_chapters list_extracts get_extract create_extract rename_extract delete_extract export_extract
  list_extract_suggestions keep_extract_suggestion dismiss_extract_suggestion
  upcoming plan_meeting get_participants set_participants find_people get_person merge_people separate_person

  list_actions list_decisions set_action_status update_action update_decision remove_action restore_action
  restore_decision dismiss_action_check leave_action_open keep_action

  list_projects get_project create_project update_project set_project_settings set_project_archived delete_project
  preview_delete_projects delete_projects merge_projects project_brief meeting_brief list_project_reports suggest_project
  suggest_projects dismiss_project_suggestion set_meeting_project set_meetings_project link_calendar_series
  unlink_calendar_series dismiss_context_proposal

  list_memos list_memo_summaries get_memo create_memo update_memo delete_memo delete_memos duplicate_memo move_memo move_memos
  list_trashed_memos restore_memo permanently_delete_memo empty_memo_trash set_memo_tags set_memo_pinned
  attach_memo_to_meeting list_memo_folders create_memo_folder rename_memo_folder move_memo_folder delete_memo_folder
  list_memo_versions get_memo_version delete_memo_versions list_memo_files list_awaited_files memo_files_usage
  delete_memo_file render_memo_copy export_memo list_memo_sync_links
  get_day_note add_day_note_line list_day_notes get_day_note_around list_meeting_notes list_note_boxes tick_note_box
  list_note_templates get_note_template save_note_template rename_note_template delete_note_template
  find_link_targets resolve_links resolve_wikilinks list_backlinks dismiss_memo_rewrite dismiss_memo_assist

  search recent_requests
`));

const NO_UPDATE: UpdateStatus = {
  current: '', latest: null, available: false, url: null, notes: null, published_at: null, checked_at: null, state: 'idle',
  message: null, source_dir: null, can_install: false, prebuilt_fallback: false, log_path: null,
};
const NO_DEVICE: DeviceSyncStatus = {
  name: '', direct: { on: false, port: null, addresses: [], error: null }, space: null, devices: [], progress: null, held: null, code: null,
  paused: null, files: null, elsewhere: [],
};

/** What a screen reads as it opens, and that the demo has none of. */
export const ANSWERS: Readonly<Record<string, unknown>> = {
  get_update_status: NO_UPDATE,
  device_sync_status: NO_DEVICE,
  old_app_status: null,
  get_meeting_audio: null,
  list_repos: [],
  list_connectors: [],
  get_permissions: { microphone: 'unknown', system_audio: 'unknown', accessibility: 'unknown', calendar: 'granted', available: false, platform: 'macos' },
};

const about = (why: DemoText, commands: string): Record<string, DemoText> => Object.fromEntries(words(commands).map((c) => [c, why]));

/** Why the others are refused; `other` when a command is in none of the lists. */
export const REFUSALS: Readonly<Record<string, DemoText>> = {
  ...about('listen', `
    start_meeting start_planned resume_stopped_meeting resume_meeting pause_meeting stop_meeting start_dictation stop_dictation
    set_keep_audio retry_transcription check_wake_word wake_test_record`),
  ...about('ai', `
    ask ask_history regenerate_report correlate retry_with_agent report_now translate_report translate_transcript
    transcript_translation_plan rewrite_memo assist_memo check_project_actions refresh_project_status prepare_questions
    generate_variants template_from_example test_agent`),
  ...about('read', `
    import_recording import_transcript import_transcript_batch import_memos import_archive import_meeting_file merge_meeting_file
    import_project import_project_file import_settings inspect_recording inspect_transcript inspect_transcript_batch
    inspect_memo_import inspect_archive inspect_meeting_file preview_project_file open_meeting_file
    pick_folder pick_recording pick_transcript pick_transcript_batch pick_memo_import
    add_memo_file add_memo_file_path add_context_file add_project_file`),
  ...about('write', `
    save_export save_extract save_extract_audio save_extract_file save_meeting_file save_memo_archive save_memo_file
    save_project_file save_selection_archive open_memo_file export_meeting_file export_extract_file export_project
    export_project_file export_project_markdown export_selection_archive export_settings preview_share_selection print_window`),
  ...about('sync', `
    pick_memo_sync_folder inspect_memo_sync_folder link_memo_folder device_sync_new_code device_sync_join
    device_sync_set_direct device_sync_set_space device_sync_now`),
  ...about('computer', `
    request_permission open_permission_settings check_update install_update restart_app link_cli install_steno_skill
    download_local_model delete_local_model delete_all_data
    list_calendar_sources add_calendar_source remove_calendar_source pick_calendar_file`),
};

/** The addresses that exist: the project's own. */
const REAL = /^https:\/\/(github\.com\/khairan-app\/|khairan\.app(\/|$))/;

export function demoBackend(lang: Lang, now: Date): Backend {
  const inner = fakeBackend(demoWorld(lang, now));
  const refuse = (why: DemoText) => apiError({ message: say(lang, why), code: UNAVAILABLE });
  return {
    ...inner,
    async invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
      if (Object.hasOwn(ANSWERS, cmd)) return structuredClone(ANSWERS[cmd]) as T;
      if (!WORKS.has(cmd)) {
        // For the tests: a screen may leave out what it could not read, without a word.
        console.debug(`[demo] refused: ${cmd}`);
        throw refuse(Object.hasOwn(REFUSALS, cmd) ? REFUSALS[cmd] : 'other');
      }
      try {
        return await inner.invoke<T>(cmd, args);
      } catch (e) {
        const { message, code } = apiError(e);
        // The fake backend fails in French only.
        const english = tIn('en', message);
        throw apiError({ message: lang === 'fr' ? message : english === message ? say(lang, 'failed') : english, code });
      }
    },
    async openExternal(url) {
      if (REAL.test(url)) window.open(url, '_blank', 'noopener');
      else toast(say(lang, 'madeUpLink'), 'info');
    },
    async audioUrl() {
      throw refuse('listen');
    },
  };
}

/** Takes the place of the one of `lib/mock.ts` in the demo's build (`vite.demo.config.ts`). */
export const createMockBackend = (): Backend => demoBackend(i18n.lang, new Date());
