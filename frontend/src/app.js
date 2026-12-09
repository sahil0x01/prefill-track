import katex from "katex";

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
const isTyping = (el) =>
  el && (el.matches("input, textarea, select") || el.isContentEditable);
const debounce = (fn, wait = 250) => {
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

function toast(message, { error = false, action = null, timeout = 4200 } = {}) {
  let stack = $("#pf-toasts");
  if (!stack) {
    stack = document.createElement("div");
    stack.id = "pf-toasts";
    stack.className = "pf-toast-stack";
    stack.setAttribute("aria-live", "polite");
    document.body.appendChild(stack);
  }
  const node = document.createElement("div");
  node.className = "pf-toast";
  node.setAttribute("role", error ? "alert" : "status");
  const icon = document.createElement("span");
  icon.className = `icon icon-sm ${error ? "danger" : "success"}`;
  icon.textContent = error ? "error" : "check_circle";
  const text = document.createElement("span");
  text.className = "grow";
  text.textContent = message;
  node.append(icon, text);
  if (action) {
    const link = document.createElement("a");
    link.href = action.href;
    link.textContent = action.label;
    node.appendChild(link);
  }
  const close = document.createElement("button");
  close.type = "button";
  close.className = "pf-btn ghost icon-only sm";
  close.setAttribute("aria-label", "Dismiss");
  close.innerHTML = '<span class="icon icon-xs">close</span>';
  close.addEventListener("click", () => node.remove());
  node.appendChild(close);
  stack.appendChild(node);
  if (timeout) setTimeout(() => node.remove(), timeout);
}

async function fetchJson(url, options = {}) {
  const response = await fetch(url, {
    credentials: "same-origin",
    headers: {
      Accept: "application/json",
      ...(options.body ? { "Content-Type": "application/json" } : {}),
      ...(options.headers || {}),
    },
    ...options,
  });
  if (!response.ok) {
    let message = "That request failed. Try again.";
    try {
      const body = await response.json();
      if (body.error) message = body.error;
    } catch {
      /* keep generic message */
    }
    const error = new Error(message);
    error.status = response.status;
    throw error;
  }
  return response.json();
}

let lastFocus = null;
function openOverlay(element, trigger = document.activeElement) {
  if (!element) return;
  lastFocus = trigger;
  element.hidden = false;
  document.body.classList.add("overlay-open");
  const focus =
    element.querySelector(
      ".pf-dialog-body input:not([type=hidden]), .pf-dialog-body textarea, .pf-dialog-body select",
    ) ||
    element.querySelector(
      "input:not([type=hidden]), textarea, button.primary, button",
    );
  setTimeout(() => focus?.focus(), 20);
}
function closeOverlay(element) {
  if (!element || element.hidden) return;
  element.hidden = true;
  if (!$$(".pf-overlay").some((overlay) => !overlay.hidden)) {
    document.body.classList.remove("overlay-open");
  }
  if (lastFocus && document.contains(lastFocus)) lastFocus.focus();
}
function topOverlay() {
  return $$(".pf-overlay").filter((overlay) => !overlay.hidden).at(-1) || null;
}
function closeTopOverlay() {
  const overlay = topOverlay();
  if (overlay) closeOverlay(overlay);
}

function setupOverlays() {
  $$(".pf-overlay").forEach((overlay) => {
    overlay.addEventListener("mousedown", (event) => {
      if (event.target === overlay) closeOverlay(overlay);
    });
  });
  $$("[data-close-quick-add]").forEach((el) =>
    el.addEventListener("click", () => closeOverlay($("#pf-quick-add"))),
  );
  document.addEventListener("click", (event) => {
    if (!event.target.closest("details.pf-dropdown")) {
      $$("details.pf-dropdown[open]").forEach((details) => details.removeAttribute("open"));
    }
  });
}

function setupQuickAdd() {
  const overlay = $("#pf-quick-add");
  if (!overlay) return;
  const input = $("#pf-quick-input");
  const hidden = $("[data-quick-target-input]", overlay);
  const parsed = $("#pf-quick-parsed");
  const chips = $$("[data-quick-target]", overlay);
  const placeholders = {
    task: "Add a task for today…  #Build  @research  p1  [[note]]",
    inbox: "Capture anything… it waits in Inbox for triage",
    note: "note: A title or thought to turn into a note",
    idea: "idea: Something to explore later",
    journal: "journal: A private line for today",
    done: "done: Something you finished today",
    read: "read 25 pages of a book…",
  };
  const setTarget = (target) => {
    hidden.value = target;
    chips.forEach((chip) =>
      chip.classList.toggle("active", chip.dataset.quickTarget === target),
    );
    input.placeholder = placeholders[target] || placeholders.task;
    updateParsed();
  };
  chips.forEach((chip) =>
    chip.addEventListener("click", () => setTarget(chip.dataset.quickTarget)),
  );
  function updateParsed() {
    if (!parsed) return;
    const value = input.value;
    const items = [];
    const prefix = value.match(/^\s*(idea|done|read|note|journal|task|inbox):/i);
    if (prefix) items.push({ label: `→ ${prefix[1].toLowerCase()}`, accent: true });
    const dates = value.match(/\b(today|tomorrow|mon(?:day)?|tue(?:sday)?|wed(?:nesday)?|thu(?:rsday)?|fri(?:day)?|sat(?:urday)?|sun(?:day)?)\b/gi);
    if (dates) items.push({ label: dates[0] });
    (value.match(/#[\w-]+/g) || []).forEach((tag) => items.push({ label: tag }));
    (value.match(/@[\w-]+/g) || []).forEach((tag) => items.push({ label: tag }));
    const priority = value.match(/\bp[1-4]\b/i);
    if (priority) items.push({ label: priority[0].toLowerCase(), accent: true });
    (value.match(/\[\[([^\]]+)\]\]/g) || []).forEach((link) => items.push({ label: link }));
    parsed.replaceChildren(
      ...items.slice(0, 8).map((item) => {
        const chip = document.createElement("span");
        chip.className = `pf-chip${item.accent ? " active" : ""}`;
        chip.textContent = item.label;
        return chip;
      }),
    );
  }
  input.addEventListener("input", updateParsed);
  overlay.querySelector("form")?.addEventListener("submit", () => {
    setSaveState("saving", "capturing…");
  });
  $$("[data-open-quick-add]").forEach((button) =>
    button.addEventListener("click", () => openOverlay(overlay, button)),
  );
  window.prefillOpenQuickAdd = () => openOverlay(overlay);
}

function setupPalettes() {
  const searchOverlay = $("#pf-search-palette");
  const switcher = $("#pf-switcher");
  const commands = $("#pf-commands");

  const resetList = (list, message) => {
    list.replaceChildren();
    const empty = document.createElement("div");
    empty.className = "pf-palette-empty";
    empty.textContent = message;
    list.appendChild(empty);
  };

  function row(item, group) {
    const link = document.createElement("a");
    link.className = "pf-palette-item";
    link.href = item.href;
    link.dataset.paletteItem = group;
    const icon = document.createElement("span");
    icon.className = "icon icon-sm";
    icon.textContent = item.kind === "note" ? "description" : item.kind === "board" ? "dashboard" : item.kind === "journal" ? "menu_book" : item.kind === "book" ? "book_2" : item.kind === "project" ? "folder_open" : "search";
    const title = document.createElement("span");
    title.className = "grow truncate";
    title.textContent = item.title;
    const path = document.createElement("span");
    path.className = "tiny muted truncate";
    path.textContent = item.subtitle || "";
    link.append(icon, title, path);
    return link;
  }

  async function runSearch(query) {
    if (!searchOverlay) return;
    const list = $("[data-palette-list=search]", searchOverlay);
    const full = $("[data-open-full-search]", searchOverlay);
    if (full) full.href = `/search?q=${encodeURIComponent(query)}`;
    if (!query.trim()) {
      resetList(list, "Type to search your workspace.");
      return;
    }
    resetList(list, "Searching…");
    try {
      const hits = await fetchJson(`/api/search?q=${encodeURIComponent(query)}&limit=8`);
      if (!hits.length) {
        resetList(list, `No results for “${query}”.`);
        return;
      }
      list.replaceChildren();
      const group = document.createElement("div");
      group.className = "pf-palette-group";
      group.textContent = "Results";
      list.appendChild(group);
      hits.forEach((hit) => {
        const node = document.createElement("a");
        node.className = "pf-palette-item";
        node.href = hit.href;
        node.dataset.paletteItem = "search";
        node.innerHTML = `<span class="icon icon-sm">${hit.kind === "note" ? "description" : hit.kind === "task" ? "check_box" : hit.kind === "book" ? "book_2" : "search"}</span><span class="grow truncate">${escapeHtml(hit.title)}</span><span class="tiny muted truncate">${escapeHtml(hit.path)}</span>`;
        list.appendChild(node);
      });
      selectFirst(list);
      setupPaletteNav(list);
    } catch (error) {
      resetList(list, error.message || "Search failed. Try again.");
    }
  }

  async function runSwitcher(query) {
    if (!switcher) return;
    const list = $("[data-palette-list=switcher]", switcher);
    if (!query.trim() && list.dataset.loaded !== "all") {
      resetList(list, "Loading recent items…");
    }
    try {
      const items = await fetchJson(`/api/picker?q=${encodeURIComponent(query)}`);
      list.dataset.loaded = query ? "query" : "all";
      if (!items.length) {
        resetList(list, `Nothing matches “${query}”.`);
        return;
      }
      list.replaceChildren();
      const group = document.createElement("div");
      group.className = "pf-palette-group";
      group.textContent = query ? "Matches" : "Recent";
      list.appendChild(group);
      items.slice(0, 20).forEach((item) => list.appendChild(row(item, "switcher")));
      selectFirst(list);
      setupPaletteNav(list);
    } catch (error) {
      resetList(list, error.message || "Couldn't load items.");
    }
  }

  const debouncedSearch = debounce(runSearch, 180);
  const debouncedSwitcher = debounce(runSwitcher, 120);
  const searchInput = searchOverlay?.querySelector("input");
  const switcherInput = switcher?.querySelector("input");
  searchInput?.addEventListener("input", () => debouncedSearch(searchInput.value));
  switcherInput?.addEventListener("input", () =>
    debouncedSwitcher(switcherInput.value),
  );
  searchInput?.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      const selected = searchOverlay.querySelector(".pf-palette-item.selected") || searchOverlay.querySelector(".pf-palette-item");
      if (selected) window.location.href = selected.href;
    }
  });
  switcherInput?.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      const selected = switcher.querySelector(".pf-palette-item.selected") || switcher.querySelector(".pf-palette-item");
      if (selected) window.location.href = selected.href;
    }
  });

  const openSearch = () => {
    if (!searchOverlay) return;
    openOverlay(searchOverlay);
    const input = searchOverlay.querySelector("input");
    input.value = "";
    runSearch("");
    setTimeout(() => input.focus(), 10);
  };
  const openSwitcher = () => {
    if (!switcher) return;
    openOverlay(switcher);
    switcherInput.value = "";
    runSwitcher("");
    setTimeout(() => switcherInput.focus(), 10);
  };
  const openCommands = () => {
    if (!commands) return;
    openOverlay(commands);
    const input = commands.querySelector("input");
    input.value = "";
    filterCommands("");
    setTimeout(() => input.focus(), 10);
  };

  $$("[data-open-search]").forEach((el) => el.addEventListener("click", openSearch));
  $$("[data-open-switcher]").forEach((el) => el.addEventListener("click", openSwitcher));
  $$("[data-open-commands]").forEach((el) => el.addEventListener("click", openCommands));

  function filterCommands(query) {
    if (!commands) return;
    const q = query.trim().toLowerCase();
    let visible = 0;
    $$("[data-palette-item=commands]", commands).forEach((item) => {
      const matches = !q || (item.dataset.label || "").toLowerCase().includes(q);
      item.hidden = !matches;
      item.classList.remove("selected");
      if (matches) visible += 1;
    });
    const empty = $("[data-palette-empty=commands]", commands);
    if (empty) empty.hidden = visible > 0;
    const first = $$("[data-palette-item=commands]", commands).find((item) => !item.hidden);
    first?.classList.add("selected");
    first?.scrollIntoView({ block: "nearest" });
  }

  commands?.querySelector("input")?.addEventListener("input", (event) => {
    filterCommands(event.target.value);
  });

  commands?.addEventListener("click", async (event) => {
    const item = event.target.closest("[data-palette-item=commands]");
    if (!item) return;
    const action = item.dataset.action;
    if (!action) return;
    event.preventDefault();
    closeOverlay(commands);
    if (action === "quick-add") window.prefillOpenQuickAdd?.();
    else if (action === "new-task") window.prefillNewTask?.();
    else if (action === "new-note") submitPost("/notes/quick", { kind: "note" });
    else if (action === "new-board") submitPost("/notes/quick", { kind: "board" });
    else if (action === "search") openSearch();
    else if (action === "toggle-sidebar") document.body.classList.toggle("sidebar-open");
    else if (action === "signout") $("#pf-logout-form")?.submit();
  });

  commands?.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      const item = commands.querySelector(".pf-palette-item.selected");
      if (!item) return;
      event.preventDefault();
      if (item.tagName === "A") window.location.href = item.href;
      else item.click();
    }
  });
  setupPaletteNav(commands);
  setupPaletteNav(searchOverlay);
  setupPaletteNav(switcher);

  window.prefillOpenSearch = openSearch;
  window.prefillOpenSwitcher = openSwitcher;
  window.prefillOpenCommands = openCommands;
  window.prefillOpenSwitcherRef = switcher;
  window.prefillOpenSearchRef = searchOverlay;
}

function setupPaletteNav(root) {
  if (!root) return;
  root.addEventListener("keydown", (event) => {
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    const list = root.querySelector(".pf-palette-list");
    if (!list) return;
    const items = $$("[data-palette-item]", list).filter((item) => !item.hidden);
    if (!items.length) return;
    event.preventDefault();
    let index = items.findIndex((item) => item.classList.contains("selected"));
    if (event.key === "Home") index = 0;
    else if (event.key === "End") index = items.length - 1;
    else if (event.key === "ArrowDown") index = index < 0 ? 0 : (index + 1) % items.length;
    else index = index <= 0 ? items.length - 1 : index - 1;
    items.forEach((item) => item.classList.remove("selected"));
    items[index].classList.add("selected");
    items[index].scrollIntoView({ block: "nearest" });
  });
}
function selectFirst(list) {
  list.querySelector(".pf-palette-item")?.classList.add("selected");
}

