// The languages a note's fenced code block may name (#1177), each loaded the first time a note
// holds a block in it: every `import()` below is a separate chunk of the bundle, served by the app
// itself. A short list rather than `@codemirror/language-data`: that one also names Markdown, whose
// package the editor already holds, and loading it from there pulled the HTML, CSS and JavaScript
// grammars into the main bundle (+215 kB). The Lezer grammars are those already installed with
// `@codemirror/lang-markdown`; the other languages use `@codemirror/legacy-modes` (CodeMirror 5's
// modes, one small file each).
import { LanguageDescription, LanguageSupport, StreamLanguage, type StreamParser } from '@codemirror/language';

const legacy = (parser: StreamParser<unknown>) => new LanguageSupport(StreamLanguage.define(parser));

/** `name`, known by every spelling in `alias` (lower case), loaded by `load`. */
const lang = (name: string, alias: string[], load: () => Promise<LanguageSupport>) =>
  LanguageDescription.of({ name, alias, load });

export const codeLanguages: readonly LanguageDescription[] = [
  lang('JavaScript', ['javascript', 'js', 'mjs', 'cjs', 'node'], () => import('@codemirror/lang-javascript').then((m) => m.javascript())),
  lang('JSX', ['jsx'], () => import('@codemirror/lang-javascript').then((m) => m.javascript({ jsx: true }))),
  lang('TypeScript', ['typescript', 'ts', 'mts', 'cts'], () =>
    import('@codemirror/lang-javascript').then((m) => m.javascript({ typescript: true })),
  ),
  lang('TSX', ['tsx'], () => import('@codemirror/lang-javascript').then((m) => m.javascript({ jsx: true, typescript: true }))),
  lang('JSON', ['json', 'json5', 'jsonc'], () => import('@codemirror/legacy-modes/mode/javascript').then((m) => legacy(m.json))),
  lang('CSS', ['css'], () => import('@codemirror/lang-css').then((m) => m.css())),
  lang('SCSS', ['scss'], () => import('@codemirror/legacy-modes/mode/css').then((m) => legacy(m.sCSS))),
  lang('Less', ['less'], () => import('@codemirror/legacy-modes/mode/css').then((m) => legacy(m.less))),
  lang('HTML', ['html', 'htm', 'xhtml'], () => import('@codemirror/lang-html').then((m) => m.html())),
  lang('XML', ['xml', 'svg', 'plist', 'xsd', 'xsl'], () => import('@codemirror/legacy-modes/mode/xml').then((m) => legacy(m.xml))),
  lang('Rust', ['rust', 'rs'], () => import('@codemirror/legacy-modes/mode/rust').then((m) => legacy(m.rust))),
  lang('Python', ['python', 'py', 'python3'], () => import('@codemirror/legacy-modes/mode/python').then((m) => legacy(m.python))),
  lang('Shell', ['bash', 'sh', 'shell', 'zsh', 'shellscript'], () =>
    import('@codemirror/legacy-modes/mode/shell').then((m) => legacy(m.shell)),
  ),
  lang('PowerShell', ['powershell', 'ps1', 'pwsh'], () =>
    import('@codemirror/legacy-modes/mode/powershell').then((m) => legacy(m.powerShell)),
  ),
  lang('SQL', ['sql'], () => import('@codemirror/legacy-modes/mode/sql').then((m) => legacy(m.standardSQL))),
  lang('PostgreSQL', ['postgresql', 'postgres', 'psql', 'pgsql'], () =>
    import('@codemirror/legacy-modes/mode/sql').then((m) => legacy(m.pgSQL)),
  ),
  lang('MySQL', ['mysql', 'mariadb'], () => import('@codemirror/legacy-modes/mode/sql').then((m) => legacy(m.mySQL))),
  lang('SQLite', ['sqlite'], () => import('@codemirror/legacy-modes/mode/sql').then((m) => legacy(m.sqlite))),
  lang('YAML', ['yaml', 'yml'], () => import('@codemirror/legacy-modes/mode/yaml').then((m) => legacy(m.yaml))),
  lang('TOML', ['toml'], () => import('@codemirror/legacy-modes/mode/toml').then((m) => legacy(m.toml))),
  lang('INI', ['ini', 'properties', 'cfg'], () => import('@codemirror/legacy-modes/mode/properties').then((m) => legacy(m.properties))),
  lang('Go', ['go', 'golang'], () => import('@codemirror/legacy-modes/mode/go').then((m) => legacy(m.go))),
  lang('C', ['c', 'h'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.c))),
  lang('C++', ['cpp', 'c++', 'cc', 'cxx', 'hpp'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.cpp))),
  lang('C#', ['csharp', 'cs', 'c#'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.csharp))),
  lang('Java', ['java'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.java))),
  lang('Kotlin', ['kotlin', 'kt', 'kts'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.kotlin))),
  lang('Scala', ['scala'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.scala))),
  lang('Dart', ['dart'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.dart))),
  lang('Objective-C', ['objective-c', 'objc'], () => import('@codemirror/legacy-modes/mode/clike').then((m) => legacy(m.objectiveC))),
  lang('Swift', ['swift'], () => import('@codemirror/legacy-modes/mode/swift').then((m) => legacy(m.swift))),
  lang('Ruby', ['ruby', 'rb'], () => import('@codemirror/legacy-modes/mode/ruby').then((m) => legacy(m.ruby))),
  lang('Lua', ['lua'], () => import('@codemirror/legacy-modes/mode/lua').then((m) => legacy(m.lua))),
  lang('R', ['r'], () => import('@codemirror/legacy-modes/mode/r').then((m) => legacy(m.r))),
  lang('Perl', ['perl', 'pl'], () => import('@codemirror/legacy-modes/mode/perl').then((m) => legacy(m.perl))),
  lang('Haskell', ['haskell', 'hs'], () => import('@codemirror/legacy-modes/mode/haskell').then((m) => legacy(m.haskell))),
  lang('Diff', ['diff', 'patch'], () => import('@codemirror/legacy-modes/mode/diff').then((m) => legacy(m.diff))),
  lang('Dockerfile', ['dockerfile', 'docker'], () =>
    import('@codemirror/legacy-modes/mode/dockerfile').then((m) => legacy(m.dockerFile)),
  ),
  lang('Protocol Buffers', ['protobuf', 'proto'], () => import('@codemirror/legacy-modes/mode/protobuf').then((m) => legacy(m.protobuf))),
  lang('Nginx', ['nginx'], () => import('@codemirror/legacy-modes/mode/nginx').then((m) => legacy(m.nginx))),
];
