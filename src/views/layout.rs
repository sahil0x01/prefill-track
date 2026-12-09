use topcoat::{
    Result,
    context::Cx,
    router::{Slot, layout},
    view::{View, component, view},
};

use crate::{views::common::trusted, views::shell};

pub(crate) fn document_head(title: &str, with_editor: bool) -> topcoat::view::Unescaped<String> {
    let editor_script = if with_editor {
        r#"<script src="/dist/editor.js" defer></script>"#
    } else {
        ""
    };
    trusted(format!(
        r##"<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark light">
<meta name="theme-color" content="#000000" data-theme-color="true">
<meta name="description" content="prefill — a private personal workspace for tasks, habits, notes and journaling.">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<script>(function(){{try{{var t=localStorage.getItem("prefill.theme");if(t==="light"){{document.documentElement.dataset.theme="light";}}}}catch(e){{}}}})();</script>
<link rel="stylesheet" href="/app.css">
<link rel="stylesheet" href="/katex/katex.min.css">
<script src="/dist/app.js" defer></script>
{editor_script}
<title>{title} — prefill</title>"##,
        title = html_escape::encode_text(title)
    ))
}

#[layout("/(auth)")]
pub async fn auth_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let title = match shell::path(cx) {
        "/signup" => "Create account",
        "/forgot-password" => "Reset password",
        "/reset-password" => "Set a new password",
        _ => "Sign in",
    };
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                (document_head(&format!("prefill / {title}"), false))
            </head>
            <body class="pf-auth" data-page-title=(title)>
                <div class="pf-auth-top">
                    <span>"prefill / "</span>
                    <span class="muted">(title)</span>
                    <span class="right tiny muted">"v1.4.0"</span>
                </div>
                <main class="pf-auth-main" id="main">
                    <div class="pf-auth-brand">
                        <span class="mark">"p_"</span>
                        <span class="name">"prefill"</span>
                        <span class="version">"PERSONAL WORKSPACE"</span>
                    </div>
                    (slot)
                    <div class="pf-auth-foot">
                        <span>"one account · one private workspace"</span>
                        <span>"journal encrypted at rest"</span>
                    </div>
                </main>
            </body>
        </html>
    })
}

#[component]
pub(crate) async fn quick_add_modal(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="pf-overlay" id="pf-quick-add" hidden="true">
            <div class="pf-dialog quick-add" role="dialog" aria-modal="true" aria-labelledby="pf-quick-add-title">
                <div class="pf-dialog-head">
                    <span id="pf-quick-add-title">"QUICK ADD"</span>
                    <button class="pf-dialog-close" type="button" data-close-quick-add="true" aria-label="Close quick add">
                        <span class="icon">"close"</span>
                    </button>
                </div>
                <form method="post" action="/quick-add" data-quick-add-form="true">
                    <div class="pf-quick-targets" role="group" aria-label="Capture as">
                        <button type="button" class="pf-chip active" data-quick-target="task"><span class="icon icon-sm">"check_box"</span>"task"</button>
                        <button type="button" class="pf-chip" data-quick-target="inbox"><span class="icon icon-sm">"inbox"</span>"inbox"</button>
                        <button type="button" class="pf-chip" data-quick-target="note"><span class="icon icon-sm">"description"</span>"note"</button>
                        <button type="button" class="pf-chip" data-quick-target="idea"><span class="icon icon-sm">"lightbulb"</span>"idea"</button>
                        <button type="button" class="pf-chip" data-quick-target="journal"><span class="icon icon-sm">"menu_book"</span>"journal"</button>
                        <button type="button" class="pf-chip" data-quick-target="done"><span class="icon icon-sm">"done_all"</span>"win"</button>
                        <button type="button" class="pf-chip" data-quick-target="read"><span class="icon icon-sm">"book_2"</span>"reading"</button>
                    </div>
                    <input type="hidden" name="target" value="task" data-quick-target-input="true">
                    <div class="pf-quick-input">
                        <input
                            name="text"
                            id="pf-quick-input"
                            placeholder="Add a task for today…  #Build  @research  p1  [[note]]"
                            autocomplete="off"
                            maxlength="2000"
                            required="true"
                            aria-label="Quick add text"
                        >
                    </div>
                    <div class="pf-quick-parsed" id="pf-quick-parsed" aria-live="polite"></div>
                    <div class="pf-quick-prefixes">
                        <span class="muted">"prefixes:"</span>
                        <span class="pf-code">"idea:"</span>
                        <span class="pf-code">"done:"</span>
                        <span class="pf-code">"read 25 pages"</span>
                        <span class="pf-code">"note:"</span>
                        <span class="pf-code">"journal:"</span>
                        <span class="pf-code">"#Area"</span>
                        <span class="pf-code">"@label"</span>
                        <span class="pf-code">"p1–p4"</span>
                    </div>
                    <div class="pf-dialog-foot">
                        <span>"Enter to capture · Esc to close · use prefixes to route"</span>
                        <button class="pf-btn primary sm" type="submit">"Capture"</button>
                    </div>
                </form>
            </div>
        </div>
    })
}