function setupKeyboard() {
  document.addEventListener("keydown", (event) => {
    const modifier = event.metaKey || event.ctrlKey;
    if (modifier && event.key.toLowerCase() === "k") {
      event.preventDefault();
      window.prefillOpenSearch?.();
      return;
    }
    if (modifier && event.key.toLowerCase() === "o") {
      event.preventDefault();
      window.prefillOpenSwitcher?.();
      return;
    }
    if (modifier && event.key.toLowerCase() === "p") {
      event.preventDefault();
      window.prefillOpenCommands?.();
      return;
    }
    if (event.key === "Escape") {
      closeTopOverlay();
      document.body.classList.remove("sidebar-open");
      const preview = $("#pf-preview");
      if (preview) preview.hidden = true;
      return;
    }
    if (modifier || event.altKey || isTyping(document.activeElement) || topOverlay()) return;
    if (event.key === "a") {
      event.preventDefault();
      window.prefillNewTask?.();
    } else if (event.key === "q") {
      event.preventDefault();
      window.prefillOpenQuickAdd?.();
    } else if (event.key === "[") {
      event.preventDefault();
      document.body.classList.toggle("sidebar-open");
    } else if (event.key === "]") {
      event.preventDefault();
      document.body.classList.toggle("context-open");
      $$(".pf-context").forEach((el) => el.classList.toggle("open"));
    } else if (event.key === "g") {
      const handler = (next) => {
        if (next.key === "i") {
          window.location.href = "/inbox";
        } else if (next.key === "t") {
          window.location.href = "/";
        } else if (next.key === "j") {
          window.location.href = "/journal";
        } else if (next.key === "n") {
          window.location.href = "/notes";
        }
        document.removeEventListener("keydown", handler);
      };
      document.addEventListener("keydown", handler, { once: false });
      setTimeout(() => document.removeEventListener("keydown", handler), 800);
    }
  });
}

function setupTabs() {
  const container = $("#pf-tabs");
  if (!container) return;
  const storageKey = "prefill.tabs.v1";
  const path = container.dataset.currentPath || window.location.pathname;
  const icon = container.dataset.currentIcon || "description";
  let tabs = [];
  try {
    tabs = JSON.parse(localStorage.getItem(storageKey) || "[]");
    if (!Array.isArray(tabs)) tabs = [];
  } catch {
    tabs = [];
  }
  const title = currentPageTitle() || container.dataset.currentTitle || "Untitled";
  const existing = tabs.find((tab) => tab.href === path);
  if (existing) {
    existing.title = title;
    existing.icon = icon;
  } else {
    tabs.push({ title, href: path, icon });
  }
  tabs = tabs.slice(-10);
  const persist = () => localStorage.setItem(storageKey, JSON.stringify(tabs));

  const closeTab = (href) => {
    const next = tabs.filter((candidate) => candidate.href !== href);
    tabs = next;
    persist();
    if (href === path) {
      window.location.href = next.at(-1)?.href || "/";
    } else {
      render();
    }
  };

  const closeOthers = (href) => {
    tabs = tabs.filter((candidate) => candidate.href === href);
    persist();
    if (href !== path) window.location.href = href;
    else render();
  };

  const closeAll = () => {
    tabs = [];
    persist();
    window.location.href = "/";
  };

  const tabMenu = (href) => {
    const tab = tabs.find((candidate) => candidate.href === href);
    return [
      { label: "Close tab", icon: "close", action: () => closeTab(href) },
      { label: "Close other tabs", icon: "tab_close", action: () => closeOthers(href) },
      { separator: true },
      { label: "Close all tabs", icon: "close", danger: true, action: closeAll },
    ].filter(Boolean);
  };

  function render() {
    container.replaceChildren();
    tabs.forEach((tab) => {
      const wrapper = document.createElement("div");
      wrapper.className = `pf-tab${tab.href === path ? " active" : ""}`;
      wrapper.dataset.tabHref = tab.href;
      const link = document.createElement("a");
      link.className = "pf-tab-link";
      link.href = tab.href;
      link.innerHTML = `<span class="icon icon-xs">${escapeHtml(tab.icon || "description")}</span><span class="tab-label truncate">${escapeHtml(tab.title)}</span>`;
      const close = document.createElement("button");
      close.type = "button";
      close.className = "tab-close";
      close.setAttribute("aria-label", "Close tab");
      close.innerHTML = '<span class="icon icon-xs">close</span>';
      close.addEventListener("click", (event) => {
        event.preventDefault();
        closeTab(tab.href);
      });
      wrapper.append(link, close);
      wrapper.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        openContextMenu(tabMenu(tab.href), event.clientX, event.clientY);
      });
      wrapper.addEventListener("auxclick", (event) => {
        if (event.button === 1) closeTab(tab.href);
      });
      container.appendChild(wrapper);
    });
    const freshAdd = document.createElement("button");
    freshAdd.type = "button";
    freshAdd.className = "pf-tab-new";
    freshAdd.title = "Open a tab · ⌘O";
    freshAdd.setAttribute("aria-label", "Open a tab");
    freshAdd.innerHTML = '<span class="icon icon-xs">add</span>';
    freshAdd.addEventListener("click", () => window.prefillOpenSwitcher?.());
    container.appendChild(freshAdd);

    const actions = document.createElement("button");
    actions.type = "button";
    actions.className = "pf-tab-new";
    actions.title = "Tab actions";
    actions.setAttribute("aria-label", "Tab actions");
    actions.innerHTML = '<span class="icon icon-xs">more_horiz</span>';
    actions.addEventListener("click", () => {
      const rect = actions.getBoundingClientRect();
      openContextMenu(tabMenu(path), rect.right, rect.bottom + 4);
    });
    container.appendChild(actions);

  }

  persist();
  render();
}

function currentPageTitle() {
  const input = document.querySelector(".pf-note-title-input, .pf-writing-title");
  if (input && input.value.trim()) return input.value.trim();
  const heading = document.querySelector(".pf-page-title, .pf-writing-page h1");
  if (heading && heading.textContent.trim()) return heading.textContent.trim();
  return "";
}

function setupTheme() {
  const key = "prefill.theme";
  const apply = (theme) => {
    const light = theme === "light";
    if (light) document.documentElement.dataset.theme = "light";
    else delete document.documentElement.dataset.theme;
    const icon = $("[data-theme-icon]");
    if (icon) icon.textContent = light ? "dark_mode" : "light_mode";
    const meta = $("[data-theme-color]");
    if (meta) meta.setAttribute("content", light ? "#f7f7f4" : "#000000");
    $$("[data-theme-toggle]").forEach((button) => {
      button.setAttribute("aria-pressed", String(light));
      button.title = light ? "Switch to dark theme" : "Switch to light theme";
    });
  };
  let saved = "dark";
  try {
    saved = localStorage.getItem(key) || "dark";
  } catch {
    /* ignore storage */
  }
  apply(saved);
  $$("[data-theme-toggle]").forEach((button) =>
    button.addEventListener("click", () => {
      const next = document.documentElement.dataset.theme === "light" ? "dark" : "light";
      try {
        localStorage.setItem(key, next);
      } catch {
        /* ignore storage */
      }
      apply(next);
    }),
  );
}

function setupClock() {
  $$("[data-live-clock]").forEach((node) => {
    const zone = node.dataset.timezone || "";
    let formatter;
    try {
      formatter = new Intl.DateTimeFormat("en-GB", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
        timeZone: zone || undefined,
      });
    } catch {
      formatter = new Intl.DateTimeFormat("en-GB", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
      });
    }
    const paint = () => {
      const now = new Date();
      node.textContent = formatter.format(now);
      node.title = `Local time${zone ? ` · ${zone}` : ""}`;
    };
    paint();
    setInterval(paint, 1000);
  });
}

function setupBoardDrag() {
  let dragged = null;
  document.addEventListener("dragstart", (event) => {
    const card = event.target.closest("[data-board-card]");
    if (!card) return;
    dragged = card;
    card.classList.add("dragging");
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", card.dataset.boardCard || "");
  });
  document.addEventListener("dragend", () => {
    dragged?.classList.remove("dragging");
    $$(".pf-board-column-list.drag-over").forEach((node) => node.classList.remove("drag-over"));
    dragged = null;
  });
  document.addEventListener("dragover", (event) => {
    const column = event.target.closest("[data-board-drop]");
    if (!column || !dragged) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    $$(".pf-board-column-list.drag-over").forEach((node) => {
      if (node !== column) node.classList.remove("drag-over");
    });
    column.classList.add("drag-over");
  });
  document.addEventListener("dragleave", (event) => {
    const column = event.target.closest("[data-board-drop]");
    if (column && !column.contains(event.relatedTarget)) column.classList.remove("drag-over");
  });
  document.addEventListener("drop", (event) => {
    const column = event.target.closest("[data-board-drop]");
    if (!column || !dragged) return;
    event.preventDefault();
    const card = dragged;
    const targetSection = column.dataset.boardDrop;
    const sourceColumn = card.closest("[data-board-column]")?.dataset.boardColumn;
    column.classList.remove("drag-over");
    if (targetSection && targetSection !== sourceColumn) {
      submitPost(`/tasks/${card.dataset.boardCard}/move`, {
        section_id: targetSection,
        redirect: currentLocation(),
      });
    }
  });
}

function setupNotesUX() {
  const tree = $("[data-folder-tree]");
  if (tree) {
    const key = "prefill.folders.closed.v1";
    let closed = new Set();
    try {
      closed = new Set(JSON.parse(localStorage.getItem(key) || "[]"));
    } catch {
      closed = new Set();
    }
    const save = () => {
      try {
        localStorage.setItem(key, JSON.stringify([...closed]));
      } catch {
        /* ignore storage */
      }
    };
    $$(".pf-tree-row.active", tree).forEach((link) => {
      let details = link.closest("details[data-folder-id]");
      while (details) {
        details.open = true;
        details = details.parentElement?.closest("details[data-folder-id]") || null;
      }
    });
    $$("details[data-folder-id]", tree).forEach((details) => {
      const id = details.dataset.folderId;
      const hasActive = Boolean(details.querySelector(".pf-tree-row.active"));
      if (closed.has(id) && !hasActive) details.open = false;
      details.addEventListener("toggle", () => {
        if (details.open) closed.delete(id);
        else closed.add(id);
        save();
      });
    });
  }

  document.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-create-folder]");
    if (!button) return;
    event.preventDefault();
    const parent = button.dataset.folderParent || "";
    const name = await promptValue({
      title: "New folder",
      label: "Folder name",
      placeholder: "Folder name",
      confirmLabel: "Create folder",
    });
    if (name) submitPost("/folders", { name, parent_id: parent, redirect: currentLocation() });
  });
}

function refreshTabTitle(title) {
  if (!title) return;
  const tabs = $$("#pf-tabs .pf-tab");
  const active = tabs.find((tab) => tab.classList.contains("active"));
  if (active) {
    const label = active.querySelector(".tab-label");
    if (label) label.textContent = title;
  }
  const crumb = document.querySelector("[data-crumb-title]");
  if (crumb) crumb.textContent = title;
  document.title = `${title} — prefill`;
  try {
    const storageKey = "prefill.tabs.v1";
    const saved = JSON.parse(localStorage.getItem(storageKey) || "[]");
    const path = $("#pf-tabs")?.dataset.currentPath || window.location.pathname;
    const match = saved.find((tab) => tab.href === path);
    if (match) {
      match.title = title;
      localStorage.setItem(storageKey, JSON.stringify(saved));
    }
  } catch {
    /* ignore storage failures */
  }
}

function setupShellToggles() {
  $$("[data-toggle-sidebar]").forEach((button) =>
    button.addEventListener("click", () => document.body.classList.toggle("sidebar-open")),
  );
  $$("[data-toggle-context]").forEach((button) =>
    button.addEventListener("click", () => {
      const panel = $(".pf-context");
      panel?.classList.toggle("open");
    }),
  );
  document.addEventListener("click", (event) => {
    if (
      document.body.classList.contains("sidebar-open") &&
      !event.target.closest(".pf-sidebar") &&
      !event.target.closest("[data-toggle-sidebar]") &&
      window.innerWidth <= 820
    ) {
      document.body.classList.remove("sidebar-open");
    }
  });
  $$("[data-dismiss-toast]").forEach((button) =>
    button.addEventListener("click", () => button.closest(".pf-toast")?.remove()),
  );
  $$(".pf-toast[data-auto-dismiss]").forEach((toastNode) => {
    const delay = Number(toastNode.dataset.autoDismiss) || 4000;
    const timer = setTimeout(() => toastNode.remove(), delay);
    toastNode.addEventListener("mouseenter", () => clearTimeout(timer));
  });
  const connectivity = $("#pf-connectivity");
  const updateConnectivity = () => {
    if (!connectivity) return;
    const online = navigator.onLine;
    connectivity.textContent = online ? "● connected" : "● offline";
    connectivity.className = online ? "success" : "danger";
  };
  window.addEventListener("online", updateConnectivity);
  window.addEventListener("offline", updateConnectivity);
  updateConnectivity();
}

function setupPasswordToggles() {
  $$("[data-toggle-password]").forEach((button) => {
    button.addEventListener("click", () => {
      const input = document.getElementById(button.dataset.togglePassword);
      if (!input) return;
      const showing = input.type === "text";
      input.type = showing ? "password" : "text";
      button.setAttribute("aria-pressed", String(!showing));
      const icon = button.querySelector(".icon");
      if (icon) icon.textContent = showing ? "visibility" : "visibility_off";
    });
  });
}

const confirmRoot = () => {
  let root = $("#pf-confirm-dialog");
  if (!root) {
    root = document.createElement("div");
    root.id = "pf-confirm-dialog";
    root.className = "pf-overlay center";
    root.hidden = true;
    root.innerHTML = `
      <div class="pf-dialog confirm" role="dialog" aria-modal="true" aria-labelledby="pf-confirm-title">
        <div class="pf-dialog-head"><span id="pf-confirm-title">CONFIRM</span><button type="button" class="pf-dialog-close" data-confirm-cancel aria-label="Close"><span class="icon">close</span></button></div>
        <div class="pf-dialog-body"><p class="pf-empty-copy" data-confirm-message></p></div>
        <div class="pf-dialog-foot"><button type="button" class="pf-btn" data-confirm-cancel>Cancel</button><button type="button" class="pf-btn danger" data-confirm-ok>Confirm</button></div>
      </div>`;
    document.body.appendChild(root);
    root.querySelectorAll("[data-confirm-cancel]").forEach((el) =>
      el.addEventListener("click", () => {
        root.hidden = true;
        root.dispatchEvent(new CustomEvent("pf-confirm-closed"));
      }),
    );
  }
  return root;
};

