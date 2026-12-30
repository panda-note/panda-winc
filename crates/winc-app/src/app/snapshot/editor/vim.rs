//! Vim 模式的界面测试：开关、模式与光标形状、状态栏、各模式下是否接受文字输入、撤销分组，
//! 以及与鼠标、应用命令、标签切换的配合。

use winc_config::{VimMapMode, VimMapping};
use winc_editor::Command;
use winc_vim::{Code, Mode, Named, notation};
use winit::keyboard::{Key, NamedKey};

use super::*;
use crate::app::Focus;
use crate::app::vim::CaretShape;

mod commands;
mod diff;

/// 创建打开了内容为 `text` 的文件、并已开启 Vim 模式的界面；返回界面与样本目录。
fn vim_app(name: &str, text: &str) -> (App, PathBuf) {
    let dir = sample_folder(name);
    let path = dir.join("vim.txt");
    std::fs::write(&path, text).unwrap();
    let mut app = app_with(&path, false);
    // 直接改配置：经设置开关会开始一段动画，之后各帧的像素随时间变化。
    app.config.vim_enabled = Some(true);
    app.vim_apply_config();
    paint(&mut app);
    (app, dir)
}

/// 依次输入按键记法 `keys`；Vim 层不处理的按键按编辑区原有的方式输入文字。
fn keys(app: &mut App, keys: &str) {
    for key in notation::parse(keys) {
        if app.vim_press(key) {
            continue;
        }
        match key.code() {
            Code::Char(c) if key.as_char().is_some() => app.run(Command::Insert(c.to_string())),
            Code::Named(Named::Enter) => app.run(Command::Newline),
            Code::Named(Named::Backspace) => app.run(Command::Backspace { word: false }),
            _ => {}
        }
    }
}

/// 返回当前文档主选区的端点。
fn head(app: &App) -> usize {
    app.editor.active().unwrap().selection.head
}