#[component]
pub(crate) async fn command_palette(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="pf-overlay" id="pf-commands" hidden="true">
            <div class="pf-dialog palette" role="dialog" aria-modal="true" aria-labelledby="pf-commands-title">
                <div class="pf-palette-input">
                    <span id="pf-commands-title" class="sr-only">"Command palette"</span>
                    <input type="text" placeholder="Type a command…" data-palette-filter="commands" autocomplete="off" aria-label="Commands">
                    <span class="pf-kbd">"esc"</span>
                </div>
                <div class="pf-palette-list" data-palette-list="commands">
                    <div class="pf-palette-group">"Go"</div>
                    <a class="pf-palette-item" href="/home" data-palette-item="commands" data-label="Go to Home">
                        <span class="icon icon-sm">"home"</span><span>"Go to Home"</span>
                    </a>
                    <a class="pf-palette-item" href="/" data-palette-item="commands" data-label="Go to Today">
                        <span class="icon icon-sm">"today"</span><span>"Tasks · Today"</span><span class="shortcut pf-kbd">"g t"</span>
                    </a>
                    <a class="pf-palette-item" href="/inbox" data-palette-item="commands" data-label="Open Inbox">
                        <span class="icon icon-sm">"inbox"</span><span>"Open Inbox"</span><span class="shortcut pf-kbd">"g i"</span>
                    </a>
                    <a class="pf-palette-item" href="/notes" data-palette-item="commands" data-label="Open Notes">
                        <span class="icon icon-sm">"description"</span><span>"Open Notes"</span>
                    </a>
                    <a class="pf-palette-item" href="/journal" data-palette-item="commands" data-label="Open Journal">
                        <span class="icon icon-sm">"menu_book"</span><span>"Open Journal"</span>
                    </a>
                    <div class="pf-palette-group">"Create"</div>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="Add task" data-action="new-task">
                        <span class="icon icon-sm">"add"</span><span>"Add task or subtask"</span><span class="shortcut pf-kbd">"a"</span>
                    </button>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="Quick capture" data-action="quick-add">
                        <span class="icon icon-sm">"bolt"</span><span>"Quick capture"</span><span class="shortcut pf-kbd">"q"</span>
                    </button>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="New note" data-action="new-note">
                        <span class="icon icon-sm">"description"</span><span>"New note"</span>
                    </button>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="New whiteboard" data-action="new-board">
                        <span class="icon icon-sm">"dashboard"</span><span>"New whiteboard"</span>
                    </button>
                    <a class="pf-palette-item" href="/journal/today" data-palette-item="commands" data-label="Write today's journal entry">
                        <span class="icon icon-sm">"edit"</span><span>"Write today's journal entry"</span>
                    </a>
                    <a class="pf-palette-item" href="/projects?new=1" data-palette-item="commands" data-label="New project">
                        <span class="icon icon-sm">"folder_open"</span><span>"New project"</span>
                    </a>
                    <a class="pf-palette-item" href="/habits?new=1" data-palette-item="commands" data-label="New habit">
                        <span class="icon icon-sm">"check_box"</span><span>"New habit"</span>
                    </a>
                    <a class="pf-palette-item" href="/library?new=1" data-palette-item="commands" data-label="Add book">
                        <span class="icon icon-sm">"book_2"</span><span>"Add a book"</span>
                    </a>
                    <a class="pf-palette-item" href="/ideas?new=1" data-palette-item="commands" data-label="New idea">
                        <span class="icon icon-sm">"lightbulb"</span><span>"Capture an idea"</span>
                    </a>
                    <div class="pf-palette-group">"Workspace"</div>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="Search" data-action="search">
                        <span class="icon icon-sm">"search"</span><span>"Search everything"</span><span class="shortcut pf-kbd">"⌘K"</span>
                    </button>
                    <a class="pf-palette-item" href="/graph" data-palette-item="commands" data-label="Graph view">
                        <span class="icon icon-sm">"hub"</span><span>"Open graph view"</span>
                    </a>
                    <a class="pf-palette-item" href="/settings" data-palette-item="commands" data-label="Settings">
                        <span class="icon icon-sm">"settings"</span><span>"Settings"</span>
                    </a>
                    <a class="pf-palette-item" href="/settings#hotkeys" data-palette-item="commands" data-label="Keyboard shortcuts">
                        <span class="icon icon-sm">"keyboard"</span><span>"Keyboard shortcuts"</span>
                    </a>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="Toggle sidebar" data-action="toggle-sidebar">
                        <span class="icon icon-sm">"left_panel_close"</span><span>"Toggle sidebar"</span><span class="shortcut pf-kbd">"["</span>
                    </button>
                    <button class="pf-palette-item" type="button" data-palette-item="commands" data-label="Sign out" data-action="signout">
                        <span class="icon icon-sm">"logout"</span><span>"Sign out"</span>
                    </button>
                    <div class="pf-palette-empty" data-palette-empty="commands" hidden="true">"No commands match."</div>
                </div>
                <div class="pf-dialog-foot">
                    <span><span class="pf-kbd">"↑"</span> <span class="pf-kbd">"↓"</span> " navigate · " <span class="pf-kbd">"↵"</span> " run"</span>
                    <span class="muted">"Esc to close"</span>
                </div>
            </div>
        </div>
    })
}

