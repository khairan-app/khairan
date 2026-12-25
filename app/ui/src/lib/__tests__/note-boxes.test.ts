// The boxes « Décisions & actions » lists (#1324) are those the note editor shows. The core reads
// them (`db/note_boxes.rs`); both follow the cases of `fixtures/notes/task-boxes.json`.
import { describe, expect, it } from 'vitest';
import { noteMarkdown } from '../editor/noteMarkdown';
import cases from '../../../../../fixtures/notes/task-boxes.json';

/** The lines of the task markers of the editor's syntax tree, from 1. */
function boxLines(body: string): number[] {
  const lines: number[] = [];
  noteMarkdown.parser.parse(body).iterate({
    enter: (node) => {
      if (node.name === 'TaskMarker') lines.push(body.slice(0, node.from).split('\n').length);
    },
  });
  return lines;
}

describe('task boxes', () => {
  it.each(cases as { name: string; body: string; lines: number[] }[])('the editor shows those the core lists: $name', ({ body, lines }) => {
    expect(boxLines(body)).toEqual(lines);
  });
});