function confirmAction(message, label, onConfirm) {
  const root = confirmRoot();
  root.querySelector("[data-confirm-message]").textContent = message;
  const ok = root.querySelector("[data-confirm-ok]");
  ok.textContent = label || "Confirm";
  root.hidden = false;
  setTimeout(() => ok.focus(), 20);
  const done = () => {
    ok.removeEventListener("click", handler);
    root.hidden = true;
    onConfirm();
  };
  const handler = () => done();
  ok.addEventListener("click", handler, { once: true });
  const close = root.querySelector("[data-confirm-cancel]");
  close.focus?.();
}

function setupConfirms() {
  $$("[data-confirm]").forEach((el) => {
    if (el.tagName === "FORM") {
      el.addEventListener("submit", (event) => {
        if (el.dataset.confirmed === "yes") return;
        event.preventDefault();
        confirmAction(el.dataset.confirm, el.dataset.confirmLabel || "Delete", () => {
          el.dataset.confirmed = "yes";
          el.requestSubmit();
          delete el.dataset.confirmed;
        });
      });
    } else {
      el.addEventListener("click", (event) => {
        if (el.tagName === "A") {
          event.preventDefault();
          confirmAction(el.dataset.confirm, el.dataset.confirmLabel || "Delete", () => {
            window.location.href = el.href;
          });
        } else if (el.form) {
          event.preventDefault();
          confirmAction(el.dataset.confirm, el.dataset.confirmLabel || "Delete", () => {
            el.form.dataset.confirmed = "yes";
            el.form.requestSubmit(el);
            delete el.form.dataset.confirmed;
          });
        }
      });
    }
  });
}

/* ---------- Context menus, prompts and task editing ---------- */

let contextMenuNode = null;
let suppressContextMenuClose = false;

function closeContextMenu() {
  contextMenuNode?.remove();
  contextMenuNode = null;
}

function openContextMenu(items, x, y) {
  closeContextMenu();
  if (!items?.length) return;
  const menu = document.createElement("div");
  menu.className = "pf-context-menu";
  menu.setAttribute("role", "menu");
  for (const item of items) {
    if (!item) continue;
    if (item.separator) {
      const separator = document.createElement("div");
      separator.className = "pf-context-sep";
      menu.appendChild(separator);
      continue;
    }
    const node = document.createElement(item.href ? "a" : "button");
    node.className = `pf-context-item${item.danger ? " danger" : ""}${item.disabled ? " disabled" : ""}`;
    node.setAttribute("role", "menuitem");
    if (item.href) node.href = item.href;
    else node.type = "button";
    if (item.icon) {
      const icon = document.createElement("span");
      icon.className = "icon icon-sm";
      icon.textContent = item.icon;
      node.appendChild(icon);
    }
    const label = document.createElement("span");
    label.className = "grow truncate";
    label.textContent = item.label;
    node.appendChild(label);
    if (item.hint) {
      const hint = document.createElement("span");
      hint.className = "tiny muted";
      hint.textContent = item.hint;
      node.appendChild(hint);
    }
    node.addEventListener("click", async (event) => {
      event.preventDefault();
      if (item.disabled) return;
      closeContextMenu();
      if (item.action) await item.action();
      else if (item.href) window.location.href = item.href;
    });
    menu.appendChild(node);
  }
  document.body.appendChild(menu);
  const rect = menu.getBoundingClientRect();
  const left = Math.max(6, Math.min(x, window.innerWidth - rect.width - 6));
  const top = Math.max(6, Math.min(y, window.innerHeight - rect.height - 6));
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;
  contextMenuNode = menu;
  suppressContextMenuClose = true;
  setTimeout(() => {
    suppressContextMenuClose = false;
  }, 0);
}

function closeAllContextMenus() {
  closeContextMenu();
  $$("details.pf-dropdown[open]").forEach((details) => details.removeAttribute("open"));
}

document.addEventListener("click", (event) => {
  if (suppressContextMenuClose) {
    suppressContextMenuClose = false;
    return;
  }
  if (contextMenuNode && !event.target.closest(".pf-context-menu")) closeContextMenu();
});
document.addEventListener("scroll", () => closeContextMenu(), true);
window.addEventListener("resize", () => closeContextMenu());

function submitPost(action, fields = {}) {
  const form = document.createElement("form");
  form.method = "post";
  form.action = action;
  form.hidden = true;
  for (const [name, value] of Object.entries(fields)) {
    const input = document.createElement("input");
    input.type = "hidden";
    input.name = name;
    input.value = value ?? "";
    form.appendChild(input);
  }
  document.body.appendChild(form);
  form.submit();
}

function currentLocation() {
  return `${window.location.pathname}${window.location.search}`;
}

function promptValue({
  title = "Edit",
  label = "Value",
  value = "",
  placeholder = "",
  confirmLabel = "Save",
} = {}) {
  return new Promise((resolve) => {
    const overlay = document.createElement("div");
    overlay.className = "pf-overlay center";
    overlay.innerHTML = `
      <div class="pf-dialog confirm" role="dialog" aria-modal="true" aria-labelledby="pf-prompt-title">
        <div class="pf-dialog-head"><span id="pf-prompt-title">${escapeHtml(title)}</span><button type="button" class="pf-dialog-close" data-prompt-cancel aria-label="Close"><span class="icon">close</span></button></div>
        <form class="pf-dialog-body stack" style="gap:10px">
          <label class="pf-label" for="pf-prompt-input">${escapeHtml(label)}</label>
          <input class="pf-input" id="pf-prompt-input" value="${escapeHtml(value)}" placeholder="${escapeHtml(placeholder)}" autocomplete="off" required>
          <div class="row" style="justify-content:flex-end;gap:6px">
            <button class="pf-btn" type="button" data-prompt-cancel>Cancel</button>
            <button class="pf-btn primary" type="submit">${escapeHtml(confirmLabel)}</button>
          </div>
        </form>
      </div>`;
    document.body.appendChild(overlay);
    const input = overlay.querySelector("input");
    const form = overlay.querySelector("form");
    const close = (result) => {
      overlay.remove();
      document.removeEventListener("keydown", onKey, true);
      resolve(result);
    };
    const onKey = (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        close(null);
      }
    };
    overlay.querySelectorAll("[data-prompt-cancel]").forEach((node) =>
      node.addEventListener("click", () => close(null)),
    );
    overlay.addEventListener("mousedown", (event) => {
      if (event.target === overlay) close(null);
    });
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const next = input.value.trim();
      close(next || null);
    });
    document.addEventListener("keydown", onKey, true);
    setTimeout(() => {
      input.focus();
      input.select();
    }, 20);
  });
}