#[component]
pub(crate) async fn search_palette(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="pf-overlay" id="pf-search-palette" hidden="true">
            <div class="pf-dialog palette" role="dialog" aria-modal="true" aria-labelledby="pf-search-title">
                <div class="pf-palette-input">
                    <span id="pf-search-title" class="sr-only">"Search"</span>
                    <input type="text" placeholder="Search notes, tasks, books, journal…" data-palette-filter="search" autocomplete="off" aria-label="Search everything">
                    <span class="pf-kbd">"⌘K"</span>
                </div>
                <div class="pf-palette-list" data-palette-list="search" id="pf-search-results">
                    <div class="pf-palette-empty">"Type to search your workspace."</div>
                </div>
                <div class="pf-dialog-foot">
                    <a href="/search" data-open-full-search="true">"Search all results"</a>
                    <span class="muted">"Enter opens · Esc closes"</span>
                </div>
            </div>
        </div>
    })
}

#[component]
pub(crate) async fn switcher_palette(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="pf-overlay" id="pf-switcher" hidden="true">
            <div class="pf-dialog palette" role="dialog" aria-modal="true" aria-labelledby="pf-switcher-title">
                <div class="pf-palette-input">
                    <span id="pf-switcher-title" class="sr-only">"Quick switcher"</span>
                    <input type="text" placeholder="Jump to a note, project, book or journal…" data-palette-filter="switcher" autocomplete="off" aria-label="Quick switcher">
                    <span class="pf-kbd">"⌘O"</span>
                </div>
                <div class="pf-palette-list" data-palette-list="switcher" id="pf-switcher-results">
                    <div class="pf-palette-empty">"Start typing to jump."</div>
                </div>
                <div class="pf-dialog-foot">
                    <span>"Opens in this workspace"</span>
                    <span class="muted">"Esc to close"</span>
                </div>
            </div>
        </div>
    })
}