#[test]
fn a_change_and_its_typed_text_undo_together_and_repeat() {
    let (mut app, dir) = vim_app("vim-undo", "one two three\nfour\n");
    keys(&mut app, "cwab cd<Esc>");
    assert_eq!(text(&app), "ab cd two three\nfour\n");
    assert_eq!((app.vim_mode(), head(&app)), (Some(Mode::Normal), 4));
    // 点重复重放命令与键入的文字。
    keys(&mut app, "ww.");
    assert_eq!(text(&app), "ab cd two ab cd\nfour\n");
    // 每次修改连同键入的文字是一个撤销单元。
    keys(&mut app, "u");
    assert_eq!(text(&app), "ab cd two three\nfour\n");
    keys(&mut app, "u");
    assert_eq!(
        (text(&app).as_str(), head(&app)),
        ("one two three\nfour\n", 0)
    );
    keys(&mut app, "<C-r>");
    assert_eq!(text(&app), "ab cd two three\nfour\n");

    // 新开的行沿用所在行的缩进；带次数时重复输入，整体是一个撤销单元。
    keys(&mut app, "uI    <Esc>");
    keys(&mut app, "2ox<Esc>");
    assert_eq!(text(&app), "    one two three\n    x\n    x\nfour\n");
    keys(&mut app, "jOy<Esc>");
    assert_eq!(text(&app), "    one two three\n    x\n    x\ny\nfour\n");
    keys(&mut app, "uu");
    assert_eq!(text(&app), "    one two three\nfour\n");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 在插入模式下用 `jk` 退出。
fn mapped_app(name: &str) -> (App, PathBuf) {
    let (mut app, dir) = vim_app(name, "one\n");
    app.config.vim_keys = vec![VimMapping {
        mode: VimMapMode::Insert,
        keys: "jk".into(),
        to: "<Esc>".into(),
    }];
    app.vim_apply_config();
    (app, dir)
}

#[test]
fn insert_mapping_keeps_the_file_clean_and_preserves_redo() {
    let (mut app, dir) = mapped_app("vim-insert-mapping-clean");
    keys(&mut app, "iX<Esc>u");
    keys(&mut app, "ijk");
    assert_eq!(
        (text(&app).as_str(), app.vim_mode()),
        ("one\n", Some(Mode::Normal))
    );
    assert!(!app.editor.active().unwrap().is_dirty());

    keys(&mut app, "<C-r>");
    assert_eq!(text(&app), "Xone\n");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pending_insert_is_saved_before_the_selection_changes() {
    let (mut app, dir) = mapped_app("vim-insert-before-save");
    keys(&mut app, "ij");
    app.save_active();
    app.wait_for_saves();
    assert_eq!(
        std::fs::read_to_string(dir.join("vim.txt")).unwrap(),
        "jone\n"
    );

    // 再输入一个前缀后全选，超时不能用它替换刚选中的正文。
    keys(&mut app, "j");
    assert!(app.run_action(winc_keymap::Action::SelectAll));
    let _ = app.vim_tick(std::time::Instant::now() + std::time::Duration::from_secs(2));
    assert_eq!(text(&app), "jjone\n");
    let doc = app.editor.active().unwrap();
    assert_eq!(doc.selection, Selection::new(0, doc.text().end_pos()));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switching_tabs_returns_to_normal_mode_and_ends_the_insert() {
    let (mut app, dir) = vim_app("vim-tabs", "first\n");
    let first = dir.join("vim.txt");
    let second = dir.join("a.txt");
    keys(&mut app, "ix");
    assert_eq!(app.vim_mode(), Some(Mode::Insert));

    app.open_path(&second);
    paint(&mut app);
    assert_eq!(app.vim_mode(), Some(Mode::Normal));
    assert!(!app.takes_text());

    // 原文档的插入已经结束：回去之后的两次修改各是一个撤销单元。
    app.open_path(&first);
    paint(&mut app);
    assert_eq!(text(&app), "xfirst\n");
    keys(&mut app, "$xx");
    assert_eq!(text(&app), "xfir\n");
    keys(&mut app, "u");
    assert_eq!(text(&app), "xfirs\n");
    keys(&mut app, "uu");
    assert_eq!(text(&app), "first\n");

    // 关闭 Vim 模式时同样结束进行中的插入。
    keys(&mut app, "iy");
    app.settings_toggle(Setting::VimMode);
    assert!(app.vim.is_none() && app.takes_text());
    app.run(Command::Insert("z".into()));
    app.run(Command::Undo);
    assert_eq!(text(&app), "yfirst\n");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 插入模式下无论是待查补全（120 ms 防抖未弹出）还是已弹出的补全列表，首次按 `Esc` 都必须同时取消补全并退出插入模式。
#[test]
fn escape_cancels_pending_and_visible_completion_without_staying_in_insert() {
    let dir = sample_folder("vim-escape-completion");
    let file = dir.join("example.ts");
    std::fs::write(&file, "").unwrap();
    std::fs::create_dir_all(dir.join("snippets")).unwrap();
    std::fs::write(
        dir.join("snippets/typescript.json"),
        r#"{ "Log": { "prefix": "clg", "body": "console.log($1);$0" } }"#,
    )
    .unwrap();
    let mut app = app_with(&file, false);
    app.store.config_path = Some(dir.join("config.json"));
    app.config.plugins_enabled = Some(true);
    app.receive_plugins(None);
    app.config.vim_enabled = Some(true);
    app.vim_apply_config();

    // 1. 待查/尚未绘制卡片的补全：`dismiss_editor_completion_on_escape` 取消补全且不吞掉 Esc。
    keys(&mut app, "iclg");
    assert_eq!(app.vim_mode(), Some(Mode::Insert));
    app.show_lsp_completion();
    assert!(!app.dismiss_editor_completion_on_escape());
    assert!(!app.escape_lsp_completion());
    keys(&mut app, "<Esc>");
    assert_eq!(app.vim_mode(), Some(Mode::Normal));

    // 2. 已弹出的补全列表：`suggest_key(Esc)` 关掉列表并立即退回普通模式。
    keys(&mut app, "a");
    assert_eq!(app.vim_mode(), Some(Mode::Insert));
    app.show_lsp_completion();
    paint(&mut app);
    if cfg!(feature = "panda") {
        // 笔记版不加载 TypeScript 插件和补全，Esc 应继续交给 Vim。
        assert!(!app.plugins_enabled() && !app.lsp_enabled());
        assert!(app.hits.suggest_card.is_none());
        assert!(!app.suggest_key(&Key::Named(NamedKey::Escape)));
        keys(&mut app, "<Esc>");
    } else {
        assert!(app.suggest_key(&Key::Named(NamedKey::Escape)));
    }
    assert_eq!(app.vim_mode(), Some(Mode::Normal));

    // 3. 通过 `Ctrl+[` 退出插入模式时同样清理已挂起的补全状态。
    keys(&mut app, "a");
    app.show_lsp_completion();
    keys(&mut app, "<C-[>");
    assert_eq!(app.vim_mode(), Some(Mode::Normal));
    assert!(!app.escape_lsp_completion());

    let _ = delete_for_test(&dir);
}

/// 在命令行的输入条中输入 `line` 并回车。
fn ex(app: &mut App, line: &str) {
    keys(app, ":");
    app.edit_field(|field| field.insert(line));
    app.submit_prompt();
}

#[test]
fn switching_buffers_does_not_undo_a_multiline_substitution_in_the_old_tab() {
    let mut editor = Editor::default();
    editor.open_untitled_with("other", "other\n");
    let old = editor.open_untitled_with("draft", "a\r\nbc\r\n");
    let mut app = App::for_test(editor, Config::default());
    app.focus = Focus::Editor;
    app.config.vim_enabled = Some(true);
    app.vim_apply_config();
    ex(&mut app, r"s/a\nb/X/");
    assert_eq!(text(&app), "Xc\r\n");
    ex(&mut app, "bn | u");
    assert_eq!(text(&app), "other\n");
    assert_eq!(app.editor.documents[old].text().rope().unwrap(), "Xc\r\n");
}

#[test]
fn visual_line_keeps_fold_at_eof_closed() {
    let dir = sample_folder("vim-fold-eof");
    let path = dir.join("fold.py");
    std::fs::write(&path, "# first\ndef main():\n    a = 1\n    return a").unwrap();
    let mut app = app_with(&path, false);
    app.config.vim_enabled = Some(true);
    app.vim_apply_config();
    paint(&mut app);
    assert!(app.editor.active_mut().unwrap().toggle_fold_at(1, 4));
    assert_eq!(app.editor.active().unwrap().folded(), [(1, 3)]);
    keys(&mut app, "Vj");
    let doc = app.editor.active().unwrap();
    assert_eq!(doc.folded(), [(1, 3)]);
    assert_eq!(doc.selection, Selection::new(0, doc.text().end_pos()));
    assert_eq!(app.vim_caret().unwrap().0, doc.text().line_start(1));
    keys(&mut app, "zo");
    assert!(app.editor.active().unwrap().folded().is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn vim_sync_tolerates_a_missing_active_tab_and_recovers_on_navigation() {
    let (mut app, dir) = vim_app("vim-missing-active", "one\ntwo\n");
    app.editor.active = Some(app.editor.documents.len());
    app.vim_sync();
    assert_eq!(app.vim_mode(), None);
    app.open_path(&dir.join("a.txt"));
    app.vim_sync();
    assert_eq!(app.vim_mode(), Some(Mode::Normal));
    assert_eq!(
        app.editor.active().unwrap().path.as_ref(),
        Some(&dir.join("a.txt"))
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn panda_leader_respects_ime_and_vim() {
    let (mut app, dir) = vim_app("panda-leader", "中文 text");
    app.panda = Some(Default::default());
    assert!(app.panda_key(" ", true, false));
    paint(&mut app);
    assert!(app.panda.as_ref().unwrap().leader);
    assert!(app.panda_key("escape", false, false));
    assert!(!app.panda.as_ref().unwrap().leader);
    app.ime.preedit = "zhong".into();
    assert!(!app.panda_key(" ", true, false));
    app.ime.preedit.clear();
    keys(&mut app, "i");
    assert!(!app.panda_key(" ", true, false));
    assert_eq!(text(&app), "中文 text");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panda_markdown_lint_navigation(){
    use std::time::{Instant,Duration};
    let dir=tempfile::tempdir().unwrap();
    let root=dir.path();
    std::fs::create_dir_all(root.join("Notes")).unwrap();
    let path=root.join("Notes/check.md");
    std::fs::write(&path,"# 标题\n\n### 跳级\n中文🙂 [链接]()").unwrap();
    std::fs::write(root.join("index.tsv"),"N\tcheck.md\t\tLint test\t\t0\t\n").unwrap();
    let mut app=app_with(&path,false);
    app.panda=crate::app::panda::Library::from_home(root.into());
    app.apply_theme(winc_config::ThemeChoice::Light);
    app.relayout();
    paint(&mut app);
    let now=Instant::now();
    assert!(app.panda_lint_tick(now).is_some());
    assert_eq!(app.panda_lint_count(),0);
    for _ in 0..100{
        if app.panda_lint_tick(now+Duration::from_secs(1)).is_none(){break;}
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.panda_lint_count(),2);
    assert_eq!(app.editor.active().unwrap().diagnostics(0..10).count(),2);
    assert!(!app.editor.active().unwrap().is_dirty());
    app.panda_action("l");
    assert!(app.search_dialog.open);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some(){shoot(&mut app,"panda-lint");}
    app.panda_find_key(&Key::Named(NamedKey::Enter));
    assert_eq!(app.editor.active().unwrap().selection.anchor,"# 标题\n\n".chars().count());
    app.run(Command::Insert("x".into()));
    app.panda_lint_tick(Instant::now());
    assert_eq!(app.panda_lint_count(),0);
    assert!(!app.editor.active().unwrap().has_diagnostics());
}

fn finish_new_note(app: &mut App) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.panda.as_ref().unwrap().creating_note() {
        assert!(std::time::Instant::now() < until);
        app.poll_saves();
        app.panda_tick(std::time::Instant::now());
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn panda_new_note_recovers_from_disk_error_and_saves_previous_body() {
    use crate::app::panda::Library;
    let home = tempfile::tempdir().unwrap();
    let notes = home.path().join("Notes");
    let path = notes.join("previous.md");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(&path, "body").unwrap();
    std::fs::write(home.path().join("index.tsv"), "B\tinbox\t\tInbox\n").unwrap();
    let mut app = app_with(&path, false);
    app.panda = Library::from_home(home.path().into());
    paint(&mut app);
    let local = notes.join("Local");
    if local.is_dir() {
        std::fs::remove_dir(&local).unwrap();
    }
    std::fs::write(&local, "not a directory").unwrap();
    app.panda_action("n");
    finish_new_note(&mut app);
    assert_eq!(app.editor.active().unwrap().path.as_ref(), Some(&path));
    assert!(app.panda.as_ref().unwrap().notes.is_empty());
    std::fs::remove_file(&local).unwrap();
    std::fs::create_dir(&local).unwrap();
    app.run(Command::Insert("new ".into()));
    assert!(app.editor.active().unwrap().is_dirty());
    app.panda_action("n");
    app.panda_action("n");
    finish_new_note(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new body");
    assert_eq!(app.panda.as_ref().unwrap().notes.len(), 1);
    assert_ne!(app.editor.active().unwrap().path.as_ref(), Some(&path));
}

#[test]
fn panda_new_note_starts_in_body_and_keeps_title() {
    use crate::app::panda::Library;
    use winit::event::Ime;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = home.join("Notes/previous.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "旧正文").unwrap();
    std::fs::write(home.join("index.tsv"), concat!(
        "B\tinbox\t\tInbox\nB\twork\t\tWork\n",
        "N\tprevious.md\twork\t旧笔记\t旧正文\t0\t12-29 08:20\n"
    )).unwrap();
    let mut app = app_with(&path, false);
    app.panda = Library::from_home(home.into());
    app.panda.as_mut().unwrap().selected = "work".into();
    app.config.light_theme = Some("panda-bamboo".into());
    app.apply_theme(winc_config::ThemeChoice::Light);
    app.panels.sidebar.visible = true;
    app.panels.sidebar.width = 448.;
    app.config.vim_enabled = Some(true);
    app.vim_apply_config();
    app.apply_preview_state();
    app.choose_preview_mode(winc_editor::PreviewMode::Source);
    assert_eq!(app.display_mode(), Some(winc_editor::PreviewMode::Source));
    assert_eq!(
        app.editor.preview_defaults[winc_editor::PreviewKind::Markdown as usize],
        winc_editor::PreviewMode::Preview
    );
    paint(&mut app);
    assert!(app.panda_key(" ", true, false));
    assert!(app.panda_key("n", false, false));
    assert!(app.panda.as_ref().unwrap().creating_note());
    shoot_if_asked(&mut app, "panda-creating");
    app.panda_action("n");
    finish_new_note(&mut app);
    assert_eq!(app.panda.as_ref().unwrap().notes.len(), 2);
    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.vim_mode(), Some(Mode::Insert));
    assert_eq!(app.display_mode(), Some(winc_editor::PreviewMode::Preview));
    let draft = app.editor.active().unwrap().path.clone().unwrap();
    assert_eq!(app.panda.as_ref().unwrap().notes[0].title, "Untitled");
    assert_eq!(app.panda.as_ref().unwrap().notes[0].book, "work");
    assert_eq!(std::fs::read_to_string(draft.with_extension("intent")).unwrap(), "work");
    shoot_if_asked(&mut app, "panda-new-note");
    assert!(app.live_caret_shown());
    assert!(app.ime.cursor.is_some(), "empty note should show an insertion point");
    app.on_ime(Ime::Commit("直接写正文".into()));
    paint(&mut app);
    shoot_if_asked(&mut app, "panda-note-spacing");
    assert_eq!(app.vim_mode(), Some(Mode::Insert));
    assert!(app.panda_edit_title());
    paint(&mut app);
    let field = app.bars.goto_input.as_ref().unwrap();
    assert_eq!(field.view.measured.as_ref().unwrap().1, app.fonts.ui + 3.);
    assert_eq!(field.view.area.x, app.panda_title_rect().x + 7.);
    app.on_ime(Ime::Commit("新标题".into()));
    app.submit_prompt();
    app.panda_note(Some(path.clone()));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "旧正文");
    assert_eq!(std::fs::read_to_string(draft).unwrap(), "直接写正文");
    assert_eq!(Library::from_home(home.into()).unwrap().notes[0].title, "新标题");
    app.panels.sidebar.visible = true;
    app.panels.sidebar.width = 448.;
    paint(&mut app);
    let (button, wide) = crate::app::panda::new_item_button(&app.layout);
    assert!(wide);
    click(&mut app, (button.x + 10., button.y + 10.));
    click(&mut app, (button.x + 10., button.y + 10.));
    finish_new_note(&mut app);
    assert_eq!(app.panda.as_ref().unwrap().notes.len(), 3);
    assert_eq!(app.vim_mode(), Some(Mode::Insert));
    assert_eq!(app.panda.as_ref().unwrap().notes[0].title, "Untitled");
}

#[test]
fn panda_offline_workspace() {
    use crate::app::panda::{Library, search_rect, split};
    let dir = tempfile::tempdir().unwrap();
    // TEMP may contain an 8.3 alias (RUNNER~1). Use the same long paths as the editor.
    let root = winc_config::files::canonicalize(dir.path()).unwrap();
    let root = root.as_path();
    let notes = root.join("Notes");
    let tasks = root.join("Tasks");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::create_dir_all(&tasks).unwrap();
    let path = notes.join("test.md");
    std::fs::write(&path, "记录今天的想法。\n\n- 整理笔记\n- 散步").unwrap();
    std::fs::write(tasks.join("abc.md"), "整理笔记\n\n第一稿").unwrap();
    std::fs::write(
        root.join("index.tsv"),
        concat!(
            "B\tinbox\t\tInbox\nB\tjournal\t\tJournal\nB\tyear\tjournal\t2026\nB\twork\t\tWork\n",
            "N\ttest.md\tinbox\t晨间笔记\t记录今天的想法。\t1\t12-29 08:20\n",
            "N\t\twork\t产品讨论\t\t0\t12-28 16:32\nT\tabc\tinbox\t\t0\n"
        ),
    )
    .unwrap();
    let mut app = app_with(&path, false);
    app.panda = Library::from_home(root.into());
    app.config.light_theme = Some("panda-bamboo".into());
    app.config.dark_theme = Some("panda-bamboo-dark".into());
    app.apply_theme(winc_config::ThemeChoice::Light);
    assert_eq!(app.palette.editor_bg, cpui_render::Color::hex(0xFCFBF7));
    app.panels.sidebar.visible = true;
    app.panels.sidebar.width = 448.;
    app.window.controls = true;
    app.relayout();
    app.config.vim_enabled = Some(true);
    app.vim_apply_config();
    paint(&mut app);
    let h = app.layout.sidebar_header;
    assert_eq!(h.y, app.layout.top_bar.y);
    assert_eq!(h.bottom(), app.layout.tabs.bottom());
    assert_eq!(h.bottom() + 10., app.layout.editor.y);
    assert!(app.layout.preview.w == 0. || app.layout.preview.x >= app.panda_title_rect().right());
    app.apply_preview_state();
    assert_eq!(
        app.editor.preview_defaults[winc_editor::PreviewKind::Markdown as usize],
        winc_editor::PreviewMode::Preview
    );
    assert!(!app.show_split_button());
    assert_eq!(app.preview_buttons(app.layout.preview)[1].w, 0.);
    std::fs::write(root.join("show-split"), "").unwrap();
    app.panda_tick(std::time::Instant::now()+std::time::Duration::from_secs(1));
    assert!(app.show_split_button());
    std::fs::remove_file(root.join("show-split")).unwrap();
    app.panda_tick(std::time::Instant::now()+std::time::Duration::from_secs(2));
    assert!(!app.show_split_button());
    let global = crate::app::panda::Header::layout(&app.layout);
    assert_eq!(app.layout.sidebar_button.w, 0.);
    assert_eq!(global.menu.x, app.layout.controls_left.right().max(app.layout.window.x) + 10.);
    click(&mut app, (global.menu.x + 12., global.menu.y + 12.));
    assert!(app.popup().is_some());
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-file");
    }
    app.run_menu_command(crate::app::MenuCommand::PageOption(0));
    assert!(app.search_dialog.open);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-commands");
    }
    app.on_ime(winit::event::Ime::Commit("quick capture".into()));
    assert_eq!(app.panda.as_ref().unwrap().search.results.len(), 1);
    app.panda_find_key(&Key::Named(NamedKey::Escape));
    assert!(global.search.bottom() <= h.y && global.menu.right() < global.search.x);
    let mid = h.x + split(h.w);
    let y = h.bottom();
    let cy = h.y + h.h / 2.;
    click(&mut app, (h.x + 44., y + 44.));
    assert_eq!(app.panda.as_ref().unwrap().visible(), vec![0]);
    click(&mut app, (h.x + 44., y + 12.));
    assert_eq!(app.panda.as_ref().unwrap().visible().len(), 2);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-notes");
    }
    use crate::app::MenuCommand;
    use winit::keyboard::{Key, NamedKey};
    std::fs::write(root.join("sync.txt"), "Synced").unwrap();
    app.pointer.mouse = (mid + 42., y + 20.);
    assert!(app.panda_context(false));
    assert!(app.popup().is_some());
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-menu");
    }
    app.run_menu_command(MenuCommand::PageOption(2));
    assert!(app.popup().is_some());
    let tab = Key::Named(NamedKey::Tab);
    app.popup_logical_key(&tab);
    let first = app.popup().unwrap().levels[0].hover.unwrap();
    app.popup_logical_key(&tab);
    assert_ne!(app.popup().unwrap().levels[0].hover, Some(first));
    app.pointer.modifiers = winit::keyboard::ModifiersState::SHIFT;
    app.popup_logical_key(&tab);
    app.pointer.modifiers = winit::keyboard::ModifiersState::empty();
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(first));
    app.popup_logical_key(&Key::Character("2026".into()));
    assert_eq!(app.popup().unwrap().query, "2026");
    app.popup_logical_key(&Key::Named(NamedKey::Enter));
    assert!(app.popup().is_none());
    assert_eq!(app.panda.as_ref().unwrap().notes[0].book, "year");
    let pending = std::fs::read_dir(root.join("Actions"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        std::fs::read_to_string(pending).unwrap(),
        "move\tNotes/test.md\tyear"
    );
    app.panda_action("m");
    app.run_menu_command(MenuCommand::PageOption(0));
    let field = app.bars.goto_input.as_mut().unwrap();
    field.set_text("新标题");
    app.submit_prompt();
    assert_eq!(app.panda.as_ref().unwrap().notes[0].title, "新标题");
    app.apply_theme(winc_config::ThemeChoice::Dark);
    assert_eq!(app.palette.editor_bg, cpui_render::Color::hex(0x171E1C));
    assert_eq!(app.palette.accent, cpui_render::Color::hex(0x91CEAC));
    click(&mut app, (mid - 40., cy));
    assert!(app.panda.as_ref().unwrap().todos);
    // The title is the first line of the task file. Pump the same completion
    // events as the window before clicking it, even on a slow CI runner.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.editor.active().is_some_and(|doc| doc.is_pending()) {
        assert!(std::time::Instant::now() < deadline, "task file did not finish loading");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_loads();
    }
    assert_eq!(app.editor.active().unwrap().path.as_ref(), Some(&tasks.join("abc.md")));
    paint(&mut app);
    let title = app.panda_title_rect();
    click(&mut app, (title.x + 20., title.y + 12.));
    assert!(app.panda_title_active());
    app.on_ime(winit::event::Ime::Commit("新任务".into()));
    app.submit_prompt();
    assert_eq!(
        app.editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string(),
        "新任务\n\n第一稿"
    );
    app.pointer.mouse = (mid + 70., y + 20.);
    assert!(app.panda_context(false));
    app.run_menu_command(MenuCommand::PageOption(3));
    app.popup_logical_key(&Key::Character("新标题".into()));
    app.popup_logical_key(&Key::Named(NamedKey::Enter));
    assert_eq!(app.panda.as_ref().unwrap().tasks[0].link, "Notes/test.md");
    click(&mut app, (mid + 22., y + 22.));
    assert!(Library::from_home(root.into()).unwrap().tasks[0].done);
    click(&mut app, (h.right() - 20., cy));
    assert!(app.todo_open());
    assert_eq!(app.panda.as_ref().unwrap().composer.as_ref().unwrap().active,0);
    app.todo_key(&Key::Named(NamedKey::Escape),false);
    assert_eq!(Library::from_home(root.into()).unwrap().tasks.len(),1);
    app.panda_action("a");
    app.todo_key(&Key::Named(NamedKey::Enter),true);
    assert!(app.todo_open());
    app.on_ime(Ime::Commit("整理资料".into()));
    app.todo_key(&Key::Named(NamedKey::Tab),false);
    app.on_ime(Ime::Commit("准备第二稿".into()));
    app.todo_key(&Key::Named(NamedKey::Enter),false);
    app.on_ime(Ime::Commit("明天提交".into()));
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some(){shoot(&mut app,"panda-new-todo");}
    app.todo_key(&Key::Named(NamedKey::Enter),true);
    assert!(!app.todo_open());
    let task_path=app.editor.active().unwrap().path.clone().unwrap();
    assert_eq!(std::fs::read_to_string(&task_path).unwrap(),"整理资料\n\n准备第二稿\n明天提交");
    assert_eq!(Library::from_home(root.into()).unwrap().tasks.len(), 2);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        app.panda.as_mut().unwrap().leader = true;
        shoot(&mut app, "panda-todos");
    }
    let search = search_rect(&app.layout);
    click(&mut app, (search.x + 15., search.y + 8.));
    assert!(app.search_dialog.open);
    use winit::event::Ime;
    assert_eq!(app.focus, Focus::SearchDialog);
    for _ in 0..100 {
        app.panda_tick(std::time::Instant::now());
        if app.panda.as_ref().unwrap().search.loading.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.search_dialog.query.set_text("整理");
    app.panda_filter();
    assert_eq!(app.panda.as_ref().unwrap().search.results.len(),2);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some(){shoot(&mut app,"panda-global");}
    app.search_dialog.query.set_text("第一稿");
    app.panda_filter();
    assert_eq!(app.panda.as_ref().unwrap().search.results.len(),1);
    app.panda_find_key(&Key::Named(NamedKey::Enter));
    assert!(app.panda.as_ref().unwrap().todos);
    assert_eq!(app.editor.active().unwrap().path.as_ref(),Some(&tasks.join("abc.md")));
    app.panda_action("/");
    for _ in 0..100 {
        app.panda_tick(std::time::Instant::now());
        if app.panda.as_ref().unwrap().search.loading.is_none(){break;}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.on_ime(Ime::Commit("散步".into()));
    assert_eq!(app.search_dialog.query.text(), "散步");
    paint(&mut app);
    let query = app.panda_query_rect();
    click(&mut app, (query.x + 1., query.y + 16.));
    assert_eq!(app.search_dialog.query.caret(), 0);
    assert!(app.blink.visible);
    assert_eq!(app.panda.as_ref().unwrap().search.results, vec![0]);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-search");
    }
    app.panda_find_key(&Key::Named(NamedKey::Enter));
    paint(&mut app);
    assert!(!app.search_dialog.open);
    assert_eq!(app.editor.active().unwrap().path.as_ref(), Some(&path));
    let r = app.panda_title_rect();
    assert!(r.y >= global.bar.bottom());
    for (rect, _) in global.controls() {
        assert!(
            app.caption_controls()
                .iter()
                .any(|c| c.contains(rect.x + 14., rect.y + 10.))
        );
    }
    click(&mut app, (r.x + 14., r.y + 10.));
    assert!(app.panda_title_active());
    app.on_ime(Ime::Commit("中文标题".into()));
    assert_eq!(app.bars.goto_input.as_ref().unwrap().text(), "中文标题");
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-title");
    }
    app.submit_prompt();
    assert_eq!(app.panda.as_ref().unwrap().notes[0].title, "中文标题");
    click(&mut app, (r.x + 14., r.y + 10.));
    app.on_ime(Ime::Commit("点击保存".into()));
    click(&mut app, (search.x + 12., search.y + 12.));
    assert_eq!(app.panda.as_ref().unwrap().notes[0].title, "点击保存");
    assert!(app.search_dialog.open);
    app.panda_find_key(&Key::Named(NamedKey::Escape));
    app.panda_action("/");
    app.on_ime(Ime::Commit("点击保存".into()));
    assert_eq!(app.panda.as_ref().unwrap().search.results, vec![0]);
    app.panda_find_key(&Key::Named(NamedKey::Escape));
    assert_eq!(app.focus, Focus::Editor);
    app.panels.sidebar.visible = false;
    app.frame.renderer = Some(offscreen(&app, (680., 510.), SCALE));
    app.relayout();
    paint(&mut app);
    let narrow = crate::app::panda::Header::layout(&app.layout);
    assert!(narrow.menu.right() < narrow.search.x);
    assert!(!app.sidebar_open());
    for (rect, key) in narrow.controls() {
        assert_eq!(
            app.panda_header_target(rect.x + 12., rect.y + 12.),
            Some(key)
        );
    }
    assert!(narrow.search.right() < app.layout.controls.x || app.layout.controls.w == 0.);
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-narrow");
    }
    click(&mut app, (narrow.search.x + 14., narrow.search.y + 12.));
    assert!(app.search_dialog.open);
    app.close_search_dialog();
    let p = app.panda.as_ref().unwrap().quick_draft().unwrap().unwrap();
    std::fs::write(&p, "速记内容").unwrap();
    assert_eq!(
        app.panda.as_ref().unwrap().quick_draft().unwrap(),
        Some(p.clone())
    );
    assert!(
        !Library::from_home(root.into())
            .unwrap()
            .notes
            .iter()
            .any(|n| n.path.as_ref() == Some(&p))
    );
    app.panda = Library::from_home(root.into());
    app.panda_action("n");
    finish_new_note(&mut app);
    let first = app.editor.active().unwrap().path.clone().unwrap();
    app.panda_action("n");
    assert!(!app.panda.as_ref().unwrap().creating_note());
    app.panda = Library::from_home(root.into());
    app.panda_action("n");
    finish_new_note(&mut app);
    let second = app.editor.active().unwrap().path.clone().unwrap();
    assert_ne!(first, second);
    assert_eq!(app.panda.as_ref().unwrap().selected, "inbox");
    let reloaded = Library::from_home(root.into()).unwrap();
    assert_eq!(reloaded.books.len(), 4);
    for path in [first, second] {
        let note = reloaded
            .notes
            .iter()
            .find(|n| n.path.as_ref() == Some(&path))
            .unwrap();
        assert_eq!(note.title, "Untitled");
        assert_eq!(note.book, "inbox");
    }
    app.panda_note(Some(p.clone()));
    paint(&mut app);
    app.set_preview_mode(winc_editor::PreviewMode::Source);
    app.panda.as_mut().unwrap().capture = true;
    app.set_sidebar(false);
    app.set_sidebar(true);
    assert!(!app.panels.sidebar.visible);
    app.relayout();
    if std::env::var_os("WINC_SNAPSHOT_DIR").is_some() {
        shoot(&mut app, "panda-capture");
    }
    app.panda_capture_submit();
    assert_eq!(
        std::fs::read_to_string(p.with_extension("intent")).unwrap(),
        "@capture"
    );
    assert!(!p.with_extension("quick").exists());
}

/// Helix 键位按英文名执行的命令都存在。
#[test]
fn helix_keys_name_existing_commands() {
    for name in winc_vim::helix_app_commands() {
        assert!(crate::app::vim::named_action(name).is_some(), "{name}");
    }
}