function contextItems(host) {
  const type = host.dataset.context;
  const redirect = currentLocation();
  if (type === "task") {
    const id = host.dataset.taskId;
    const completed = host.dataset.taskCompleted === "true";
    const focused = host.dataset.taskFocus === "true";
    const project = host.dataset.taskProject;
    const parent = host.dataset.taskParent;
    return [
      { label: "Edit task", icon: "edit", action: () => window.prefillOpenTask?.(id) },
      !completed ? { label: "Add subtask", icon: "subdirectory_arrow_right", action: () => window.prefillNewTask?.({ parentId: id }) } : null,
      {
        label: completed ? "Reopen task" : "Complete task",
        icon: "check_circle",
        action: () => submitPost(`/tasks/${id}/toggle`, { redirect }),
      },
      parent
        ? { label: "Open parent task", icon: "subdirectory_arrow_left", action: () => window.prefillOpenTask?.(parent) }
        : {
            label: focused ? "Remove from Top 3" : "Add to Top 3",
            icon: "star",
            action: () => submitPost(`/tasks/${id}/focus`, { redirect }),
          },
      project ? { label: "Open project", icon: "folder_open", href: `/projects/${project}` } : null,
      { separator: true },
      {
        label: "Delete task",
        icon: "delete",
        danger: true,
        action: () => confirmAction(parent ? "Delete this subtask?" : "Delete this task?", "Delete task", () => submitPost(`/tasks/${id}/delete`, { redirect })),
      },
    ];
  }
  if (type === "project") {
    const id = host.dataset.projectId;
    const name = host.dataset.projectName || "project";
    return [
      { label: "Open project", icon: "folder_open", href: `/projects/${id}` },
      { label: "Edit project", icon: "settings", href: `/projects/${id}#project-settings` },
      { separator: true },
      { label: "Mark active", icon: "play_arrow", action: () => submitPost(`/projects/${id}/status`, { status: "active", redirect }) },
      { label: "Pause project", icon: "pause", action: () => submitPost(`/projects/${id}/status`, { status: "paused", redirect }) },
      { label: "Complete project", icon: "task_alt", action: () => submitPost(`/projects/${id}/status`, { status: "completed", redirect }) },
      { separator: true },
      {
        label: "Delete project",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete “${name}”? Its tasks stay in the workspace without a project.`, "Delete project", () => submitPost(`/projects/${id}/delete`, { redirect })),
      },
    ];
  }
  if (type === "area") {
    const id = host.dataset.areaId;
    const name = host.dataset.areaName || "";
    const update = (color) => {
      const chosen = color || host.dataset.areaColor || "dot-cyan";
      submitPost(`/areas/${id}/update`, { name: host.dataset.areaName || name, color: chosen, redirect });
    };
    return [
      {
        label: "Rename area",
        icon: "edit",
        action: async () => {
          const next = await promptValue({ title: "Rename area", label: "Area name", value: host.dataset.areaName || "", confirmLabel: "Rename" });
          if (next) submitPost(`/areas/${id}/update`, { name: next, color: host.dataset.areaColor || "dot-cyan", redirect });
        },
      },
      { separator: true },
      { label: "Color · Cyan", icon: "palette", action: () => update("dot-cyan") },
      { label: "Color · Blue", icon: "palette", action: () => update("dot-blue") },
      { label: "Color · Purple", icon: "palette", action: () => update("dot-purple") },
      { label: "Color · Amber", icon: "palette", action: () => update("dot-amber") },
      { label: "Color · Green", icon: "palette", action: () => update("dot-green") },
      { label: "Color · Pink", icon: "palette", action: () => update("dot-pink") },
      { separator: true },
      {
        label: "Delete area",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete the area “${name}”? Projects stay without a grouping.`, "Delete area", () => submitPost(`/areas/${id}/delete`, { redirect })),
      },
    ];
  }
  if (type === "column") {
    const id = host.dataset.sectionId;
    const project = host.dataset.projectId;
    const name = host.dataset.sectionName || "";
    return [
      {
        label: "Add card",
        icon: "add",
        action: () => {
          const column = host.closest(".pf-board-column") || host;
          const input = column.querySelector(".pf-board-add-card input");
          if (input) {
            input.focus();
            return;
          }
          const select = document.querySelector('.pf-create-row select[name="section_id"]');
          if (select) select.value = id;
          document.querySelector('.pf-create-row input[name="title"]')?.focus();
        },
      },
      {
        label: "Rename column",
        icon: "edit",
        action: async () => {
          const next = await promptValue({ title: "Rename column", label: "Column name", value: name, confirmLabel: "Rename" });
          if (next) submitPost(`/projects/${project}/sections/${id}/update`, { name: next });
        },
      },
      host.dataset.sectionDone === "true"
        ? { label: "Done column", icon: "task_alt", disabled: true, hint: "active" }
        : { label: "Mark as done column", icon: "task_alt", action: () => submitPost(`/projects/${project}/sections/${id}/done`, { done: "true" }) },
      { separator: true },
      {
        label: "Delete column",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete “${name}”? Its cards move to another column.`, "Delete column", () => submitPost(`/projects/${project}/sections/${id}/delete`, {})),
      },
    ];
  }
  if (type === "note") {
    const id = host.dataset.noteId;
    const title = host.dataset.noteTitle || "note";
    const pinned = host.dataset.notePinned === "true";
    return [
      { label: "Open note", icon: "description", href: `/notes/${id}` },
      { label: "Duplicate note", icon: "content_copy", action: () => submitPost(`/notes/${id}/duplicate`, {}) },
      { label: pinned ? "Unpin note" : "Pin note", icon: "push_pin", action: () => submitPost(`/notes/${id}/pin`, {}) },
      { separator: true },
      {
        label: "Delete note",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete “${title}”?`, "Delete note", () => submitPost(`/notes/${id}/delete`, {})),
      },
    ];
  }
  if (type === "folder") {
    const id = host.dataset.folderId;
    const name = host.dataset.folderName || "folder";
    return [
      {
        label: "New note here",
        icon: "note_add",
        action: async () => {
          const title = await promptValue({ title: "New note", label: "Note title", placeholder: "Title", confirmLabel: "Create note" });
          if (title) submitPost("/notes", { title, folder_id: id, kind: "note" });
        },
      },
      {
        label: "New subfolder",
        icon: "create_new_folder",
        action: async () => {
          const child = await promptValue({ title: "New subfolder", label: "Folder name", placeholder: "Folder name", confirmLabel: "Create folder" });
          if (child) submitPost("/folders", { name: child, parent_id: id, redirect: "/notes" });
        },
      },
      {
        label: "Rename folder",
        icon: "edit",
        action: async () => {
          const next = await promptValue({ title: "Rename folder", label: "Folder name", value: name, confirmLabel: "Rename" });
          if (next) submitPost(`/folders/${id}/update`, { name: next, parent_id: host.dataset.folderParent || "", redirect: "/notes" });
        },
      },
      { separator: true },
      {
        label: "Delete folder",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete “${name}”? Notes stay in the vault.`, "Delete folder", () => submitPost(`/folders/${id}/delete`, {})),
      },
    ];
  }
  if (type === "book") {
    const id = host.dataset.bookId;
    const title = host.dataset.bookTitle || "book";
    return [
      { label: "Open book", icon: "book_2", href: `/books/${id}` },
      { separator: true },
      { label: "Mark reading", icon: "auto_stories", action: () => submitPost(`/books/${id}/status`, { status: "reading", redirect }) },
      { label: "Mark finished", icon: "task_alt", action: () => submitPost(`/books/${id}/status`, { status: "done", redirect }) },
      { label: "Move to up next", icon: "schedule", action: () => submitPost(`/books/${id}/status`, { status: "up_next", redirect }) },
      { separator: true },
      {
        label: "Delete book",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete “${title}” and its reading log?`, "Delete book", () => submitPost(`/books/${id}/delete`, {})),
      },
    ];
  }
  if (type === "file") {
    const id = host.dataset.fileId;
    const name = host.dataset.fileName || "file";
    const url = host.dataset.fileUrl || `/media/${id}`;
    return [
      { label: "Open file", icon: "open_in_new", href: url },
      {
        label: "Copy link",
        icon: "content_copy",
        action: async () => {
          try {
            await navigator.clipboard.writeText(`${window.location.origin}${url}`);
            toast("Link copied.");
          } catch {
            toast("Couldn't copy the link.", { error: true });
          }
        },
      },
      {
        label: "Rename file",
        icon: "edit",
        action: async () => {
          const next = await promptValue({ title: "Rename file", label: "File name", value: name, confirmLabel: "Rename" });
          if (next) submitPost(`/media/${id}/rename`, { filename: next, redirect: "/files" });
        },
      },
      { separator: true },
      {
        label: "Delete file",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Delete “${name}”?`, "Delete file", () => submitPost(`/media/${id}/delete`, {})),
      },
    ];
  }
  if (type === "inbox") {
    const id = host.dataset.inboxId;
    const title = host.dataset.inboxTitle || "item";
    return [
      { label: "Triage to task", icon: "check_box", action: () => submitPost(`/inbox/${id}/triage`, { as_kind: "task" }) },
      {
        label: "Delete capture",
        icon: "delete",
        danger: true,
        action: () => confirmAction(`Let go of “${title}”?`, "Delete capture", () => submitPost(`/inbox/${id}/delete`, { redirect: "/inbox" })),
      },
    ];
  }
  if (type === "notes-sidebar") {
    const folder = host.dataset.currentFolder || "";
    return [
      { label: "New note", icon: "note_add", action: () => submitPost("/notes/quick", { kind: "note", folder_id: folder }) },
      {
        label: "New folder",
        icon: "create_new_folder",
        action: async () => {
          const name = await promptValue({ title: "New folder", label: "Folder name", placeholder: "Folder name", confirmLabel: "Create folder" });
          if (name) submitPost("/folders", { name, parent_id: folder, redirect: currentLocation() });
        },
      },
      { label: "New whiteboard", icon: "dashboard", action: () => submitPost("/notes/quick", { kind: "board", folder_id: folder }) },
      { separator: true },
      { label: "Search notes", icon: "search", href: "/search" },
      { label: "Upload a file", icon: "upload_file", href: "/files" },
    ];
  }
  return [];
}

document.addEventListener("contextmenu", (event) => {
  if (event.target.closest("input, textarea, select, [contenteditable='true']")) return;
  const host = event.target.closest("[data-context]");
  if (!host) return;
  const items = contextItems(host).filter(Boolean);
  if (!items.length) return;
  event.preventDefault();
  if (host.closest(".pf-tab")) return;
  openContextMenu(items, event.clientX, event.clientY);
});

document.addEventListener("click", (event) => {
  const trigger = event.target.closest("[data-context-trigger]");
  if (!trigger) return;
  const host = trigger.closest("[data-context]");
  if (!host) return;
  event.preventDefault();
  const rect = trigger.getBoundingClientRect();
  openContextMenu(contextItems(host).filter(Boolean), rect.right, rect.bottom + 4);
});

function setupTaskEditor() {
  const dialog = $("#pf-task-dialog");
  if (!dialog) return;
  const form = $("#pf-task-form", dialog);
  const projectSelect = $("#pf-task-project", dialog);
  const sectionSelect = $("#pf-task-section", dialog);
  const parentField = $("[data-task-parent-field]", dialog);
  const parentSelect = $("#pf-task-parent", dialog);
  const dialogTitle = $("#pf-task-dialog-title", dialog);
  const submitButton = $("[data-task-submit]", dialog);
  const deleteButton = $("[data-task-delete]", dialog);
  const subtasksSection = $("[data-subtasks-section]", dialog);
  const parentBox = $("[data-task-parent]", dialog);
  const subtaskList = $("[data-subtask-list]", dialog);
  const subtaskProgress = $("[data-subtask-progress]", dialog);
  const subtaskTitle = $("[data-subtask-title]", dialog);
  const subtaskDue = $("[data-subtask-due]", dialog);
  const subtaskSection = $("[data-subtask-section]", dialog);
  const subtaskAdd = $("[data-subtask-add]", dialog);
  let projects = [];
  let parentTasks = [];
  let currentTask = null;
  let currentSubtasks = [];
  let mode = "edit";

  const projectFor = (projectId) => projects.find((candidate) => candidate.id === projectId);
  const option = (value, label, selected = false) => {
    const node = document.createElement("option");
    node.value = value;
    node.textContent = label;
    node.selected = selected;
    return node;
  };

  const fillProjectSelect = (selected) => {
    projectSelect.replaceChildren(option("", "Inbox · no project"));
    for (const project of projects) {
      projectSelect.appendChild(option(project.id, project.name, project.id === selected));
    }
  };

  const fillSections = (projectId, selected) => {
    sectionSelect.replaceChildren(option("", "No column"));
    const project = projectFor(projectId);
    for (const section of project?.sections || []) {
      sectionSelect.appendChild(option(section.id, section.name, section.id === selected));
    }
    sectionSelect.disabled = !project;
  };

  const fillParentSelect = (selected) => {
    parentSelect.replaceChildren(option("", "None · top-level task"));
    for (const parent of parentTasks) {
      const suffix = parent.project_name ? ` · ${parent.project_name}` : "";
      parentSelect.appendChild(option(parent.id, `${parent.title}${suffix}`, parent.id === selected));
    }
  };

  const applyParentSelection = (parentId) => {
    const parent = parentTasks.find((candidate) => candidate.id === parentId);
    if (parent) {
      projectSelect.value = parent.project_id || "";
      fillSections(parent.project_id || "", parent.section_id || "");
      projectSelect.disabled = true;
      const focusInput = $("[data-task-focus]", dialog);
      focusInput.checked = false;
      focusInput.disabled = true;
    } else if (mode === "create") {
      projectSelect.disabled = false;
      const focusInput = $("[data-task-focus]", dialog);
      focusInput.disabled = false;
    }
  };

  const fillSubtaskSections = (projectId, selected) => {
    subtaskSection.replaceChildren();
    const project = projectFor(projectId);
    const sections = project?.sections || [];
    if (!sections.length) {
      subtaskSection.appendChild(option("", "No column", true));
      subtaskSection.disabled = true;
      return;
    }
    subtaskSection.disabled = false;
    const chosen = sections.some((section) => section.id === selected) ? selected : sections[0].id;
    for (const section of sections) {
      subtaskSection.appendChild(option(section.id, section.name, section.id === chosen));
    }
  };

  const postTaskAction = async (url, fields = {}) => {
    await fetch(url, {
      method: "POST",
      credentials: "same-origin",
      redirect: "manual",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: new URLSearchParams(fields),
    });
  };

  const renderParent = (task) => {
    parentBox.replaceChildren();
    if (!task?.parent_task_id || !task.parent_title) {
      parentBox.hidden = true;
      return;
    }
    const button = document.createElement("button");
    button.type = "button";
    button.className = "pf-btn ghost sm";
    button.innerHTML = '<span class="icon icon-xs">arrow_back</span>';
    const label = document.createElement("span");
    label.className = "truncate";
    label.textContent = `Back to ${task.parent_title}`;
    button.appendChild(label);
    button.addEventListener("click", () => window.prefillOpenTask?.(task.parent_task_id));
    parentBox.replaceChildren(button);
    parentBox.hidden = false;
  };

  const renderSubtasks = (task, subtasks) => {
    currentSubtasks = subtasks || [];
    subtaskList.replaceChildren();
    const done = currentSubtasks.filter((subtask) => subtask.completed).length;
    subtaskProgress.textContent = currentSubtasks.length
      ? `${done} of ${currentSubtasks.length} done`
      : "No subtasks yet";
    const project = projectFor(task.project_id);
    const sections = project?.sections || [];
    const locked = Boolean(task.completed);
    subtaskTitle.disabled = locked;
    subtaskDue.disabled = locked;
    subtaskAdd.disabled = locked;
    subtaskTitle.placeholder = locked ? "Reopen the task to add subtasks" : "Add a subtask…";
    fillSubtaskSections(task.project_id, task.section_id || sections[0]?.id || "");
    subtaskSection.disabled = locked || !sections.length;

    if (!currentSubtasks.length) {
      const empty = document.createElement("div");
      empty.className = "pf-subtask-empty";
      empty.textContent = locked
        ? "This task is completed. Reopen it to add subtasks."
        : "Break this task into smaller steps.";
      subtaskList.appendChild(empty);
      return;
    }

    for (const subtask of currentSubtasks) {
      const row = document.createElement("div");
      row.className = `pf-subtask-row${subtask.completed ? " done" : ""}`;
      row.dataset.subtaskId = subtask.id;

      const check = document.createElement("button");
      check.type = "button";
      check.className = subtask.completed ? "pf-check done" : "pf-check";
      check.setAttribute("aria-label", subtask.completed ? "Reopen subtask" : "Complete subtask");
      check.title = "Toggle complete";
      check.innerHTML = '<span class="icon icon-xs">check</span>';
      check.addEventListener("click", async () => {
        await postTaskAction(`/tasks/${subtask.id}/toggle`, { redirect: currentLocation() });
        await refreshSubtasks();
      });

      const title = document.createElement("button");
      title.type = "button";
      title.className = "pf-subtask-title";
      title.textContent = subtask.title;
      title.title = "Edit subtask";
      title.addEventListener("click", () => window.prefillOpenTask?.(subtask.id));

      const meta = document.createElement("div");
      meta.className = "pf-subtask-meta";
      if (subtask.due_date) {
        const due = document.createElement("span");
        due.textContent = subtask.due_date;
        meta.appendChild(due);
      }

      let status;
      if (subtask.completed) {
        status = document.createElement("span");
        status.className = "pf-badge success";
        status.textContent = "done";
      } else if (sections.length) {
        status = document.createElement("select");
        status.className = "pf-select pf-subtask-status";
        status.setAttribute("aria-label", "Subtask status");
        for (const section of sections) {
          status.appendChild(option(section.id, section.name, section.id === subtask.section_id));
        }
        status.addEventListener("change", async () => {
          await postTaskAction(`/tasks/${subtask.id}/move`, {
            section_id: status.value,
            redirect: currentLocation(),
          });
          await refreshSubtasks();
        });
      } else {
        status = document.createElement("span");
        status.className = "tiny muted";
        status.textContent = subtask.section_name || "No column";
      }

      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "pf-btn ghost icon-only sm pf-subtask-delete";
      remove.setAttribute("aria-label", "Delete subtask");
      remove.title = "Delete subtask";
      remove.innerHTML = '<span class="icon icon-xs danger">delete</span>';
      remove.addEventListener("click", () => {
        confirmAction(`Delete “${subtask.title}”?`, "Delete subtask", async () => {
          await postTaskAction(`/tasks/${subtask.id}/delete`, { redirect: currentLocation() });
          await refreshSubtasks();
          toast("Subtask deleted.");
        });
      });

      const body = document.createElement("div");
      body.className = "pf-subtask-body";
      const top = document.createElement("div");
      top.className = "pf-subtask-top";
      top.append(title, status, remove);
      body.append(top, meta);
      row.append(check, body);
      subtaskList.appendChild(row);
    }
  };

  async function refreshSubtasks() {
    if (!currentTask) return;
    try {
      const data = await fetchJson(`/api/tasks/${currentTask.id}`);
      currentTask = data.task;
      projects = data.projects || projects;
      renderParent(currentTask);
      renderSubtasks(currentTask, data.subtasks || []);
    } catch (error) {
      toast(error.message || "Couldn't refresh subtasks.", { error: true });
    }
  }

  projectSelect.addEventListener("change", () => {
    fillSections(projectSelect.value, "");
    fillSubtaskSections(projectSelect.value, "");
  });
  parentSelect.addEventListener("change", () => applyParentSelection(parentSelect.value));

  $$("[data-task-close]", dialog).forEach((node) =>
    node.addEventListener("click", () => closeOverlay(dialog)),
  );
  dialog.addEventListener("mousedown", (event) => {
    if (event.target === dialog) closeOverlay(dialog);
  });
  form.addEventListener("submit", () => setSaveState("saving", "saving task…"));
  $("[data-task-delete]", dialog)?.addEventListener("click", () => {
    if (!currentTask) return;
    const message = currentSubtasks.length
      ? "Delete this task and all of its subtasks?"
      : "Delete this task?";
    confirmAction(message, "Delete task", () => {
      submitPost(`/tasks/${currentTask.id}/delete`, { redirect: currentLocation() });
    });
  });

  subtaskAdd.addEventListener("click", async () => {
    if (!currentTask || currentTask.completed) return;
    const title = subtaskTitle.value.trim();
    if (!title) {
      subtaskTitle.focus();
      return;
    }
    subtaskAdd.disabled = true;
    try {
      await fetchJson(`/api/tasks/${currentTask.id}/subtasks`, {
        method: "POST",
        body: JSON.stringify({
          title,
          due_date: subtaskDue.value || null,
          section_id: subtaskSection.value || null,
        }),
      });
      subtaskTitle.value = "";
      subtaskDue.value = "";
      await refreshSubtasks();
      toast("Subtask added.");
      subtaskTitle.focus();
    } catch (error) {
      toast(error.message || "Couldn't add the subtask.", { error: true });
    } finally {
      subtaskAdd.disabled = Boolean(currentTask?.completed);
    }
  });
  subtaskTitle.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      subtaskAdd.click();
    }
  });

  window.prefillOpenTask = async (taskId) => {
    if (!taskId) return;
    try {
      const data = await fetchJson(`/api/tasks/${taskId}`);
      mode = "edit";
      currentTask = data.task;
      projects = data.projects || [];
      form.action = `/tasks/${taskId}/update`;
      $("[data-task-redirect]", dialog).value = currentLocation();
      dialogTitle.textContent = "EDIT TASK";
      parentField.hidden = true;
      subtasksSection.hidden = false;
      deleteButton.hidden = false;
      submitButton.textContent = "Save task";
      $("#pf-task-title", dialog).value = currentTask.title || "";
      $("#pf-task-notes", dialog).value = currentTask.notes || "";
      $("#pf-task-due", dialog).value = currentTask.due_date || "";
      $("#pf-task-priority", dialog).value = String(currentTask.priority || 2);
      $("#pf-task-labels", dialog).value = (currentTask.labels || []).join(", ");
      const focusInput = $("[data-task-focus]", dialog);
      focusInput.checked = Boolean(currentTask.is_focus);
      focusInput.disabled = Boolean(currentTask.parent_task_id);
      focusInput.title = currentTask.parent_task_id ? "Subtasks are not part of Top 3" : "";

      fillProjectSelect(currentTask.project_id || "");
      projectSelect.disabled = Boolean(currentTask.parent_task_id);
      projectSelect.title = currentTask.parent_task_id ? "Subtasks inherit the parent project" : "";
      fillSections(currentTask.project_id || "", currentTask.section_id || "");
      renderParent(currentTask);
      renderSubtasks(currentTask, data.subtasks || []);
      openOverlay(dialog);
    } catch (error) {
      toast(error.message || "Couldn't open this task.", { error: true });
    }
  };

  window.prefillNewTask = async (options = {}) => {
    try {
      const data = await fetchJson("/api/task-options");
      mode = "create";
      currentTask = null;
      currentSubtasks = [];
      projects = data.projects || [];
      parentTasks = data.parents || [];
      form.reset();
      form.action = "/tasks";
      $("[data-task-redirect]", dialog).value = currentLocation();
      dialogTitle.textContent = "ADD TASK";
      parentField.hidden = false;
      subtasksSection.hidden = true;
      deleteButton.hidden = true;
      submitButton.textContent = "Create task";
      fillProjectSelect(options.projectId || "");
      fillSections(options.projectId || "", options.sectionId || "");
      fillParentSelect(options.parentId || "");
      fillSubtaskSections(options.projectId || "", options.sectionId || "");
      $("#pf-task-due", dialog).value = options.dueDate || "";
      $("#pf-task-priority", dialog).value = String(options.priority || 2);
      $("#pf-task-labels", dialog).value = "";
      $("#pf-task-notes", dialog).value = "";
      const focusInput = $("[data-task-focus]", dialog);
      focusInput.checked = Boolean(options.focus);
      focusInput.disabled = false;
      focusInput.title = "";
      projectSelect.disabled = false;
      projectSelect.title = "";
      parentBox.hidden = true;
      subtaskList.replaceChildren();
      subtaskProgress.textContent = "";
      if (options.parentId) {
        applyParentSelection(options.parentId);
      }
      openOverlay(dialog);
    } catch (error) {
      toast(error.message || "Couldn't open the task composer.", { error: true });
    }
  };

  document.addEventListener("click", (event) => {
    const button = event.target.closest("[data-open-task-composer]");
    if (!button) return;
    event.preventDefault();
    window.prefillNewTask({
      parentId: button.dataset.taskParent || "",
      projectId: button.dataset.taskProject || "",
      sectionId: button.dataset.taskSection || "",
      dueDate: button.dataset.taskDue || "",
      focus: button.dataset.taskFocus === "true",
    });
  });

  document.addEventListener("click", (event) => {
    const addSubtask = event.target.closest("[data-add-subtask]");
    if (addSubtask) {
      event.preventDefault();
      window.prefillNewTask({ parentId: addSubtask.dataset.addSubtask });
      return;
    }
    const button = event.target.closest("[data-edit-task]");
    if (!button) return;
    event.preventDefault();
    window.prefillOpenTask(button.dataset.editTask);
  });
  document.addEventListener("dblclick", (event) => {
    const host = event.target.closest('[data-context="task"]');
    if (!host || event.target.closest("button, a, input, textarea, select")) return;
    window.prefillOpenTask(host.dataset.taskId);
  });
}

function setupContextMenuKeys() {
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && contextMenuNode) {
      event.preventDefault();
      closeContextMenu();
    }
  }, true);
}

function setupPreviews() {
  const preview = $("#pf-preview");
  if (!preview) return;
  let timer;
  document.addEventListener("mouseover", async (event) => {
    const link = event.target.closest?.('a.wikilink, a[href^="/notes/"]');
    if (!link || link.closest(".pf-sidebar, .pf-tabbar, .pf-palette-item")) return;
    const match = link.getAttribute("href")?.match(/^\/notes\/([0-9a-f-]{36})/);
    if (!match) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        const data = await fetchJson(`/api/notes/${match[1]}/preview`);
        preview.innerHTML = `<div class="row between"><h4>${escapeHtml(data.title)}</h4><span class="pf-badge">${escapeHtml(data.kind)}</span></div><div class="snippet">${escapeHtml(data.snippet || "No text yet.")}</div><div class="meta"><span>${data.backlinks} backlinks</span>${(data.tags || []).map((tag) => `<span class="pf-tag">${escapeHtml(tag)}</span>`).join("")}</div><a class="pf-btn sm" style="margin-top:8px" href="${escapeHtml(data.href)}">Open</a>`;
        const rect = link.getBoundingClientRect();
        preview.style.position = "fixed";
        preview.style.zIndex = "75";
        const width = 340;
        let left = rect.left + 12;
        if (left + width > window.innerWidth - 12) left = window.innerWidth - width - 12;
        preview.style.left = `${Math.max(12, left)}px`;
        const top = rect.bottom + 6 + 180 > window.innerHeight ? rect.top - 190 : rect.bottom + 6;
        preview.style.top = `${Math.max(12, top)}px`;
        preview.hidden = false;
      } catch {
        /* non-blocking */
      }
    }, 220);
  });
  document.addEventListener("mouseout", (event) => {
    if (event.target.closest?.('a.wikilink, a[href^="/notes/"]')) {
      clearTimeout(timer);
      setTimeout(() => {
        if (!preview.matches(":hover")) preview.hidden = true;
      }, 140);
    }
  });
  preview.addEventListener("mouseleave", () => {
    preview.hidden = true;
  });
}

function renderMath(root = document) {
  $$("[data-math]", root).forEach((el) => {
    if (el.dataset.mathRendered === "yes" || el.closest(".tiptap")) return;
    try {
      katex.render(el.dataset.math || el.textContent, el, {
        throwOnError: false,
        displayMode: el.classList.contains("math-display"),
        output: "html",
      });
      el.dataset.mathRendered = "yes";
    } catch {
      /* leave raw */
    }
  });
}

function setupTimers() {
  $$("[data-timer]").forEach((root) => {
    const habitId = root.dataset.timer;
    const display = root.querySelector("[data-timer-display]");
    const minutes = root.querySelector("[data-timer-minutes]");
    const start = root.querySelector("[data-timer-start]");
    const pause = root.querySelector("[data-timer-pause]");
    const reset = root.querySelector("[data-timer-reset]");
    if (!display) return;
    const key = `prefill.timer.${habitId}`;
    let state = { runningSince: null, accumulated: 0 };
    try {
      state = { ...state, ...JSON.parse(localStorage.getItem(key) || "{}") };
    } catch {
      /* ignore */
    }
    let interval;
    const totalSeconds = () =>
      state.accumulated + (state.runningSince ? (Date.now() - state.runningSince) / 1000 : 0);
    const paint = () => {
      const seconds = Math.floor(totalSeconds());
      display.textContent = `${String(Math.floor(seconds / 60)).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}`;
      if (minutes) minutes.value = String(Math.max(1, Math.round(seconds / 60)));
    };
    const save = () => localStorage.setItem(key, JSON.stringify(state));
    const tick = () => {
      paint();
      if (state.runningSince) interval = setTimeout(tick, 1000);
    };
    start?.addEventListener("click", () => {
      if (state.runningSince) return;
      state.runningSince = Date.now();
      save();
      tick();
      start.hidden = true;
      if (pause) pause.hidden = false;
      setSaveState("saving", "timer running");
    });
    pause?.addEventListener("click", () => {
      if (state.runningSince) {
        state.accumulated += (Date.now() - state.runningSince) / 1000;
        state.runningSince = null;
      }
      save();
      clearTimeout(interval);
      paint();
      start.hidden = false;
      pause.hidden = true;
      setSaveState("", "ready");
    });
    reset?.addEventListener("click", () => {
      state = { runningSince: null, accumulated: 0 };
      save();
      clearTimeout(interval);
      paint();
      if (start) start.hidden = false;
      if (pause) pause.hidden = true;
    });
    paint();
    if (state.runningSince) {
      if (start) start.hidden = true;
      if (pause) pause.hidden = false;
      tick();
    }
  });
}

function setupInboxKeys() {
  const rows = $$("[data-inbox-row]");
  if (!rows.length) return;
  let index = -1;
  const focus = (next) => {
    if (!rows.length) return;
    index = Math.max(0, Math.min(rows.length - 1, next));
    rows.forEach((row) => row.classList.remove("selected"));
    rows[index].classList.add("selected");
    rows[index].querySelector("button, a, input, select")?.focus();
    rows[index].scrollIntoView({ block: "nearest" });
  };
  document.addEventListener("keydown", (event) => {
    if (isTyping(document.activeElement) || topOverlay()) return;
    if (event.key === "j") {
      event.preventDefault();
      focus(index + 1);
    } else if (event.key === "k") {
      event.preventDefault();
      focus(index - 1);
    } else if (event.key === "x" && rows[index]) {
      event.preventDefault();
      rows[index].querySelector("[data-inbox-delete]")?.click();
    }
  });
}

function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/* ---------- Whiteboard ---------- */

const BOARD_TYPES = [
  "frame",
  "rect",
  "ellipse",
  "diamond",
  "arrow",
  "line",
  "text",
  "sticky",
  "note",
  "image",
];

function boardSvg(board, { interactive = false, className = "" } = {}) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("class", `pf-board-svg ${className}`.trim());
  svg.setAttribute("width", "4000");
  svg.setAttribute("height", "3000");
  const defs = document.createElementNS(ns, "defs");
  defs.innerHTML =
    '<marker id="pf-board-arrowhead" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="#a3a3a3"/></marker>';
  svg.appendChild(defs);
  const g = document.createElementNS(ns, "g");
  g.setAttribute("class", "pf-board-viewport");
  svg.appendChild(g);
  for (const object of board.objects || []) {
    g.appendChild(boardObjectNode(object, ns, interactive));
  }
  return { svg, g };
}

function boardObjectNode(object, ns, interactive) {
  const g = document.createElementNS(ns, "g");
  g.setAttribute("class", `pf-board-object${interactive ? "" : " static"}`);
  g.dataset.id = object.id;
  g.setAttribute("transform", `translate(${object.x} ${object.y})`);
  const w = object.w ?? 100;
  const h = object.h ?? 60;
  const text = object.text || "";
  const make = (tag, attrs) => {
    const node = document.createElementNS(ns, tag);
    Object.entries(attrs).forEach(([key, value]) => node.setAttribute(key, value));
    return node;
  };
  if (object.type === "stroke") {
    const points = (object.points || [])
      .map(([px, py]) => `${px},${py}`)
      .join(" ");
    if (points) {
      g.appendChild(
        make("polyline", {
          class: "stroke-line",
          points,
          fill: "none",
          stroke: object.stroke || "#a3a3a3",
          "stroke-width": object.stroke_width || 2,
          opacity: object.opacity || 1,
          "stroke-linecap": "round",
          "stroke-linejoin": "round",
        }),
      );
    }
  } else if (object.type === "frame") {
    g.appendChild(
      make("rect", {
        class: "frame-bg",
        x: 0,
        y: 0,
        width: w,
        height: h,
        fill: "none",
        stroke: "#333",
        "stroke-dasharray": "4 3",
      }),
    );
    const label = make("text", { class: "frame-label", x: 8, y: 16 });
    label.textContent = text || "FRAME";
    g.appendChild(label);
  } else if (object.type === "ellipse") {
    g.appendChild(
      make("ellipse", {
        class: "shape-bg",
        cx: w / 2,
        cy: h / 2,
        rx: w / 2,
        ry: h / 2,
        fill: object.color || "transparent",
        stroke: object.stroke || "#525252",
      }),
    );
    boardText(g, text, w);
  } else if (object.type === "diamond") {
    g.appendChild(
      make("polygon", {
        class: "shape-bg",
        points: `${w / 2},0 ${w},${h / 2} ${w / 2},${h} 0,${h / 2}`,
        fill: object.color || "transparent",
        stroke: object.stroke || "#525252",
      }),
    );
    boardText(g, text, w);
  } else if (object.type === "arrow" || object.type === "line") {
    g.appendChild(
      make("line", {
        class: "arrow-line",
        x1: 0,
        y1: 0,
        x2: w,
        y2: h,
        "marker-end": object.type === "arrow" ? "url(#pf-board-arrowhead)" : "",
      }),
    );
  } else if (object.type === "text") {
    boardText(g, text, w, "text-object");
  } else if (object.type === "sticky") {
    g.appendChild(
      make("rect", {
        class: "sticky-bg",
        width: w,
        height: h,
        fill: object.color || "#1d1508",
        stroke: object.stroke || "#5c3b00",
      }),
    );
    boardText(g, text, w);
  } else if (object.type === "note") {
    g.appendChild(
      make("rect", {
        class: "note-bg",
        width: w,
        height: h,
        fill: "#111",
        stroke: object.stroke || "#525252",
      }),
    );
    const badge = make("text", { class: "frame-label", x: 8, y: 14 });
    badge.textContent = "NOTE";
    g.appendChild(badge);
    boardText(g, text, w, "note-text", 30);
    g.style.cursor = interactive ? "pointer" : "default";
  } else if (object.type === "image") {
    if (object.media_id) {
      g.appendChild(
        make("image", {
          href: `/media/${object.media_id}`,
          width: w,
          height: h,
          preserveAspectRatio: "xMidYMid slice",
        }),
      );
    } else {
      g.appendChild(
        make("rect", { width: w, height: h, fill: "#0d0d0d", stroke: "#525252" }),
      );
    }
  } else {
    g.appendChild(
      make("rect", {
        class: "shape-bg",
        width: w,
        height: h,
        fill: object.color || "transparent",
        stroke: object.stroke || "#525252",
      }),
    );
    boardText(g, text, w);
  }
  if (interactive) {
    const outline = make("rect", {
      class: "shape-outline",
      x: 0,
      y: 0,
      width: w,
      height: h,
      fill: "none",
      stroke: "transparent",
      "stroke-width": 1,
    });
    g.appendChild(outline);
    if (object.type !== "stroke") {
      const handle = make("rect", {
        class: "resize-handle",
        x: w - 4,
        y: h - 4,
        width: 8,
        height: 8,
        fill: "#f59e0b",
        opacity: 0,
      });
      g.appendChild(handle);
    }
  }
  return g;
}

function boardText(g, text, width, className = "", offset = 20) {
  if (!text) return;
  const ns = "http://www.w3.org/2000/svg";
  const label = document.createElementNS(ns, "text");
  label.setAttribute("x", 8);
  label.setAttribute("y", offset);
  if (className) label.setAttribute("class", className);
  const max = Math.max(6, Math.floor((width - 16) / 7));
  const words = text.split(/\s+/);
  let line = "";
  let lineIndex = 0;
  for (const word of words) {
    if (line && (line + " " + word).length > max) {
      const tspan = document.createElementNS(ns, "tspan");
      tspan.setAttribute("x", 8);
      tspan.setAttribute("dy", lineIndex === 0 ? 0 : 15);
      tspan.textContent = line;
      label.appendChild(tspan);
      lineIndex += 1;
      if (lineIndex > 12) break;
      line = word;
    } else {
      line = line ? `${line} ${word}` : word;
    }
  }
  if (line && lineIndex <= 12) {
    const tspan = document.createElementNS(ns, "tspan");
    tspan.setAttribute("x", 8);
    tspan.setAttribute("dy", lineIndex === 0 ? 0 : 15);
    tspan.textContent = line;
    label.appendChild(tspan);
  }
  g.appendChild(label);
}

class WhiteboardEditor {
  constructor(root) {
    this.root = root;
    this.noteId = root.dataset.boardRoot;
    if (!root.querySelector(".pf-board-canvas")) {
      root.classList.add("pf-board-root");
      root.innerHTML = boardEditorMarkup();
    }
    this.canvas = root.querySelector(".pf-board-canvas");
    this.board = { version: 1, objects: [] };
    this.tool = "select";
    this.selected = null;
    this.viewport = { x: 40, y: 40, scale: 1 };
    this.snap = true;
    this.undoStack = [];
    this.redoStack = [];
    this.dirty = false;
    this.saving = false;
    this.drag = null;
    this.defaultColor = "#1d1508";
    this.defaultStroke = "#525252";
    this.defaultHighlight = "#f59e0b";
    this.spaceDown = false;
    this.mount();
  }

  async mount() {
    try {
      const data = await fetchJson(`/api/boards/${this.noteId}`);
      this.board = data.board || { version: 1, objects: [] };
      this.title = data.title || "Whiteboard";
    } catch (error) {
      toast(error.message || "Couldn't load this board.", { error: true });
    }
    this.canvas.replaceChildren();
    this.rootEl = document.createElement("div");
    this.rootEl.className = "pf-board-viewport";
    this.canvas.appendChild(this.rootEl);
    this.render();
    this.bind();
    this.setTool("select");
  }

  snapshot() {
    return JSON.stringify(this.board);
  }

  pushUndo() {
    this.undoStack.push(this.snapshot());
    if (this.undoStack.length > 60) this.undoStack.shift();
    this.redoStack = [];
  }

  undo() {
    if (!this.undoStack.length) return;
    this.redoStack.push(this.snapshot());
    this.board = JSON.parse(this.undoStack.pop());
    this.selected = null;
    this.dirty = true;
    this.render();
    this.scheduleSave();
  }

  redo() {
    if (!this.redoStack.length) return;
    this.undoStack.push(this.snapshot());
    this.board = JSON.parse(this.redoStack.pop());
    this.selected = null;
    this.dirty = true;
    this.render();
    this.scheduleSave();
  }

  render() {
    if (!this.rootEl) return;
    const { svg, g } = boardSvg(this.board, { interactive: true });
    this.svg = svg;
    this.viewportGroup = g;
    g.setAttribute(
      "transform",
      `translate(${this.viewport.x} ${this.viewport.y}) scale(${this.viewport.scale})`,
    );
    this.rootEl.replaceChildren(svg);
    this.paintSelection();
    this.renderMinimap();
    const hint = this.root.querySelector("[data-board-empty]");
    if (hint) hint.hidden = this.board.objects.length > 0;
    this.updateStatus();
  }

  paintSelection() {
    if (!this.selected) return;
    const node = this.svg.querySelector(`[data-id="${CSS.escape(this.selected)}"]`);
    if (!node) return;
    node.classList.add("selected");
    const handle = node.querySelector(".resize-handle");
    if (handle) handle.setAttribute("opacity", "1");
  }

  renderMinimap() {
    const minimap = this.root.querySelector(".pf-board-minimap");
    if (!minimap) return;
    const objects = this.board.objects || [];
    let maxX = 800;
    let maxY = 600;
    objects.forEach((object) => {
      maxX = Math.max(maxX, object.x + object.w);
      maxY = Math.max(maxY, object.y + object.h);
    });
    const scale = Math.min(140 / maxX, 90 / maxY);
    const shapes = objects
      .slice(0, 120)
      .map(
        (object) =>
          `<rect x="${object.x * scale}" y="${object.y * scale}" width="${Math.max(2, object.w * scale)}" height="${Math.max(2, object.h * scale)}" fill="#3a3a3a" stroke="#525252" stroke-width=".4"/>`,
      )
      .join("");
    minimap.innerHTML = `<svg viewBox="0 0 150 100" width="150" height="100">${shapes}</svg>`;
  }

  updateStatus() {
    const count = this.board.objects.length;
    const status = this.root.querySelector("[data-board-status]");
    if (status) status.textContent = `${count} object${count === 1 ? "" : "s"} · ${Math.round(this.viewport.scale * 100)}%`;
    setSaveState(this.saving ? "saving" : this.dirty ? "saving" : "saved", this.saving ? "saving board…" : this.dirty ? "unsaved board" : "board saved");
  }

  scheduleSave() {
    clearTimeout(this.saveTimer);
    this.updateStatus();
    this.saveTimer = setTimeout(() => this.save(), 700);
  }

  async save() {
    if (this.saving) return;
    this.saving = true;
    this.updateStatus();
    try {
      await fetchJson(`/api/boards/${this.noteId}`, {
        method: "PUT",
        body: JSON.stringify({ board: this.board }),
      });
      this.dirty = false;
      setSaveState("saved", "board saved");
    } catch (error) {
      setSaveState("error", "board not saved");
      toast(error.message || "Couldn't save the board.", { error: true });
    } finally {
      this.saving = false;
      this.updateStatus();
    }
  }

  toWorld(event) {
    const rect = this.canvas.getBoundingClientRect();
    return {
      x: (event.clientX - rect.left - this.viewport.x) / this.viewport.scale,
      y: (event.clientY - rect.top - this.viewport.y) / this.viewport.scale,
    };
  }

  snapValue(value) {
    return this.snap ? Math.round(value / 16) * 16 : Math.round(value);
  }

  brushSettings() {
    if (this.tool === "pencil") {
      return { color: this.defaultStroke, width: 1.5, opacity: 1 };
    }
    if (this.tool === "highlighter") {
      return { color: this.defaultHighlight, width: 14, opacity: 0.3 };
    }
    return { color: this.defaultStroke, width: 2.5, opacity: 1 };
  }

  setTool(tool) {
    this.tool = tool;
    this.canvas.dataset.tool = tool;
    this.root.querySelectorAll("[data-board-tool]").forEach((button) =>
      button.classList.toggle("active", button.dataset.boardTool === tool),
    );
    this.canvas.style.cursor = tool === "pan" ? "grab" : tool === "select" ? "default" : "crosshair";
  }

  addObject(object) {
    this.pushUndo();
    const id = crypto.randomUUID ? crypto.randomUUID() : `obj-${Date.now()}-${Math.random().toString(16).slice(2)}`;
    this.board.objects.push({ id, x: 80, y: 80, w: 160, h: 100, text: "", color: "#111111", stroke: "#525252", ...object });
    this.selected = id;
    this.dirty = true;
    this.render();
    this.scheduleSave();
  }

  async chooseNote() {
    const type = this.tool === "note" ? "any" : "note";
    const overlay = document.createElement("div");
    overlay.className = "pf-overlay center";
    overlay.innerHTML = `
      <div class="pf-dialog confirm" role="dialog" aria-modal="true">
        <div class="pf-dialog-head"><span>LINK A NOTE</span><button class="pf-dialog-close" type="button" aria-label="Close"><span class="icon">close</span></button></div>
        <div class="pf-palette-input"><input type="text" placeholder="Search notes and boards…" aria-label="Search notes"></div>
        <div class="pf-palette-list" style="max-height:280px"></div>
        <div class="pf-dialog-foot"><span>Enter inserts the first result</span></div>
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
        items = await fetchJson(`/api/picker?kind=${type}&q=${encodeURIComponent(query)}`);
        list.innerHTML = items
          .map(
            (item) =>
              `<button type="button" class="pf-palette-item" data-pick="${item.id}" data-title="${escapeHtml(item.title)}"><span class="icon icon-sm">${item.kind === "board" ? "dashboard" : "description"}</span><span class="grow truncate">${escapeHtml(item.title)}</span><span class="tiny muted">${escapeHtml(item.subtitle || "")}</span></button>`,
          )
          .join("") || '<div class="pf-palette-empty">No matches.</div>';
        list.querySelectorAll("[data-pick]").forEach((button) =>
          button.addEventListener("click", () => {
            insert(button.dataset.pick, button.dataset.title, button.closest(".pf-palette-item")?.querySelector(".icon")?.textContent === "dashboard" ? "board" : "note");
          }),
        );
      } catch {
        list.innerHTML = '<div class="pf-palette-empty">Couldn\'t load notes.</div>';
      }
    };
    const insert = (id, title, kind) => {
      const center = this.canvas.getBoundingClientRect();
      const point = {
        x: this.snapValue((center.width / 2 - this.viewport.x) / this.viewport.scale - 95),
        y: this.snapValue((center.height / 2 - this.viewport.y) / this.viewport.scale - 60),
      };
      this.addObject({ type: "note", note_id: id, text: title, x: point.x, y: point.y, w: 190, h: 120, stroke: kind === "board" ? "#f59e0b" : "#525252" });
      close();
    };
    input.addEventListener(
      "input",
      debounce(() => load(input.value), 150),
    );
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && items[0]) insert(items[0].id, items[0].title, items[0].kind);
      if (event.key === "Escape") close();
    });
    await load("");
    setTimeout(() => input.focus(), 20);
  }

  async uploadImage(file) {
    const form = new FormData();
    form.append("file", file);
    setSaveState("saving", "uploading image…");
    try {
      const response = await fetch("/media", { method: "POST", body: form });
      if (!response.ok) throw new Error("Upload failed.");
      const media = await response.json();
      const center = this.canvas.getBoundingClientRect();
      this.addObject({
        type: "image",
        media_id: media.id,
        x: this.snapValue((center.width / 2 - this.viewport.x) / this.viewport.scale - 100),
        y: this.snapValue((center.height / 2 - this.viewport.y) / this.viewport.scale - 70),
        w: 200,
        h: 140,
      });
      setSaveState("saved", "image added");
    } catch (error) {
      setSaveState("error", "upload failed");
      toast(error.message || "Couldn't upload that image.", { error: true });
    }
  }

  bind() {
    this.canvas.addEventListener("pointerdown", (event) => {
      if (event.button === 1 || this.spaceDown || this.tool === "pan" || event.target.closest(".pf-board-tools, .pf-board-style")) {
        this.startPan(event);
        return;
      }
      const objectNode = event.target.closest(".pf-board-object");
      if (this.tool === "select" && objectNode) {
        const id = objectNode.dataset.id;
        this.selected = id;
        this.paintSelection();
        this.render();
        const object = this.board.objects.find((candidate) => candidate.id === id);
        if (!object) return;
        if (event.target.classList.contains("resize-handle")) {
          this.drag = { mode: "resize", object, start: this.toWorld(event), w: object.w, h: object.h };
        } else {
          this.drag = { mode: "move", object, start: this.toWorld(event), x: object.x, y: object.y };
        }
        this.pushUndo();
        this.canvas.setPointerCapture(event.pointerId);
        event.preventDefault();
        return;
      }
      if (this.tool === "select") {
        this.selected = null;
        this.render();
        this.startPan(event);
        return;
      }
      if (this.tool === "note") {
        this.chooseNote();
        return;
      }
      if (this.tool === "image") {
        this.imageInput?.click();
        return;
      }
      const point = this.toWorld(event);
      const id = crypto.randomUUID ? crypto.randomUUID() : `obj-${Date.now()}-${Math.random().toString(16).slice(2)}`;
      if (["pencil", "pen", "highlighter"].includes(this.tool)) {
        const brush = this.brushSettings();
        const object = {
          id,
          type: "stroke",
          tool: this.tool,
          x: 0,
          y: 0,
          w: 1,
          h: 1,
          points: [[point.x, point.y]],
          text: "",
          color: "transparent",
          stroke: brush.color,
          stroke_width: brush.width,
          opacity: brush.opacity,
        };
        this.drag = { mode: "draw", object };
        this.pushUndo();
        this.board.objects.push(object);
        this.selected = id;
        this.dirty = true;
        this.render();
        this.canvas.setPointerCapture(event.pointerId);
        event.preventDefault();
        return;
      }
      const object = {
        id,
        type: this.tool,
        x: this.snapValue(point.x),
        y: this.snapValue(point.y),
        w: this.tool === "text" ? 200 : 16,
        h: this.tool === "arrow" || this.tool === "line" ? 16 : 16,
        text: this.tool === "text" ? "Text" : "",
        color: this.defaultColor,
        stroke: this.defaultStroke,
      };
      if (this.tool === "arrow" || this.tool === "line") object.h = 0;
      this.drag = { mode: "create", object, start: point };
      this.pushUndo();
      this.board.objects.push(object);
      this.selected = object.id;
      this.dirty = true;
      this.render();
      this.canvas.setPointerCapture(event.pointerId);
      event.preventDefault();
    });

    this.canvas.addEventListener("pointermove", (event) => {
      if (!this.drag) return;
      const point = this.toWorld(event);
      if (this.drag.mode === "pan") {
        this.viewport.x += event.movementX;
        this.viewport.y += event.movementY;
        this.render();
        return;
      }
      if (this.drag.mode === "draw") {
        const points = this.drag.object.points;
        const last = points[points.length - 1];
        if (!last || Math.hypot(point.x - last[0], point.y - last[1]) > 1.3) {
          points.push([point.x, point.y]);
          if (points.length > 5000) points.shift();
          this.dirty = true;
          this.render();
        }
        return;
      }
      if (this.drag.mode === "move") {
        this.drag.object.x = this.snapValue(this.drag.x + point.x - this.drag.start.x);
        this.drag.object.y = this.snapValue(this.drag.y + point.y - this.drag.start.y);
      } else if (this.drag.mode === "resize") {
        this.drag.object.w = Math.max(16, this.snapValue(this.drag.w + point.x - this.drag.start.x));
        this.drag.object.h = Math.max(16, this.snapValue(this.drag.h + point.y - this.drag.start.y));
      } else if (this.drag.mode === "create") {
        this.drag.object.w = Math.max(8, this.snapValue(point.x - this.drag.object.x));
        this.drag.object.h = Math.max(0, this.snapValue(point.y - this.drag.object.y));
      }
      this.dirty = true;
      this.render();
    });

    const endDrag = () => {
      if (!this.drag) return;
      if (this.drag.mode === "draw") {
        const object = this.drag.object;
        const points = object.points || [];
        if (points.length === 1) points.push([points[0][0] + 0.1, points[0][1] + 0.1]);
        const xs = points.map((point) => point[0]);
        const ys = points.map((point) => point[1]);
        const minX = Math.min(...xs);
        const minY = Math.min(...ys);
        const maxX = Math.max(...xs);
        const maxY = Math.max(...ys);
        object.points = points.map(([x, y]) => [x - minX, y - minY]);
        object.x = minX;
        object.y = minY;
        object.w = Math.max(1, maxX - minX);
        object.h = Math.max(1, maxY - minY);
        this.dirty = true;
        this.drag = null;
        this.scheduleSave();
        this.render();
        return;
      }
      if (this.drag.mode === "create") {
        const object = this.drag.object;
        if (object.type !== "arrow" && object.type !== "line" && (object.w < 24 || object.h < 24)) {
          object.w = object.type === "sticky" ? 160 : 160;
          object.h = object.type === "sticky" ? 150 : 100;
        }
        if (object.type === "arrow" || object.type === "line") {
          if (object.w === 0 && object.h === 0) {
            object.w = 160;
          }
        }
        this.board.objects = this.board.objects.filter((candidate) => candidate !== object || object.w > 0 || object.h > 0);
        this.setTool("select");
      }
      this.drag = null;
      if (this.dirty) this.scheduleSave();
      this.render();
    };
    this.canvas.addEventListener("pointerup", endDrag);
    this.canvas.addEventListener("pointercancel", endDrag);

    this.canvas.addEventListener("dblclick", (event) => {
      const node = event.target.closest(".pf-board-object");
      if (!node) return;
      const object = this.board.objects.find((candidate) => candidate.id === node.dataset.id);
      if (!object) return;
      if (object.type === "note" && object.note_id && !event.shiftKey) {
        window.location.href = `/notes/${object.note_id}`;
        return;
      }
      const text = window.prompt("Object text", object.text || "");
      if (text !== null) {
        this.pushUndo();
        object.text = text.slice(0, 2000);
        this.dirty = true;
        this.render();
        this.scheduleSave();
      }
    });

    this.canvas.addEventListener(
      "wheel",
      (event) => {
        event.preventDefault();
        if (event.ctrlKey || event.metaKey) {
          const rect = this.canvas.getBoundingClientRect();
          const cx = event.clientX - rect.left;
          const cy = event.clientY - rect.top;
          const previous = this.viewport.scale;
          const next = Math.min(4, Math.max(0.2, previous * (event.deltaY < 0 ? 1.12 : 0.89)));
          this.viewport.x = cx - ((cx - this.viewport.x) / previous) * next;
          this.viewport.y = cy - ((cy - this.viewport.y) / previous) * next;
          this.viewport.scale = next;
        } else {
          this.viewport.x -= event.deltaX;
          this.viewport.y -= event.deltaY;
        }
        this.render();
      },
      { passive: false },
    );

    this.root.querySelectorAll("[data-board-tool]").forEach((button) =>
      button.addEventListener("click", () => {
        const tool = button.dataset.boardTool;
        if (tool === "note") {
          this.tool = "note";
          this.setTool("note");
          this.chooseNote();
        } else if (tool === "image") {
          this.imageInput?.click();
        } else {
          this.setTool(tool);
        }
      }),
    );
    this.root.querySelectorAll("[data-board-action]").forEach((button) =>
      button.addEventListener("click", () => {
        const action = button.dataset.boardAction;
        if (action === "undo") this.undo();
        else if (action === "redo") this.redo();
        else if (action === "zoom-in") {
          this.viewport.scale = Math.min(3, this.viewport.scale * 1.2);
          this.render();
        } else if (action === "zoom-out") {
          this.viewport.scale = Math.max(0.25, this.viewport.scale / 1.2);
          this.render();
        } else if (action === "fit") this.fit();
        else if (action === "export-svg") this.exportSvg();
        else if (action === "export-png") this.exportPng();
        else if (action === "delete") this.deleteSelected();
        else if (action === "snap") {
          this.snap = !this.snap;
          button.classList.toggle("active", this.snap);
        }
      }),
    );
    this.root.querySelectorAll("[data-board-color]").forEach((button) =>
      button.addEventListener("click", () => {
        const color = button.dataset.boardColor;
        this.defaultColor = color;
        const object = this.board.objects.find((candidate) => candidate.id === this.selected);
        if (object) {
          this.pushUndo();
          object.color = color;
          this.dirty = true;
          this.render();
          this.scheduleSave();
        }
        this.root.querySelectorAll("[data-board-color]").forEach((node) =>
          node.classList.toggle("active", node === button),
        );
      }),
    );
    this.root.querySelectorAll("[data-board-stroke]").forEach((button) =>
      button.addEventListener("click", () => {
        const color = button.dataset.boardStroke;
        this.defaultStroke = color;
        const object = this.board.objects.find((candidate) => candidate.id === this.selected);
        if (object) {
          this.pushUndo();
          object.stroke = color;
          this.dirty = true;
          this.render();
          this.scheduleSave();
        }
        this.root.querySelectorAll("[data-board-stroke]").forEach((node) =>
          node.classList.toggle("active", node === button),
        );
      }),
    );
    this.root.querySelectorAll("[data-board-highlight]").forEach((button) =>
      button.addEventListener("click", () => {
        const color = button.dataset.boardHighlight;
        this.defaultHighlight = color;
        const object = this.board.objects.find((candidate) => candidate.id === this.selected);
        if (object && object.type === "stroke" && object.tool === "highlighter") {
          this.pushUndo();
          object.stroke = color;
          this.dirty = true;
          this.render();
          this.scheduleSave();
        }
        this.root.querySelectorAll("[data-board-highlight]").forEach((node) =>
          node.classList.toggle("active", node === button),
        );
      }),
    );
    const imageInput = document.createElement("input");
    imageInput.type = "file";
    imageInput.accept = "image/png,image/jpeg,image/gif,image/webp,image/avif";
    imageInput.hidden = true;
    imageInput.addEventListener("change", () => {
      if (imageInput.files?.[0]) this.uploadImage(imageInput.files[0]);
      imageInput.value = "";
    });
    this.root.appendChild(imageInput);
    this.imageInput = imageInput;
    this.root.querySelector("[data-board-title-input]")?.addEventListener(
      "change",
      async (event) => {
        try {
          await fetchJson(`/api/notes/${this.noteId}/title`, {
            method: "POST",
            body: JSON.stringify({ title: event.target.value }),
          });
          refreshTabTitle(event.target.value);
          toast("Board renamed.");
        } catch (error) {
          toast(error.message || "Couldn't rename the board.", { error: true });
        }
      },
    );
    this.root.addEventListener("keydown", (event) => {
      if (isTyping(document.activeElement)) return;
      if (event.code === "Space") {
        event.preventDefault();
        this.spaceDown = true;
        this.canvas.classList.add("space-pan");
        return;
      }
      const shortcuts = { v: "select", h: "pan", p: "pencil", n: "pen", m: "highlighter" };
      if (!event.metaKey && !event.ctrlKey && !event.altKey && shortcuts[event.key.toLowerCase()]) {
        event.preventDefault();
        this.setTool(shortcuts[event.key.toLowerCase()]);
        return;
      }
      if (event.key === "Delete" || event.key === "Backspace") {
        event.preventDefault();
        this.deleteSelected();
      } else if (event.key === "Escape") {
        this.selected = null;
        this.setTool("select");
        this.render();
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "z") {
        event.preventDefault();
        event.shiftKey ? this.redo() : this.undo();
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        this.save();
      }
    });
    const releaseSpace = (event) => {
      if (event.code === "Space" || event.type === "blur") {
        this.spaceDown = false;
        this.canvas.classList.remove("space-pan");
      }
    };
    this.root.addEventListener("keyup", releaseSpace);
    window.addEventListener("blur", releaseSpace);
    this.root.tabIndex = 0;
  }

  deleteSelected() {
    if (!this.selected) return;
    this.pushUndo();
    this.board.objects = this.board.objects.filter((object) => object.id !== this.selected);
    this.selected = null;
    this.dirty = true;
    this.render();
    this.scheduleSave();
  }

  startPan(event) {
    this.drag = { mode: "pan" };
    this.canvas.classList.add("panning");
    this.canvas.setPointerCapture(event.pointerId);
    const end = () => {
      this.drag = null;
      this.canvas.classList.remove("panning");
      this.canvas.removeEventListener("pointerup", end);
    };
    this.canvas.addEventListener("pointerup", end);
  }

  fit() {
    const objects = this.board.objects || [];
    if (!objects.length) {
      this.viewport = { x: 40, y: 40, scale: 1 };
      this.render();
      return;
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    objects.forEach((object) => {
      minX = Math.min(minX, object.x);
      minY = Math.min(minY, object.y);
      maxX = Math.max(maxX, object.x + object.w);
      maxY = Math.max(maxY, object.y + object.h);
    });
    const rect = this.canvas.getBoundingClientRect();
    const scale = Math.min((rect.width - 80) / Math.max(1, maxX - minX), (rect.height - 80) / Math.max(1, maxY - minY), 2);
    this.viewport.scale = Math.max(0.25, scale);
    this.viewport.x = 40 - minX * this.viewport.scale;
    this.viewport.y = 40 - minY * this.viewport.scale;
    this.render();
  }

  exportSvg() {
    const clone = this.svg.cloneNode(true);
    clone.querySelectorAll(".shape-outline, .resize-handle").forEach((node) => node.remove());
    clone.querySelectorAll(".pf-board-object").forEach((node) => node.classList.remove("selected"));
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    const blob = new Blob([new XMLSerializer().serializeToString(clone)], { type: "image/svg+xml" });
    downloadBlob(blob, `${this.title || "whiteboard"}.svg`);
  }

  async exportPng() {
    const clone = this.svg.cloneNode(true);
    clone.querySelectorAll(".shape-outline, .resize-handle").forEach((node) => node.remove());
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    const data = new XMLSerializer().serializeToString(clone);
    const url = URL.createObjectURL(new Blob([data], { type: "image/svg+xml" }));
    const image = new Image();
    image.onload = () => {
      const canvas = document.createElement("canvas");
      canvas.width = 1600;
      canvas.height = 1000;
      const context = canvas.getContext("2d");
      context.fillStyle = "#000";
      context.fillRect(0, 0, canvas.width, canvas.height);
      context.drawImage(image, 0, 0, canvas.width, canvas.height);
      canvas.toBlob((blob) => blob && downloadBlob(blob, `${this.title || "whiteboard"}.png`), "image/png");
      URL.revokeObjectURL(url);
    };
    image.src = url;
  }
}

