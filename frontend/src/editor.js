import { Editor, Node, mergeAttributes } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import Link from "@tiptap/extension-link";
import Image from "@tiptap/extension-image";
import TaskList from "@tiptap/extension-task-list";
import TaskItem from "@tiptap/extension-task-item";
import Placeholder from "@tiptap/extension-placeholder";
import TurndownService from "turndown";
import { marked } from "marked";
import katex from "katex";
import DOMPurify from "dompurify";

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
const debounce = (fn, wait = 700) => {
  let timer;
  return (...args) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), wait);
  };
};

function setSaveState(state, text) {
  for (const el of $$("[data-save-state], #pf-save-state")) {
    el.className = `pf-save-state ${state || ""}`.trim();
    el.textContent = text || "ready";
    if (state) el.dataset.state = state;
    else delete el.dataset.state;
  }
}
function toast(message, error = false) {
  if (window.prefillToast) window.prefillToast(message, { error });
}
function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

const WikiLink = Link.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      "data-wikilink": {
        default: null,
        parseHTML: (element) => element.getAttribute("data-wikilink"),
        renderHTML: (attributes) =>
          attributes["data-wikilink"]
            ? {
                "data-wikilink": attributes["data-wikilink"],
                class: "wikilink",
              }
            : {},
      },
    };
  },
});

const Callout = Node.create({
  name: "callout",
  group: "block",
  content: "block+",
  defining: true,
  addAttributes() {
    return {
      title: {
        default: "NOTE",
        parseHTML: (element) => element.getAttribute("data-callout") || "NOTE",
        renderHTML: (attributes) => ({ "data-callout": attributes.title }),
      },
    };
  },
  parseHTML() {
    return [{ tag: "aside[data-callout]" }];
  },
  renderHTML({ node }) {
    return [
      "aside",
      mergeAttributes({ class: "callout", "data-callout": node.attrs.title }),
      0,
    ];
  },
  addCommands() {
    return {
      toggleCallout:
        () =>
        ({ commands }) =>
          commands.toggleNode(this.name, "paragraph"),
      insertCallout:
        () =>
        ({ commands }) =>
          commands.insertContent({
            type: this.name,
            attrs: { title: "NOTE" },
            content: [{ type: "paragraph" }],
          }),
    };
  },
});

const MathNode = Node.create({
  name: "math",
  group: "inline",
  inline: true,
  atom: true,
  addAttributes() {
    return {
      latex: {
        default: "",
        parseHTML: (element) => element.getAttribute("data-math") || "",
      },
      display: {
        default: false,
        parseHTML: (element) => element.classList.contains("math-display"),
        renderHTML: (attributes) =>
          attributes.display ? { "data-math-display": "true" } : {},
      },
    };
  },
  parseHTML() {
    return [{ tag: "span[data-math]" }];
  },
  renderHTML({ node }) {
    return [
      "span",
      mergeAttributes({
        class: `math-node${node.attrs.display ? " math-display" : ""}`,
        "data-math": node.attrs.latex,
      }),
      node.attrs.latex,
    ];
  },
  addNodeView() {
    return ({ node }) => {
      const dom = document.createElement("span");
      dom.className = `math-node${node.attrs.display ? " math-display" : ""}`;
      dom.setAttribute("data-math", node.attrs.latex);
      try {
        katex.render(node.attrs.latex, dom, {
          throwOnError: false,
          displayMode: Boolean(node.attrs.display),
        });
      } catch {
        dom.textContent = node.attrs.latex;
      }
      return { dom };
    };
  },
  addCommands() {
    return {
      insertMath:
        (latex, display = false) =>
        ({ commands }) =>
          commands.insertContent({
            type: this.name,
            attrs: { latex, display },
          }),
    };
  },
});

