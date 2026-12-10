import { useEffect, useMemo, useRef, useState } from "react";
import { EditorView, keymap, lineNumbers, highlightActiveLine } from "@codemirror/view";
import { EditorState } from "@codemirror/state";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { syntaxHighlighting, HighlightStyle } from "@codemirror/language";
import { tags as cmTags } from "@lezer/highlight";
import { oneDark } from "@codemirror/theme-one-dark";
import MarkdownIt from "markdown-it";
import hljs from "highlight.js";
import type { Note, Notebook } from "../types";
import type { Snippet } from "./CheatsheetPanel";
import { STATUSES } from "../types";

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

type EditorMode = "edit" | "preview" | "split";

function flattenNotebooks(
  notebooks: Notebook[]
): { nb: Notebook; depth: number }[] {
  const out: { nb: Notebook; depth: number }[] = [];
  const walk = (parentId: string | null, depth: number) => {
    for (const nb of notebooks.filter((x) => x.parent_id === parentId)) {
      out.push({ nb, depth });
      walk(nb.id, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}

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
          syntaxHighlighting(liveMarkdown),
          oneDark,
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
    return () => {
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
    const raw = insertRequest.snippet.insert;

    // "§" marks the placeholder zone to preselect after insertion
    const phStart = raw.indexOf("\u00a7");
    const phEnd = raw.lastIndexOf("\u00a7");
    const hasPh = phStart !== -1 && phEnd > phStart;
    const text = raw.replace(/\u00a7/g, "");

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
                {m === "edit" ? "✏️" : m === "split" ? "◫" : "👁"}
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