function downloadBlob(blob, filename) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = filename.replace(/[^\w.-]+/g, "-");
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

function setupWhiteboards() {
  $$("[data-board-root]").forEach((root) => {
    if (root.dataset.boardMounted === "yes") return;
    root.dataset.boardMounted = "yes";
    new WhiteboardEditor(root);
  });

  $$("[data-board-edit-inline]").forEach((button) =>
    button.addEventListener("click", async () => {
      const noteId = button.dataset.boardEditInline;
      const overlay = document.createElement("div");
      overlay.className = "pf-board-overlay";
      overlay.innerHTML = `
        <div class="pf-board-bar"><div class="row"><span class="icon icon-sm">dashboard</span><strong>Editing embedded board</strong><span class="muted small">Changes save automatically.</span></div><div class="row"><a class="pf-btn sm" href="/notes/${noteId}" target="_blank" rel="noopener">Open full board</a><button class="pf-btn sm" type="button" data-close-board-overlay>Close</button></div></div>
        <div class="pf-board-canvas"><div data-board-root="${noteId}" class="pf-board-page" style="display:contents"></div></div>`;
      document.body.appendChild(overlay);
      const close = () => {
        overlay.remove();
        const preview = document.querySelector(`[data-board-preview="${noteId}"]`);
        if (preview) refreshBoardPreview(noteId, preview);
      };
      overlay.querySelector("[data-close-board-overlay]").addEventListener("click", close);
      const inner = overlay.querySelector("[data-board-root]");
      await mountInlineBoard(inner, noteId);
    }),
  );
}