const BoardEmbed = Node.create({
  name: "boardEmbed",
  group: "block",
  atom: true,
  addAttributes() {
    return {
      boardId: {
        default: null,
        parseHTML: (element) => element.getAttribute("data-board-id"),
      },
      title: {
        default: "Whiteboard",
        parseHTML: (element) => element.getAttribute("data-board-title") || "Whiteboard",
      },
    };
  },
  parseHTML() {
    return [{ tag: "div[data-board-id]" }];
  },
  renderHTML({ node }) {
    return [
      "div",
      {
        class: "board-embed-node",
        "data-board-id": node.attrs.boardId,
        "data-board-title": node.attrs.title,
      },
      ["span", { class: "icon icon-sm" }, "dashboard"],
      ["span", { class: "grow truncate" }, node.attrs.title],
      ["span", { class: "pf-badge accent" }, "BOARD"],
    ];
  },
  addNodeView() {
    return ({ node }) => {
      const dom = document.createElement("div");
      dom.className = "board-embed-node";
      dom.setAttribute("data-board-id", node.attrs.boardId || "");
      dom.setAttribute("data-board-title", node.attrs.title || "Whiteboard");
      const icon = document.createElement("span");
      icon.className = "icon icon-sm";
      icon.textContent = "dashboard";
      const label = document.createElement("span");
      label.className = "grow truncate";
      label.textContent = node.attrs.title || "Whiteboard";
      const badge = document.createElement("span");
      badge.className = "pf-badge accent";
      badge.textContent = "BOARD";
      const link = document.createElement("a");
      link.className = "pf-btn sm";
      link.textContent = "Open";
      link.href = `/notes/${node.attrs.boardId}`;
      link.contentEditable = "false";
      dom.append(icon, label, badge, link);
      return { dom };
    };
  },
});

function makeTurndown() {
  const turndown = new TurndownService({
    headingStyle: "atx",
    hr: "---",
    bulletListMarker: "-",
    codeBlockStyle: "fenced",
    emDelimiter: "*",
  });
  turndown.addRule("strikethrough", {
    filter: ["del", "s"],
    replacement: (content) => `~~${content}~~`,
  });
  turndown.addRule("taskListItems", {
    filter: (node) =>
      node.nodeName === "LI" && node.getAttribute("data-type") === "taskItem",
    replacement: (content, node) => {
      const checked = node.getAttribute("data-checked") === "true";
      const text = content.replace(/\n/g, "\n  ").trim();
      return `${checked ? "- [x]" : "- [ ]"} ${text}\n`;
    },
  });
  turndown.addRule("wikilink", {
    filter: (node) =>
      node.nodeName === "A" &&
      (node.getAttribute("data-wikilink") ||
        node.getAttribute("href")?.startsWith("/notes/")),
    replacement: (content, node) => {
      const title = node.getAttribute("data-wikilink") || content.trim();
      const label = content.trim();
      return label && label !== title ? `[[${title}|${label}]]` : `[[${title}]]`;
    },
  });
  turndown.addRule("callout", {
    filter: (node) => node.nodeName === "ASIDE",
    replacement: (content, node) => {
      const title = node.getAttribute("data-callout") || "NOTE";
      const lines = content
        .trim()
        .split("\n")
        .map((line) => `> ${line}`.trimEnd());
      return `\n\n> [!${title}]\n${lines.join("\n")}\n\n`;
    },
  });
  turndown.addRule("math", {
    filter: (node) =>
      node.nodeName === "SPAN" && node.hasAttribute("data-math"),
    replacement: (_content, node) => {
      const latex = node.getAttribute("data-math") || "";
      return node.classList.contains("math-display") || node.getAttribute("data-math-display")
        ? `$$${latex}$$`
        : `$${latex}$`;
    },
  });
  turndown.addRule("boardEmbed", {
    filter: (node) =>
      node.nodeName === "DIV" && node.hasAttribute("data-board-id"),
    replacement: (_content, node) => {
      const title = node.getAttribute("data-board-title") || "Whiteboard";
      return `\n\n![[${title}]]\n\n`;
    },
  });
  turndown.addRule("highlight", {
    filter: ["mark"],
    replacement: (content) => `==${content}==`,
  });
  return turndown;
}

