import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { EditorView, keymap, lineNumbers, highlightActiveLine } from "@codemirror/view";
import { EditorState, Compartment } from "@codemirror/state";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { syntaxHighlighting, HighlightStyle } from "@codemirror/language";
import { tags as cmTags } from "@lezer/highlight";
import { oneDark } from "@codemirror/theme-one-dark";
import MarkdownIt from "markdown-it";
import hljs from "highlight.js";
import type { Note, Notebook } from "../types";
import type { Snippet } from "./CheatsheetPanel";
import { flattenNotebooks } from "../lib/notebooks";
import { parseSnippet } from "../lib/snippets";
import { STATUSES } from "../types";
import { getTheme, onThemeChange, type Theme } from "../lib/theme";

const escapeHtml = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

const md = new MarkdownIt({
  html: false,
  linkify: true,
  highlight: (str: string, lang: string): string => {
    if (lang && hljs.getLanguage(lang)) {
      try {
        return `<pre class="hljs"><code>${hljs.highlight(str, { language: lang }).value}</code></pre>`;
      } catch {
        /* fall through */
      }
    }
    return `<pre class="hljs"><code>${escapeHtml(str)}</code></pre>`;
  },
});

interface Props {
  note: Note;
  notebooks: Notebook[];
  trashed: boolean;
  onChange: (id: string, title: string, content: string, tags: string[]) => void;
  onMove: (id: string, notebookId: string | null) => void;
  onSetStatus: (id: string, status: string) => void;
  onDelete: (id: string) => void;
  onPurge: (id: string) => void;
  onRestore: (id: string) => void;
  insertRequest: { snippet: Snippet; n: number } | null;
}

// live-styled markdown: headings render large and colored, syntax marks dimmed
const liveMarkdown = HighlightStyle.define([
  { tag: cmTags.heading1, fontSize: "1.55em", fontWeight: "700", color: "#c678dd" },
  { tag: cmTags.heading2, fontSize: "1.35em", fontWeight: "700", color: "#c678dd" },
  { tag: cmTags.heading3, fontSize: "1.2em", fontWeight: "600", color: "#c678dd" },
  { tag: cmTags.heading4, fontSize: "1.1em", fontWeight: "600", color: "#c678dd" },
  { tag: cmTags.strong, fontWeight: "700", color: "#e5c07b" },
  { tag: cmTags.emphasis, fontStyle: "italic", color: "#98c379" },
  { tag: cmTags.strikethrough, textDecoration: "line-through", color: "#7f8490" },
  { tag: cmTags.monospace, fontFamily: "'SF Mono', Menlo, monospace", color: "#e06c75", backgroundColor: "#ffffff0a", borderRadius: "3px" },
  { tag: cmTags.link, color: "#61afef", textDecoration: "underline" },
  { tag: cmTags.url, color: "#61afef99" },
  { tag: cmTags.quote, color: "#7f8490", fontStyle: "italic" },
  { tag: cmTags.processingInstruction, color: "#5c6270", fontSize: "0.85em" },
  { tag: cmTags.contentSeparator, color: "#5c6270" },
]);

// light counterparts — colors chosen for sufficient contrast on white,
// same hue families as the dark palette for a consistent identity
const liveMarkdownLight = HighlightStyle.define([
  { tag: cmTags.heading1, fontSize: "1.55em", fontWeight: "700", color: "#8250df" },
  { tag: cmTags.heading2, fontSize: "1.35em", fontWeight: "700", color: "#8250df" },
  { tag: cmTags.heading3, fontSize: "1.2em", fontWeight: "600", color: "#8250df" },
  { tag: cmTags.heading4, fontSize: "1.1em", fontWeight: "600", color: "#8250df" },
  { tag: cmTags.strong, fontWeight: "700", color: "#9a6700" },
  { tag: cmTags.emphasis, fontStyle: "italic", color: "#1a7f37" },
  { tag: cmTags.strikethrough, textDecoration: "line-through", color: "#6e7781" },
  { tag: cmTags.monospace, fontFamily: "'SF Mono', Menlo, monospace", color: "#cf222e", backgroundColor: "#1c23300d", borderRadius: "3px" },
  { tag: cmTags.link, color: "#0969da", textDecoration: "underline" },
  { tag: cmTags.url, color: "#0969da99" },
  { tag: cmTags.quote, color: "#57606a", fontStyle: "italic" },
  { tag: cmTags.processingInstruction, color: "#8c959f", fontSize: "0.85em" },
  { tag: cmTags.contentSeparator, color: "#8c959f" },
]);