async function mountInlineBoard(container, noteId) {
  try {
    const data = await fetchJson(`/api/boards/${noteId}`);
    const board = data.board || { version: 1, objects: [] };
    const root = document.createElement("div");
    root.className = "pf-board-root";
    root.dataset.boardRoot = noteId;
    root.innerHTML = boardEditorMarkup();
    container.appendChild(root);
    new WhiteboardEditor(root);
  } catch (error) {
    toast(error.message || "Couldn't open the board.", { error: true });
  }
}

async function refreshBoardPreview(noteId, preview) {
  try {
    const data = await fetchJson(`/api/boards/${noteId}`);
    const { svg } = boardSvg(data.board || { objects: [] });
    preview.replaceChildren(svg);
  } catch {
    /* leave previous preview */
  }
}

function boardEditorMarkup() {
  return `
    <div class="pf-board-page">
      <div class="pf-board-tools">
        <button class="pf-board-tool active" type="button" data-board-tool="select" title="Select"><span class="icon">arrow_selector_tool</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="pan" title="Pan"><span class="icon">pan_tool</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="rect" title="Rectangle"><span class="icon">rectangle</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="ellipse" title="Ellipse"><span class="icon">circle</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="diamond" title="Diamond"><span class="icon">diamond</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="arrow" title="Arrow"><span class="icon">arrow_right_alt</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="line" title="Line"><span class="icon">horizontal_rule</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="text" title="Text"><span class="icon">title</span></button>
        <span class="pf-board-tool-sep"></span>
        <button class="pf-board-tool" type="button" data-board-tool="pencil" title="Pencil"><span class="icon">edit</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="pen" title="Pen"><span class="icon">ink_pen</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="highlighter" title="Highlighter"><span class="icon">highlight</span></button>
        <span class="pf-board-tool-sep"></span>
        <button class="pf-board-tool" type="button" data-board-tool="sticky" title="Sticky note"><span class="icon">sticky_note_2</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="frame" title="Frame"><span class="icon">crop_free</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="note" title="Link a note"><span class="icon">note_add</span></button>
        <button class="pf-board-tool" type="button" data-board-tool="image" title="Image"><span class="icon">image</span></button>
      </div>
      <div class="pf-board-canvas" tabindex="0"></div>
      <div class="pf-board-style">
        <h4>Fill</h4>
        <div class="row wrap">
          ${["#111111", "#1d1508", "#0b1a20", "#180b1a", "#052e16", "#2a1700", "transparent"].map((color) => `<button class="pf-board-tool${color === "#1d1508" ? " active" : ""}" type="button" data-board-color="${color}" title="${color}" style="border-color:#333"><span class="pf-dot" style="background:${color === "transparent" ? "transparent" : color};border:1px solid #525252"></span></button>`).join("")}
        </div>
        <h4>Stroke</h4>
        <div class="row wrap">
          ${["#525252", "#a3a3a3", "#f59e0b", "#3b82f6", "#22c55e", "#ef4444"].map((color) => `<button class="pf-board-tool" type="button" data-board-stroke="${color}" title="${color}" style="border-color:#333"><span class="pf-dot" style="background:${color}"></span></button>`).join("")}
        </div>
        <h4>Highlighter</h4>
        <div class="row wrap">
          ${["#f59e0b", "#22c55e", "#3b82f6", "#ec4899"].map((color) => `<button class="pf-board-tool${color === "#f59e0b" ? " active" : ""}" type="button" data-board-highlight="${color}" title="${color}" style="border-color:#333"><span class="pf-dot" style="background:${color}"></span></button>`).join("")}
        </div>
        <div class="sep"></div>
        <label class="pf-checkline"><input type="checkbox" checked data-board-action="snap"> Snap to 16px</label>
        <p class="tiny muted" style="margin:0;text-transform:none;letter-spacing:0">Space+drag pans · Ctrl/⌘+wheel zooms</p>
        <div class="row between small muted"><span data-board-status>0 objects</span><span class="row" style="gap:2px"><button class="pf-btn icon-only sm" type="button" data-board-action="zoom-out" aria-label="Zoom out"><span class="icon icon-sm">remove</span></button><button class="pf-btn icon-only sm" type="button" data-board-action="fit" aria-label="Fit"><span class="icon icon-sm">crop_free</span></button><button class="pf-btn icon-only sm" type="button" data-board-action="zoom-in" aria-label="Zoom in"><span class="icon icon-sm">add</span></button></span></div>
      </div>
      <div class="pf-board-minimap"></div>
      <div class="pf-board-empty pf-empty" data-board-empty="true" style="position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);width:360px;max-width:80%;pointer-events:none">
        <div class="pf-empty-title">Empty whiteboard</div>
        <p class="pf-empty-copy">Pick a shape, draw with pencil/pen/highlighter, add a sticky, or link a note. Space+drag pans and Ctrl/⌘+wheel zooms.</p>
      </div>
      <div class="pf-board-bar" style="position:absolute;bottom:0;left:0;right:0;background:#0a0a0a">
        <div class="row">
          <button class="pf-btn sm" type="button" data-board-action="undo"><span class="icon icon-sm">undo</span>Undo</button>
          <button class="pf-btn sm" type="button" data-board-action="redo"><span class="icon icon-sm">redo</span>Redo</button>
          <button class="pf-btn sm" type="button" data-board-action="delete"><span class="icon icon-sm">delete</span>Delete</button>
        </div>
        <div class="row">
          <button class="pf-btn sm" type="button" data-board-action="export-svg">SVG</button>
          <button class="pf-btn sm" type="button" data-board-action="export-png">PNG</button>
        </div>
      </div>
    </div>`;
}

/* ---------- Graph ---------- */

async function setupGraph() {
  const root = $("[data-graph]");
  if (!root) return;
  const svg = root.querySelector("svg");
  const empty = $("[data-graph-empty]", root);
  if (!svg) return;
  let data;
  try {
    data = await fetchJson("/api/graph");
  } catch (error) {
    toast(error.message || "Couldn't load the graph.", { error: true });
    return;
  }
  const filters = {
    notes: true,
    boards: true,
    journal: $("[data-graph-journal]")?.checked ?? true,
    books: $("[data-graph-books]")?.checked ?? true,
    orphans: $("[data-graph-orphans]")?.checked ?? true,
  };
  const search = $("[data-graph-search]");
  let nodes = data.nodes || [];
  let edges = data.edges || [];
  const width = svg.clientWidth || 900;
  const height = svg.clientHeight || 600;
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  const visibleNodes = () => {
    const query = (search?.value || "").toLowerCase();
    const degree = new Map();
    edges.forEach((edge) => {
      degree.set(edge.source, (degree.get(edge.source) || 0) + 1);
      degree.set(edge.target, (degree.get(edge.target) || 0) + 1);
    });
    return nodes.filter((node) => {
      if (node.kind === "board" && !filters.boards) return false;
      if (node.kind === "journal" && !filters.journal) return false;
      if (node.kind === "book" && !filters.books) return false;
      if (!filters.orphans && !(degree.get(node.id) > 0)) return false;
      if (query && !node.title.toLowerCase().includes(query)) return false;
      return true;
    });
  };
  let positions = new Map();
  let dragged = null;
  let pan = null;
  let transform = { x: 0, y: 0, scale: 1 };
  const applyTransform = () => {
    content.setAttribute(
      "transform",
      `translate(${transform.x} ${transform.y}) scale(${transform.scale})`,
    );
  };
  const content = document.createElementNS("http://www.w3.org/2000/svg", "g");
  svg.appendChild(content);
  const edgeLayer = document.createElementNS("http://www.w3.org/2000/svg", "g");
  const nodeLayer = document.createElementNS("http://www.w3.org/2000/svg", "g");
  content.append(edgeLayer, nodeLayer);

  const simulate = (list) => {
    const ids = new Set(list.map((node) => node.id));
    const simEdges = edges.filter((edge) => ids.has(edge.source) && ids.has(edge.target));
    positions = new Map();
    list.forEach((node, index) => {
      const angle = (index / Math.max(1, list.length)) * Math.PI * 2;
      positions.set(node.id, {
        x: width / 2 + Math.cos(angle) * Math.min(width, height) * 0.3,
        y: height / 2 + Math.sin(angle) * Math.min(width, height) * 0.3,
        vx: 0,
        vy: 0,
      });
    });
    for (let tick = 0; tick < 160; tick += 1) {
      const entries = [...positions.entries()];
      for (let i = 0; i < entries.length; i += 1) {
        const [idA, a] = entries[i];
        for (let j = i + 1; j < entries.length; j += 1) {
          const [idB, b] = entries[j];
          let dx = b.x - a.x;
          let dy = b.y - a.y;
          const distance = Math.max(20, Math.hypot(dx, dy));
          const force = Math.min(30, 1400 / (distance * distance));
          dx /= distance;
          dy /= distance;
          a.vx -= dx * force;
          a.vy -= dy * force;
          b.vx += dx * force;
          b.vy += dy * force;
          void idA;
          void idB;
        }
      }
      simEdges.forEach((edge) => {
        const a = positions.get(edge.source);
        const b = positions.get(edge.target);
        if (!a || !b) return;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const distance = Math.max(1, Math.hypot(dx, dy));
        const force = (distance - 95) * 0.005;
        a.vx += (dx / distance) * force;
        a.vy += (dy / distance) * force;
        b.vx -= (dx / distance) * force;
        b.vy -= (dy / distance) * force;
      });
      entries.forEach(([, point]) => {
        point.vx += (width / 2 - point.x) * 0.0015;
        point.vy += (height / 2 - point.y) * 0.0015;
        point.vx *= 0.8;
        point.vy *= 0.8;
        point.x = Math.max(30, Math.min(width - 30, point.x + point.vx));
        point.y = Math.max(30, Math.min(height - 30, point.y + point.vy));
      });
    }
    return simEdges;
  };

  const render = () => {
    const list = visibleNodes();
    if (!list.length) {
      empty.hidden = false;
      content.replaceChildren();
      return;
    }
    empty.hidden = true;
    const simEdges = simulate(list);
    edgeLayer.replaceChildren();
    nodeLayer.replaceChildren();
    const degree = new Map();
    simEdges.forEach((edge) => {
      degree.set(edge.source, (degree.get(edge.source) || 0) + 1);
      degree.set(edge.target, (degree.get(edge.target) || 0) + 1);
    });
    simEdges.forEach((edge) => {
      const a = positions.get(edge.source);
      const b = positions.get(edge.target);
      if (!a || !b) return;
      const line = document.createElementNS("http://www.w3.org/2000/svg", "line");
      line.setAttribute("x1", a.x);
      line.setAttribute("y1", a.y);
      line.setAttribute("x2", b.x);
      line.setAttribute("y2", b.y);
      line.setAttribute("class", "pf-graph-edge");
      edgeLayer.appendChild(line);
    });
    list.forEach((node) => {
      const point = positions.get(node.id);
      const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
      group.setAttribute("class", `pf-graph-node kind-${node.kind}`);
      group.setAttribute("transform", `translate(${point.x} ${point.y})`);
      const radius = Math.min(14, 5 + Math.sqrt((node.links || 1) + (degree.get(node.id) || 0)) * 1.4);
      const circle = document.createElementNS("http://www.w3.org/2000/svg", "circle");
      circle.setAttribute("r", radius);
      group.appendChild(circle);
      const text = document.createElementNS("http://www.w3.org/2000/svg", "text");
      text.setAttribute("x", radius + 4);
      text.setAttribute("y", 3);
      text.textContent = node.title.length > 26 ? `${node.title.slice(0, 25)}…` : node.title;
      group.appendChild(text);
      group.addEventListener("pointerdown", (event) => {
        event.stopPropagation();
        dragged = { node, point, startX: event.clientX, startY: event.clientY, moved: false };
        svg.setPointerCapture(event.pointerId);
      });
      group.addEventListener("click", (event) => {
        if (dragged?.moved) return;
        if (event.ctrlKey || event.metaKey || event.shiftKey) {
          window.open(node.href, "_blank");
        } else {
          window.location.href = node.href;
        }
      });
      nodeLayer.appendChild(group);
    });
    applyTransform();
  };

  svg.addEventListener("pointerdown", (event) => {
    if (event.target.closest(".pf-graph-node")) return;
    pan = { x: event.clientX, y: event.clientY, tx: transform.x, ty: transform.y };
  });
  svg.addEventListener("pointermove", (event) => {
    if (dragged) {
      const dx = (event.clientX - dragged.startX) / transform.scale;
      const dy = (event.clientY - dragged.startY) / transform.scale;
      if (Math.abs(dx) + Math.abs(dy) > 1) dragged.moved = true;
      dragged.point.x += dx;
      dragged.point.y += dy;
      dragged.startX = event.clientX;
      dragged.startY = event.clientY;
      const group = [...svg.querySelectorAll(".pf-graph-node")].find(
        (node) => node.getAttribute("transform") === `translate(${dragged.point.x} ${dragged.point.y})`,
      );
      const all = [...svg.querySelectorAll(".pf-graph-node")];
      void group;
      void all;
      renderWithPositions();
      return;
    }
    if (pan) {
      transform.x = pan.tx + (event.clientX - pan.x);
      transform.y = pan.ty + (event.clientY - pan.y);
      applyTransform();
    }
  });
  svg.addEventListener("pointerup", () => {
    pan = null;
    if (dragged) setTimeout(() => (dragged = null), 0);
  });
  svg.addEventListener("wheel", (event) => {
    event.preventDefault();
    const next = Math.min(4, Math.max(0.25, transform.scale * (event.deltaY < 0 ? 1.1 : 0.9)));
    const rect = svg.getBoundingClientRect();
    const cx = event.clientX - rect.left;
    const cy = event.clientY - rect.top;
    transform.x = cx - ((cx - transform.x) / transform.scale) * next;
    transform.y = cy - ((cy - transform.y) / transform.scale) * next;
    transform.scale = next;
    applyTransform();
  }, { passive: false });

  const renderWithPositions = () => {
    // lightweight redraw of existing node positions while dragging
    nodeLayer.querySelectorAll(".pf-graph-node").forEach((group) => {
      const text = group.querySelector("text")?.textContent || "";
      const node = nodes.find((candidate) => text.startsWith(candidate.title.slice(0, 25)));
      if (!node) return;
      const point = positions.get(node.id);
      if (point) group.setAttribute("transform", `translate(${point.x} ${point.y})`);
    });
    edgeLayer.querySelectorAll("line").forEach((line) => {
      const list = visibleNodes();
      const index = [...edgeLayer.querySelectorAll("line")].indexOf(line);
      const simEdges = edges.filter((edge) => positions.has(edge.source) && positions.has(edge.target));
      const edge = simEdges[index];
      if (!edge) return;
      const a = positions.get(edge.source);
      const b = positions.get(edge.target);
      if (!a || !b) return;
      line.setAttribute("x1", a.x);
      line.setAttribute("y1", a.y);
      line.setAttribute("x2", b.x);
      line.setAttribute("y2", b.y);
    });
  };

  [search, $("[data-graph-journal]"), $("[data-graph-books]"), $("[data-graph-orphans]")].forEach((control) =>
    control?.addEventListener("input", () => {
      filters.journal = $("[data-graph-journal]")?.checked ?? true;
      filters.books = $("[data-graph-books]")?.checked ?? true;
      filters.orphans = $("[data-graph-orphans]")?.checked ?? true;
      render();
    }),
  );
  $("[data-graph-reset]")?.addEventListener("click", () => {
    transform = { x: 0, y: 0, scale: 1 };
    render();
  });
  window.addEventListener("resize", debounce(render, 250));
  render();
}

function setupOthers() {
  $$("[data-copy]").forEach((button) =>
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(button.dataset.copy);
        toast("Copied.");
      } catch {
        toast("Couldn't copy.", { error: true });
      }
    }),
  );
  $$("input[type=file][data-autosubmit]").forEach((input) =>
    input.addEventListener("change", () => input.form?.requestSubmit()),
  );
  $$("[data-auto-resize]").forEach((textarea) => {
    const resize = () => {
      textarea.style.height = "auto";
      textarea.style.height = `${textarea.scrollHeight}px`;
    };
    textarea.addEventListener("input", resize);
    resize();
  });
  $$("[data-select-title]").forEach((input) => {
    setTimeout(() => {
      input.focus();
      input.select();
    }, 80);
  });
}

document.addEventListener("DOMContentLoaded", () => {
  setupTheme();
  setupClock();
  setupOverlays();
  setupQuickAdd();
  setupPalettes();
  setupKeyboard();
  setupTabs();
  setupTaskEditor();
  setupContextMenuKeys();
  setupBoardDrag();
  setupNotesUX();
  setupShellToggles();
  setupPasswordToggles();
  setupConfirms();
  setupPreviews();
  setupTimers();
  setupInboxKeys();
  setupWhiteboards();
  setupGraph();
  setupOthers();
  renderMath();
  window.prefillToast = toast;
  window.prefillSaveState = setSaveState;
  window.prefillRefreshTab = refreshTabTitle;
  window.prefillRenderMath = renderMath;
  window.prefillBoardSvg = boardSvg;
});