function wordStats(text) {
  const words = text.trim() ? text.trim().split(/\s+/).length : 0;
  return { words, chars: text.replace(/\s/g, "").length };
}

function submitSave(url, payload) {
  return fetch(url, {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(payload),
  }).then(async (response) => {
    if (!response.ok) {
      let message = "Couldn't save. Try again.";
      try {
        const body = await response.json();
        if (body.error) message = body.error;
      } catch {
        /* generic */
      }
      throw new Error(message);
    }
    return response.json();
  });
}

class RichEditor {
  constructor(root) {
    this.root = root;
    this.kind = root.dataset.editor || "note";
    this.saveUrl = root.dataset.saveUrl;
    this.noteId = root.dataset.noteId;
    this.titleInput = document.querySelector("[data-note-title]");
    this.source = document.querySelector("[data-source-editor]");
    this.preview = document.querySelector("[data-source-preview]");
    this.turndown = makeTurndown();
    this.dirty = false;
    this.saving = false;
    this.mode = root.dataset.mode || "live";
    this.lastSaved = "";
    this.suggest = null;
    this.suggestItems = [];
    this.suggestIndex = 0;
    this.matchStart = null;
    this.init();
  }

  initialHtml() {
    const holder = this.root.querySelector("[data-initial-html]");
    return holder?.value || "";
  }

  init() {
    if (this.mode === "live") this.initEditor();
    if (this.source) this.initSource();
    this.initTitle();
    this.initToolbar();
    this.initUploadButtons();
    setInterval(() => {
      if (this.dirty) this.save();
    }, 30000);
    window.addEventListener("beforeunload", (event) => {
      if (this.dirty) {
        event.preventDefault();
        event.returnValue = "";
      }
    });
  }