// light base theme replacing oneDark — every surface detail specified
// (gutters, cursor, selection, active line) since CM defaults assume white-on-white
const cmLightTheme = EditorView.theme(
  {
    "&": { backgroundColor: "transparent", color: "#1c2330" },
    ".cm-content": { caretColor: "#1c2330" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "#1c2330" },
    ".cm-activeLine": { backgroundColor: "#1c2b4508" },
    ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
      backgroundColor: "#2563eb2b !important",
    },
    ".cm-gutters": {
      backgroundColor: "transparent",
      color: "#a4adbb",
      border: "none",
    },
    ".cm-activeLineGutter": { backgroundColor: "#1c2b4508", color: "#4d5766" },
    ".cm-lineNumbers .cm-gutterElement": { padding: "0 8px 0 12px" },
  },
  { dark: false },
);

// compartment allows live swapping when the user toggles the theme,
// without recreating the editor (undo history is preserved)
const cmThemeCompartment = new Compartment();

function cmLook(theme: Theme) {
  return theme === "light"
    ? [cmLightTheme, syntaxHighlighting(liveMarkdownLight)]
    : [oneDark, syntaxHighlighting(liveMarkdown)];
}

// mode icons — coherent stroke SVG set, inherits currentColor so it
// follows the active theme (unlike emoji which keep their own colors)
const iconProps = {
  width: 15, height: 15, viewBox: "0 0 24 24", fill: "none",
  stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round",
} as const;

const MODE_ICONS: Record<EditorMode, ReactNode> = {
  // pen writing a line — editing
  edit: (
    <svg {...iconProps}>
      <path d="M12 20h9" />
      <path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z" />
    </svg>
  ),
  // two columns — side by side
  split: (
    <svg {...iconProps}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M12 4v16" />
    </svg>
  ),
  // document with text lines — rendered result
  preview: (
    <svg {...iconProps}>
      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z" />
      <path d="M14 2v6h6" />
      <path d="M8 13h8" />
      <path d="M8 17h5" />
    </svg>
  ),
};

type EditorMode = "edit" | "preview" | "split";


export default function Editor(props: Props) {
  const { note } = props;
  const editorHostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const [mode, setMode] = useState<EditorMode>("split");
  const [tagInput, setTagInput] = useState("");
  const noteRef = useRef(note);
  noteRef.current = note;

  // Create / recreate the CodeMirror view when switching notes
  useEffect(() => {
    if (!editorHostRef.current) return;
    const view = new EditorView({
      state: EditorState.create({
        doc: note.content,
        extensions: [
          lineNumbers(),
          highlightActiveLine(),
          history(),
          keymap.of([...defaultKeymap, ...historyKeymap]),
          markdown({ base: markdownLanguage }),
          cmThemeCompartment.of(cmLook(getTheme())),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) {
              const n = noteRef.current;
              props.onChange(n.id, n.title, update.state.doc.toString(), n.tags);
            }
          }),
          EditorView.theme({
            "&": { height: "100%", fontSize: "14px" },
            ".cm-scroller": { fontFamily: "'SF Mono', Menlo, monospace" },
          }),
        ],
      }),
      parent: editorHostRef.current,
    });
    viewRef.current = view;
    const unsubscribe = onThemeChange(() => {
      view.dispatch({
        effects: cmThemeCompartment.reconfigure(cmLook(getTheme())),
      });
    });
    return () => {
      unsubscribe();
      view.destroy();
      viewRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [note.id]);

  // Insert markdown snippets coming from the cheatsheet panel
  const insertRequest = props.insertRequest;
  useEffect(() => {
    if (!insertRequest) return;
    const view = viewRef.current;
    if (!view) return;
    const parsed = parseSnippet(insertRequest.snippet.insert);
    const phStart = parsed.selStart ?? -1;
    const phEnd = parsed.selEnd ?? -1;
    const hasPh = parsed.selStart !== null;
    const text = parsed.text;

    const pos = view.state.selection.main.from;
    const line = view.state.doc.lineAt(pos);
    // block-level snippets start on their own line
    const needsNewline = !!insertRequest.snippet.block && pos !== line.from;
    const insert = (needsNewline ? "\n" : "") + text;
    const insertPos = pos;

    view.dispatch({
      changes: { from: view.state.selection.main.from, to: view.state.selection.main.to, insert },
      selection: hasPh
        ? { anchor: insertPos + (needsNewline ? 1 : 0) + phStart, head: insertPos + (needsNewline ? 1 : 0) + phEnd - 1 }
        : { anchor: insertPos + insert.length },
    });
    view.focus();
  }, [insertRequest]);

  const html = useMemo(
    () => md.render(note.content || ""),
    [note.content]
  );

  // CodeMirror needs to re-measure when it becomes visible again
  useEffect(() => {
    if (mode !== "preview") {
      viewRef.current?.requestMeasure();
    }
  }, [mode]);

  const addTag = () => {
    const t = tagInput.trim().replace(/^#/, "");
    if (t && !note.tags.includes(t)) {
      props.onChange(note.id, note.title, note.content, [...note.tags, t]);
    }
    setTagInput("");
  };

  const removeTag = (t: string) => {
    props.onChange(
      note.id,
      note.title,
      note.content,
      note.tags.filter((x) => x !== t)
    );
  };

  return (
    <div className="editor-pane">
      <div className="editor-toolbar">
        <input
          className="editor-title"
          placeholder="Titre…"
          value={note.title}
          onChange={(e) =>
            props.onChange(note.id, e.target.value, note.content, note.tags)
          }
        />
        <div className="editor-actions">
          <div className="mode-switch">
            {(["edit", "split", "preview"] as EditorMode[]).map((m) => (
              <button
                key={m}
                className={`mode-btn ${mode === m ? "active" : ""}`}
                onClick={() => setMode(m)}
                title={m === "edit" ? "Éditer" : m === "split" ? "Côte à côte" : "Aperçu"}
              >
                {MODE_ICONS[m]}
              </button>
            ))}
          </div>
          {props.trashed ? (
            <>
              <button className="btn restore-btn" onClick={() => props.onRestore(note.id)}>
                Restaurer
              </button>
              <button
                className="btn btn-ghost btn-danger"
                title="Supprimer définitivement"
                onClick={() => props.onPurge(note.id)}
              >
                Supprimer définitivement
              </button>
            </>
          ) : (
            <button
              className="btn btn-ghost btn-danger icon-only"
              title="Mettre à la corbeille"
              onClick={() => props.onDelete(note.id)}
            >
              🗑
            </button>
          )}
        </div>
      </div>

      <div className="editor-meta-row">
        <select
          className="chip-select"
          value={note.notebook_id ?? ""}
          onChange={(e) => props.onMove(note.id, e.target.value || null)}
          title="Notebook"
        >
          <option value="">📥 Inbox</option>
          {flattenNotebooks(props.notebooks).map(({ nb, depth }) => (
            <option key={nb.id} value={nb.id}>
              {"\u00a0\u00a0".repeat(depth)}
              {depth > 0 ? "↳ " : "📓 "}
              {nb.name}
            </option>
          ))}
        </select>
        <select
          className={`chip-select status-select ${note.status !== "none" ? "has-status" : ""}`}
          value={note.status}
          onChange={(e) => props.onSetStatus(note.id, e.target.value)}
          title="Statut"
        >
          <option value="none">○ Statut</option>
          {STATUSES.map((s) => (
            <option key={s.id} value={s.id}>
              {s.id === "active" ? "●" : s.id === "onhold" ? "◐" : s.id === "completed" ? "✓" : "✕"} {s.label}
            </option>
          ))}
        </select>
      </div>

      <div className="editor-tags">
        {note.tags.map((t) => (
          <span key={t} className="tag-chip" onClick={() => removeTag(t)}>
            #{t} ×
          </span>
        ))}
        <input
          className="tag-input"
          placeholder="+ tag"
          value={tagInput}
          onChange={(e) => setTagInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") addTag();
          }}
          onBlur={addTag}
        />
      </div>

      <div className={`editor-body mode-${mode}`}>
        <div
          className={`editor-cm ${mode === "preview" ? "hidden-pane" : ""}`}
          ref={editorHostRef}
        />
        {mode !== "edit" && (
          <div
            className="editor-preview markdown-body"
            dangerouslySetInnerHTML={{ __html: html }}
          />
        )}
      </div>
    </div>
  );
}