  initEditor() {
    const mount = this.root.querySelector("[data-tiptap]") || this.root;
    this.editor = new Editor({
      element: mount,
      extensions: [
        StarterKit.configure({
          heading: { levels: [1, 2, 3] },
          codeBlock: { HTMLAttributes: { class: "pf-code-block" } },
        }),
        WikiLink.configure({
          openOnClick: false,
          autolink: true,
          HTMLAttributes: { rel: "noopener noreferrer" },
        }),
        Image.configure({ inline: false, allowBase64: false }),
        TaskList,
        TaskItem.configure({ nested: true }),
        Placeholder.configure({
          placeholder: "Start writing. Type [[ to link a note, $ for math, or use the toolbar.",
        }),
        Callout,
        MathNode,
        BoardEmbed,
      ],
      content: this.initialHtml(),
      editorProps: {
        attributes: {
          class: "tiptap",
          spellcheck: this.root.dataset.spellcheck || "true",
        },
      },
      onUpdate: () => {
        this.dirty = true;
        this.updateCounts();
        this.updateToolbar();
        this.scheduleSave();
        this.detectWikiSuggest();
      },
      onSelectionUpdate: () => {
        this.updateToolbar();
        this.detectWikiSuggest();
      },
      onBlur: () => {
        this.hideSuggest();
      },
    });
    this.editor.commands.focus("end");
    this.updateCounts();
    this.updateToolbar();
    this.root.addEventListener("keydown", (event) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        this.save();
      }
    });
  }

  initSource() {
    const numbers = document.querySelector("[data-line-numbers]");
    const paint = () => {
      if (!numbers) return;
      const lines = this.source.value.split("\n").length;
      numbers.textContent = Array.from({ length: lines }, (_, i) => String(i + 1)).join("\n");
      if (this.preview) {
        try {
          this.preview.innerHTML = DOMPurify.sanitize(
            marked.parse(this.source.value, { breaks: false, gfm: true }),
            { ADD_ATTR: ["data-math", "data-math-display", "data-board-id", "data-board-title", "data-board-preview", "data-callout"] },
          );
          window.prefillRenderMath?.(this.preview);
        } catch {
          this.preview.textContent = this.source.value;
        }
      }
      this.updateCounts();
    };
    this.source.addEventListener("input", () => {
      this.dirty = true;
      paint();
      this.scheduleSave();
    });
    this.source.addEventListener("scroll", () => {
      if (numbers) numbers.scrollTop = this.source.scrollTop;
    });
    paint();
  }

  initTitle() {
    if (!this.titleInput) return;
    this.titleInput.addEventListener("input", () => {
      this.dirty = true;
      this.scheduleSave();
      window.prefillRefreshTab?.(this.titleInput.value);
    });
    this.titleInput.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        this.save();
        this.editor?.commands.focus("start");
      }
    });
  }

  initToolbar() {
    this.root.closest(".pf-note-wrap, .pf-writing-page")?.querySelectorAll("[data-cmd]").forEach((button) => {
      button.addEventListener("mousedown", (event) => event.preventDefault());
      button.addEventListener("click", () => this.runCommand(button.dataset.cmd));
    });
  }

  initUploadButtons() {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "image/png,image/jpeg,image/gif,image/webp,image/avif";
    input.hidden = true;
    document.body.appendChild(input);
    this.imageInput = input;
    input.addEventListener("change", async () => {
      if (!input.files?.[0]) return;
      await this.uploadImage(input.files[0]);
      input.value = "";
    });
  }

  async uploadImage(file) {
    const form = new FormData();
    form.append("file", file);
    setSaveState("saving", "uploading image…");
    try {
      const response = await fetch("/media", { method: "POST", body: form });
      if (!response.ok) {
        let message = "Upload failed.";
        try {
          const body = await response.json();
          if (body.error) message = body.error;
        } catch {
          /* generic */
        }
        throw new Error(message);
      }
      const media = await response.json();
      this.editor?.chain().focus().setImage({ src: media.url, alt: file.name }).run();
      if (this.source) {
        const insertion = `\n![${file.name}](${media.url})\n`;
        const start = this.source.selectionStart;
        this.source.setRangeText(insertion, start, this.source.selectionEnd, "end");
        this.source.dispatchEvent(new Event("input"));
      }
      this.dirty = true;
      this.save();
    } catch (error) {
      setSaveState("error", "upload failed");
      toast(error.message || "Couldn't upload that image.", true);
    }
  }

  runCommand(command) {
    const editor = this.editor;
    if (!editor) return;
    const chain = editor.chain().focus();
    switch (command) {
      case "bold": chain.toggleBold().run(); break;
      case "italic": chain.toggleItalic().run(); break;
      case "strike": chain.toggleStrike().run(); break;
      case "code": chain.toggleCode().run(); break;
      case "h1": chain.toggleHeading({ level: 1 }).run(); break;
      case "h2": chain.toggleHeading({ level: 2 }).run(); break;
      case "h3": chain.toggleHeading({ level: 3 }).run(); break;
      case "bullet": chain.toggleBulletList().run(); break;
      case "ordered": chain.toggleOrderedList().run(); break;
      case "task": chain.toggleTaskList().run(); break;
      case "quote": chain.toggleBlockquote().run(); break;
      case "codeblock": chain.toggleCodeBlock().run(); break;
      case "callout": chain.insertCallout().run(); break;
      case "undo": chain.undo().run(); break;
      case "redo": chain.redo().run(); break;
      case "link": {
        const previous = editor.getAttributes("link").href;
        const url = window.prompt("Link URL", previous || "https://");
        if (url === null) return;
        if (url === "") editor.chain().focus().extendMarkRange("link").unsetLink().run();
        else editor.chain().focus().extendMarkRange("link").setLink({ href: url }).run();
        this.dirty = true;
        this.scheduleSave();
        break;
      }
      case "wiki": this.insertWikiLinkDialog(); break;
      case "image": this.imageInput.click(); break;
      case "board": this.chooseBoard(); break;
      case "math": {
        const latex = window.prompt("LaTeX", "O(n \\log n)");
        if (latex) {
          chain.insertMath(latex, false).run();
          this.dirty = true;
          this.scheduleSave();
        }
        break;
      }
      case "mathblock": {
        const latex = window.prompt("Display LaTeX", "\\sum_{i=1}^{n} i");
        if (latex) {
          chain.insertMath(latex, true).run();
          this.dirty = true;
          this.scheduleSave();
        }
        break;
      }
      default:
        break;
    }
    this.updateToolbar();
  }

  updateToolbar() {
    if (!this.editor) return;
    const active = {
      bold: this.editor.isActive("bold"),
      italic: this.editor.isActive("italic"),
      strike: this.editor.isActive("strike"),
      code: this.editor.isActive("code"),
      h1: this.editor.isActive("heading", { level: 1 }),
      h2: this.editor.isActive("heading", { level: 2 }),
      h3: this.editor.isActive("heading", { level: 3 }),
      bullet: this.editor.isActive("bulletList"),
      ordered: this.editor.isActive("orderedList"),
      task: this.editor.isActive("taskList"),
      quote: this.editor.isActive("blockquote"),
      codeblock: this.editor.isActive("codeBlock"),
      callout: this.editor.isActive("callout"),
    };
    this.root.closest(".pf-note-wrap, .pf-writing-page")?.querySelectorAll("[data-cmd]").forEach((button) => {
      button.classList.toggle("active", Boolean(active[button.dataset.cmd]));
    });
  }

  getMarkdown() {
    if (this.source && this.mode === "source") return this.source.value;
    if (!this.editor) return "";
    return this.turndown.turndown(this.editor.getHTML());
  }

  getPlainText() {
    if (this.source && this.mode === "source") return this.source.value;
    return this.editor?.getText() || "";
  }

  updateCounts() {
    const { words, chars } = wordStats(this.getPlainText());
    for (const el of $$("[data-word-count], #pf-word-count"))
      el.textContent = `${words} words · ${chars} chars`;
    const footer = $("[data-editor-count]");
    if (footer) footer.textContent = `${words} words · ${chars} characters`;
  }

  scheduleSave = debounce(() => this.save(), 850);

  async save() {
    if (this.saving || !this.saveUrl) return;
    const markdown = this.getMarkdown();
    const title = this.titleInput?.value;
    if (markdown === this.lastSaved && (!title || title === this.lastTitle)) return;
    this.saving = true;
    setSaveState("saving", "saving…");
    try {
      const payload = { markdown };
      if (title !== undefined) payload.title = title;
      const data = await submitSave(this.saveUrl, payload);
      this.lastSaved = markdown;
      this.lastTitle = title;
      this.dirty = false;
      setSaveState("saved", data.saved_at ? "saved" : "saved");
      if (typeof data.word_count === "number") {
        for (const el of $$("[data-word-count], #pf-word-count"))
          el.textContent = `${data.word_count} words`;
      }
      window.dispatchEvent(new CustomEvent("prefill:saved", { detail: data }));
    } catch (error) {
      setSaveState("error", "not saved");
      toast(error.message || "Couldn't save. Try again.", true);
    } finally {
      this.saving = false;
    }
  }

  detectWikiSuggest() {
    if (!this.editor || this.mode !== "live") return;
    const { state } = this.editor;
    const { from, to } = state.selection;
    if (from !== to) {
      this.hideSuggest();
      return;
    }
    const textBefore = state.doc.textBetween(Math.max(0, from - 80), from, "\n", " ");
    const match = textBefore.match(/\[\[([^\[\]\n]{0,80})$/);
    if (!match) {
      this.hideSuggest();
      return;
    }
    const query = match[1];
    this.matchStart = from - query.length - 2;
    if (!this.suggest) this.createSuggest();
    this.positionSuggest();
    this.fetchSuggest(query);
  }

  createSuggest() {
    const panel = document.createElement("div");
    panel.className = "pf-suggest";
    panel.dataset.wikiSuggest = "true";
    panel.innerHTML = '<div class="pf-suggest-head">Link a note</div><div data-suggest-list></div>';
    document.body.appendChild(panel);
    panel.addEventListener("mousedown", (event) => event.preventDefault());
    this.suggest = panel;
    document.addEventListener("keydown", (event) => {
      if (!this.suggest || this.suggest.hidden) return;
      if (event.key === "ArrowDown") {
        event.preventDefault();
        this.suggestIndex = (this.suggestIndex + 1) % Math.max(1, this.suggestItems.length);
        this.paintSuggest();
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        this.suggestIndex = (this.suggestIndex - 1 + this.suggestItems.length) % Math.max(1, this.suggestItems.length);
        this.paintSuggest();
      } else if (event.key === "Enter" && this.suggestItems.length) {
        event.preventDefault();
        this.insertSuggest(this.suggestItems[this.suggestIndex]);
      } else if (event.key === "Escape") {
        this.hideSuggest();
      }
    }, true);
  }

  positionSuggest() {
    if (!this.suggest || !this.editor) return;
    const coords = this.editor.view.coordsAtPos(this.editor.state.selection.from);
    const width = 320;
    let left = coords.left;
    if (left + width > window.innerWidth - 12) left = window.innerWidth - width - 12;
    this.suggest.style.position = "fixed";
    this.suggest.style.left = `${Math.max(12, left)}px`;
    this.suggest.style.top = `${Math.min(window.innerHeight - 220, coords.bottom + 4)}px`;
    this.suggest.hidden = false;
  }

  hideSuggest() {
    if (this.suggest) this.suggest.hidden = true;
  }

  async fetchSuggest(query) {
    try {
      const items = await fetch(`/api/wikilinks?q=${encodeURIComponent(query)}`, {
        headers: { Accept: "application/json" },
        credentials: "same-origin",
      }).then((response) => (response.ok ? response.json() : []));
      this.suggestItems = items.slice(0, 8);
      this.suggestIndex = 0;
      this.paintSuggest();
    } catch {
      this.hideSuggest();
    }
  }

  paintSuggest() {
    if (!this.suggest) return;
    const list = this.suggest.querySelector("[data-suggest-list]");
    if (!this.suggestItems.length) {
      list.innerHTML = '<div class="pf-palette-empty">No matching note. Keep typing to create an unresolved link.</div>';
      return;
    }
    list.innerHTML = this.suggestItems
      .map(
        (item, index) =>
          `<button type="button" class="pf-suggest-item${index === this.suggestIndex ? " selected" : ""}" data-suggest-index="${index}"><span class="icon icon-sm">${item.kind === "board" ? "dashboard" : "description"}</span><span class="grow truncate">${escapeHtml(item.title)}</span><span class="tiny muted">${escapeHtml(item.subtitle || "")}</span></button>`,
      )
      .join("");
    list.querySelectorAll("[data-suggest-index]").forEach((button) =>
      button.addEventListener("click", () => this.insertSuggest(this.suggestItems[Number(button.dataset.suggestIndex)])),
    );
  }

  insertSuggest(item) {
    if (!item || !this.editor) return;
    const pos = this.editor.state.selection.from;
    this.editor
      .chain()
      .focus()
      .deleteRange({ from: this.matchStart, to: pos })
      .setMark("link", {
        href: `/notes/${item.id}`,
        "data-wikilink": item.title,
      })
      .insertContent(item.title)
      .unsetMark("link")
      .insertContent(" ")
      .run();
    this.hideSuggest();
    this.dirty = true;
    this.scheduleSave();
  }

  insertWikiLinkDialog() {
    if (!this.editor) return;
    const query = window.prompt("Link a note by title", "");
    if (!query) return;
    fetch(`/api/wikilinks?q=${encodeURIComponent(query)}`, {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    })
      .then((response) => response.json())
      .then((items) => {
        if (!items[0]) {
          this.editor.chain().focus().insertContent(`[[${query}]]`).run();
        } else {
          const item = items[0];
          this.editor
            .chain()
            .focus()
            .setMark("link", { href: `/notes/${item.id}`, "data-wikilink": item.title })
            .insertContent(item.title)
            .unsetMark("link")
            .run();
        }
        this.dirty = true;
        this.scheduleSave();
      });
  }

  chooseBoard() {
    const overlay = document.createElement("div");
    overlay.className = "pf-overlay center";
    overlay.innerHTML = `
      <div class="pf-dialog confirm" role="dialog" aria-modal="true">
        <div class="pf-dialog-head"><span>EMBED A WHITEBOARD</span><button class="pf-dialog-close" type="button" aria-label="Close"><span class="icon">close</span></button></div>
        <div class="pf-palette-input"><input type="text" placeholder="Search boards…" aria-label="Search boards"></div>
        <div class="pf-palette-list" style="max-height:280px"></div>
        <div class="pf-dialog-foot"><span>Embedded boards are editable in place.</span></div>
      </div>`;
    document.body.appendChild(overlay);
    const input = overlay.querySelector("input");
    const list = overlay.querySelector(".pf-palette-list");
    const close = () => overlay.remove();
    overlay.querySelector(".pf-dialog-close").addEventListener("click", close);
    overlay.addEventListener("mousedown", (event) => {
      if (event.target === overlay) close();
    });
    let items = [];
    const load = async (query) => {
      try {
        items = await fetch(`/api/picker?kind=board&q=${encodeURIComponent(query)}`, {
          headers: { Accept: "application/json" },
          credentials: "same-origin",
        }).then((response) => response.json());
        list.innerHTML = items
          .map(
            (item) =>
              `<button type="button" class="pf-palette-item" data-board-pick="${item.id}" data-board-title="${escapeHtml(item.title)}"><span class="icon icon-sm">dashboard</span><span class="grow truncate">${escapeHtml(item.title)}</span></button>`,
          )
          .join("") || '<div class="pf-palette-empty">No boards yet.</div>';
        list.querySelectorAll("[data-board-pick]").forEach((button) =>
          button.addEventListener("click", () => {
            this.editor
              .chain()
              .focus()
              .insertContent({
                type: "boardEmbed",
                attrs: { boardId: button.dataset.boardPick, title: button.dataset.boardTitle },
              })
              .run();
            this.dirty = true;
            this.scheduleSave();
            close();
          }),
        );
      } catch {
        list.innerHTML = '<div class="pf-palette-empty">Couldn\'t load boards.</div>';
      }
    };
    input.addEventListener("input", debounce(() => load(input.value), 120));
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && items[0]) {
        this.editor
          .chain()
          .focus()
          .insertContent({
            type: "boardEmbed",
            attrs: { boardId: items[0].id, title: items[0].title },
          })
          .run();
        this.dirty = true;
        this.scheduleSave();
        close();
      }
      if (event.key === "Escape") close();
    });
    load("");
    setTimeout(() => input.focus(), 20);
  }
}

function setup() {
  $$("[data-editor]").forEach((root) => {
    if (root.dataset.editorMounted === "yes") return;
    root.dataset.editorMounted = "yes";
    new RichEditor(root);
  });
  $$("[data-source-editor]").forEach((source) => {
    if (source.dataset.sourceMounted === "yes") return;
    source.dataset.sourceMounted = "yes";
  });
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", setup);
} else {
  setup();
}

window.prefillEditor = { RichEditor };
