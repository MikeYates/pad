#![cfg_attr(not(target_os = "macos"), allow(unused))]
#![allow(unused_features)]

#[cfg(not(target_os = "macos"))]
compile_error!("Pad is a macOS prototype.");

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        borrow::Cow,
        ffi::c_void,
        fs::{self, File, OpenOptions},
        io::{self, Write},
        path::{Path, PathBuf},
        ptr::NonNull,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };

    use gpui::{
        App, Bounds, ClickEvent, Context, DragMoveEvent, Focusable, FontWeight, IsZero, KeyBinding,
        Menu, MenuItem, NativeView, OsAction, Render, Role, ScrollEvent, ScrollHandle,
        SystemMenuType, Task, TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div,
        linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, size, svg,
    };
    use gpui_platform::application;
    use objc2::{
        class, msg_send,
        rc::{Allocated, Retained},
        runtime::{AnyObject, Bool},
    };
    use objc2_app_kit::{NSBackgroundColorAttributeName, NSForegroundColorAttributeName};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSRange, NSString};
    use rfd::{
        AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel,
    };
    use serde::{Deserialize, Serialize};

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerRegisterFontsForURL(
            font_url: *const c_void,
            scope: u32,
            error: *mut *const c_void,
        ) -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: *const c_void);
    }

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    const TITLEBAR_HEIGHT: f32 = 32.0;
    const SIDEBAR_TOP_PADDING: f32 = 12.0;
    const CONTENT_LEFT_PADDING: f64 = 28.0;
    const COLLAPSED_CONTENT_LEFT_PADDING: f64 = CONTENT_LEFT_PADDING;
    const UI_FONT_FAMILY: &str = "IBM Plex Mono";
    const DEFAULT_SIDEBAR_WIDTH: f32 = 250.0;
    const COLLAPSED_BOTTOM_GUTTER: f32 = 44.0;
    const FORMATTING_BAR_HEIGHT: f32 = 40.0;
    const HEADING_MENU_WIDTH: f32 = 144.0;
    const HEADING_MENU_GAP: f32 = 8.0;

    actions!(
        pad,
        [
            NewNote,
            OpenNote,
            SaveNote,
            SaveNoteAs,
            PreviousNote,
            NextNote,
            QuitPad,
            UndoText,
            RedoText,
            CutText,
            CopyText,
            PasteText,
            SelectAllText,
            BoldText,
            ItalicText,
            UnderlineText,
            StrikethroughText
        ]
    );

    const FEATHER_CLOSE_ACTIVE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>"##;
    const FEATHER_CLOSE_INACTIVE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#808080" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>"##;
    const FEATHER_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>"##;
    const FEATHER_PANEL_HIDE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#b3b3b3" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><line x1="9" y1="3" x2="9" y2="21"/><polyline points="16 9 13 12 16 15"/></svg>"##;
    const FEATHER_PANEL_SHOW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><line x1="9" y1="3" x2="9" y2="21"/><polyline points="12 9 15 12 12 15"/></svg>"##;
    const TOOLBAR_ALIGN_LEFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#c8c8c8" stroke-width="1.5" stroke-linecap="round"><line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="12" x2="15" y2="12"/><line x1="3" y1="18" x2="19" y2="18"/></svg>"##;
    const TOOLBAR_ALIGN_CENTER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#c8c8c8" stroke-width="1.5" stroke-linecap="round"><line x1="3" y1="6" x2="21" y2="6"/><line x1="7" y1="12" x2="17" y2="12"/><line x1="5" y1="18" x2="19" y2="18"/></svg>"##;
    const TOOLBAR_ALIGN_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#c8c8c8" stroke-width="1.5" stroke-linecap="round"><line x1="3" y1="6" x2="21" y2="6"/><line x1="9" y1="12" x2="21" y2="12"/><line x1="5" y1="18" x2="21" y2="18"/></svg>"##;

    #[derive(Clone, Serialize, Deserialize)]
    struct Note {
        text: String,
        path: Option<PathBuf>,
        /// Exact disk contents from the last open or save, used to detect outside edits.
        baseline: Option<String>,
        /// Editor-normalized contents from the last open or save, used to detect local edits.
        baseline_text: Option<String>,
        /// Rich text representation is stored locally when the toolbar applies text styling.
        #[serde(default)]
        rich_text: Option<Vec<u8>>,
        #[serde(default)]
        baseline_rich_text: Option<Vec<u8>>,
    }

    impl Note {
        fn blank() -> Self {
            Self {
                text: String::new(),
                path: None,
                baseline: None,
                baseline_text: None,
                rich_text: None,
                baseline_rich_text: None,
            }
        }
    }

    #[derive(Clone, Copy)]
    enum FormatAction {
        Bold,
        Italic,
        Underline,
        Strikethrough,
        BulletList,
        NumberedList,
        AlignLeft,
        AlignCenter,
        AlignRight,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ToggleState {
        Off,
        On,
        Mixed,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum HeadingStyle {
        Body,
        Heading(u8),
        Mixed,
    }

    impl HeadingStyle {
        fn label(self) -> String {
            match self {
                Self::Body => "Body".to_string(),
                Self::Heading(level) => format!("Heading {level}"),
                Self::Mixed => "Mixed".to_string(),
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    struct FormatToolbarState {
        heading: HeadingStyle,
        bold: ToggleState,
        italic: ToggleState,
        underline: ToggleState,
        strikethrough: ToggleState,
        bullet_list: ToggleState,
        numbered_list: ToggleState,
        align_left: ToggleState,
        align_center: ToggleState,
        align_right: ToggleState,
    }

    impl FormatToolbarState {
        fn for_action(self, action: FormatAction) -> ToggleState {
            match action {
                FormatAction::Bold => self.bold,
                FormatAction::Italic => self.italic,
                FormatAction::Underline => self.underline,
                FormatAction::Strikethrough => self.strikethrough,
                FormatAction::BulletList => self.bullet_list,
                FormatAction::NumberedList => self.numbered_list,
                FormatAction::AlignLeft => self.align_left,
                FormatAction::AlignCenter => self.align_center,
                FormatAction::AlignRight => self.align_right,
            }
        }
    }

    #[derive(Serialize, Deserialize)]
    struct PadData {
        notes: Vec<Note>,
        active: usize,
    }

    impl PadData {
        fn blank() -> Self {
            Self {
                notes: vec![Note::blank()],
                active: 0,
            }
        }

        fn normalize(&mut self) {
            if self.notes.is_empty() {
                self.notes.push(Note::blank());
            }
            self.active = self.active.min(self.notes.len() - 1);
        }
    }

    struct PadView {
        data: PadData,
        store_path: Option<PathBuf>,
        persistence_enabled: bool,
        tab_scroll_handle: ScrollHandle,
        sidebar_visible: bool,
        heading_picker_open: bool,
        toolbar_state: FormatToolbarState,
        status: Option<String>,
        native_view: NativeView,
        _native_root: Retained<AnyObject>,
        text_view: Retained<AnyObject>,
        _autosave_task: Task<()>,
        _quit_subscription: gpui::Subscription,
    }

    struct TextListEdit {
        range: NSRange,
        replacement: String,
        selection: NSRange,
    }

    impl PadView {
        fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let store_path = data_path();
            let (mut data, persistence_enabled, mut status) = match store_path.as_deref() {
                Some(path) => load_data(path),
                None => (
                    PadData::blank(),
                    false,
                    Some("Pad could not locate the local notes folder.".to_string()),
                ),
            };
            if prepare_pads_directory().is_none() && status.is_none() {
                status = Some("Pad could not prepare ~/Documents/Pads.".to_string());
            }
            data.normalize();
            let tab_scroll_handle = ScrollHandle::new();
            if data.notes.len() > 1 {
                tab_scroll_handle.scroll_to_item(data.active);
            }

            register_editor_font().expect("Pad must register its bundled IBM Plex Mono font");
            let (native_view, native_root, text_view) = create_editor(window, cx);
            set_native_note(
                &text_view,
                &data.notes[data.active].text,
                data.notes[data.active].rich_text.as_deref(),
            );
            let toolbar_state = read_format_toolbar_state(&text_view);
            window.focus(&native_view.focus_handle(cx), cx);

            let quit_subscription = cx.on_app_quit(|this, cx| {
                this.capture_and_persist(cx);
                async {}
            });
            let autosave_task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;
                    if this
                        .update(cx, |this, cx| this.capture_and_persist(cx))
                        .is_err()
                    {
                        break;
                    }
                }
            });

            Self {
                data,
                store_path,
                persistence_enabled,
                tab_scroll_handle,
                sidebar_visible: true,
                heading_picker_open: false,
                toolbar_state,
                status,
                native_view,
                _native_root: native_root,
                text_view,
                _autosave_task: autosave_task,
                _quit_subscription: quit_subscription,
            }
        }

        fn capture_and_persist(&mut self, cx: &mut Context<Self>) {
            let previous_text = self.data.notes[self.data.active].text.clone();
            let text_before_formatting = native_text(&self.text_view);
            if previous_text != text_before_formatting {
                if let Some(edit) = continue_text_list(
                    &previous_text,
                    &text_before_formatting,
                    selected_range(&self.text_view).0,
                ) {
                    replace_text_range(
                        &self.text_view,
                        edit.range,
                        &edit.replacement,
                        edit.selection,
                    );
                }
            }
            let text = native_text(&self.text_view);
            self.refresh_toolbar_state(cx);
            let note = &mut self.data.notes[self.data.active];
            let rich_text = if note.rich_text.is_some() {
                native_rtf(&self.text_view)
            } else {
                None
            };
            if note.text != text
                || note
                    .rich_text
                    .as_deref()
                    .zip(rich_text.as_deref())
                    .is_some_and(|(before, after)| before != after)
            {
                note.text = text;
                if note.rich_text.is_some() {
                    note.rich_text = rich_text;
                }
                self.tab_scroll_handle.scroll_to_item(self.data.active);
                self.persist(cx);
            }
        }

        fn persist(&mut self, cx: &mut Context<Self>) {
            if !self.persistence_enabled {
                return;
            }
            let Some(path) = self.store_path.as_deref() else {
                return;
            };
            let result = serde_json::to_vec(&self.data)
                .map_err(io::Error::other)
                .and_then(|bytes| atomic_write(path, &bytes, true));
            match result {
                Ok(()) => self.status = None,
                Err(error) => {
                    self.status = Some(format!("Could not autosave this note: {error}"));
                    eprintln!("Pad autosave failed: {error}");
                }
            }
            cx.notify();
        }

        fn refresh_toolbar_state(&mut self, cx: &mut Context<Self>) {
            let state = read_format_toolbar_state(&self.text_view);
            if state != self.toolbar_state {
                self.toolbar_state = state;
                cx.notify();
            }
        }

        fn flush(&mut self, cx: &mut Context<Self>) {
            self.data.notes[self.data.active].text = native_text(&self.text_view);
            if self.data.notes[self.data.active].rich_text.is_some() {
                self.data.notes[self.data.active].rich_text = native_rtf(&self.text_view);
            }
            self.persist(cx);
        }

        fn focus_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
            window.focus(&self.native_view.focus_handle(cx), cx);
        }

        fn set_editor_left_padding(&self, left: f64) {
            // SAFETY: NSTextView is alive and this view update runs on GPUI's main thread.
            unsafe {
                let _: () = msg_send![
                    &*self.text_view,
                    setTextContainerInset: CGSize::new(left, left)
                ];
            }
        }

        fn apply_format_action(
            &mut self,
            action: FormatAction,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.toolbar_state = read_format_toolbar_state(&self.text_view);
            match action {
                FormatAction::Bold => set_font_trait(
                    &self.text_view,
                    0x02,
                    self.toolbar_state.bold != ToggleState::On,
                ),
                FormatAction::Italic => set_font_trait(
                    &self.text_view,
                    0x01,
                    self.toolbar_state.italic != ToggleState::On,
                ),
                FormatAction::Underline => set_underline(
                    &self.text_view,
                    self.toolbar_state.underline != ToggleState::On,
                ),
                FormatAction::Strikethrough => set_strikethrough(
                    &self.text_view,
                    self.toolbar_state.strikethrough != ToggleState::On,
                ),
                FormatAction::BulletList => set_list_prefix(
                    &self.text_view,
                    false,
                    self.toolbar_state.bullet_list != ToggleState::On,
                ),
                FormatAction::NumberedList => set_list_prefix(
                    &self.text_view,
                    true,
                    self.toolbar_state.numbered_list != ToggleState::On,
                ),
                FormatAction::AlignLeft => unsafe {
                    let _: () = msg_send![&*self.text_view, alignLeft: &*self.text_view];
                },
                FormatAction::AlignCenter => unsafe {
                    let _: () = msg_send![&*self.text_view, alignCenter: &*self.text_view];
                },
                FormatAction::AlignRight => unsafe {
                    let _: () = msg_send![&*self.text_view, alignRight: &*self.text_view];
                },
            }
            let note = &mut self.data.notes[self.data.active];
            note.text = native_text(&self.text_view);
            note.rich_text = native_rtf(&self.text_view);
            self.tab_scroll_handle.scroll_to_item(self.data.active);
            self.persist(cx);
            self.refresh_toolbar_state(cx);
            self.focus_editor(window, cx);
            cx.notify();
        }

        fn apply_heading_style(
            &mut self,
            level: Option<u8>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            set_heading_style(&self.text_view, level);
            self.heading_picker_open = false;
            let note = &mut self.data.notes[self.data.active];
            note.text = native_text(&self.text_view);
            note.rich_text = native_rtf(&self.text_view);
            self.tab_scroll_handle.scroll_to_item(self.data.active);
            self.persist(cx);
            self.refresh_toolbar_state(cx);
            self.focus_editor(window, cx);
            cx.notify();
        }

        fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
            self.capture_and_persist(cx);
            self.data.notes.push(Note::blank());
            self.data.active = self.data.notes.len() - 1;
            self.heading_picker_open = false;
            self.tab_scroll_handle.scroll_to_item(self.data.active);
            set_native_note(&self.text_view, "", None);
            self.status = None;
            self.persist(cx);
            self.focus_editor(window, cx);
            cx.notify();
        }

        fn open_note(&mut self, _: &OpenNote, window: &mut Window, cx: &mut Context<Self>) {
            let dialog = AsyncFileDialog::new().set_title("Open Note");
            let dialog = if let Some(directory) = prepare_pads_directory() {
                dialog.set_directory(directory)
            } else {
                dialog
            };
            let dialog = dialog
                .add_filter("Text and Rich Text", &["txt", "md", "markdown", "rtf"])
                .set_parent(window);
            let window_handle = window
                .window_handle()
                .downcast::<Self>()
                .expect("Pad view is the root of its window");
            cx.spawn(async move |_this, cx| {
                let Some(file) = dialog.pick_file().await else {
                    return;
                };
                let path = file.path().to_path_buf();
                let _ =
                    window_handle.update(cx, |this, window, cx| this.open_path(path, window, cx));
            })
            .detach();
        }

        fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
            if !is_supported_note_path(&path) {
                self.show_status(
                    "Pad opens text (.txt, .md, .markdown) and Rich Text (.rtf) files.",
                    cx,
                );
                return;
            }

            self.capture_and_persist(cx);
            if let Some(index) = self
                .data
                .notes
                .iter()
                .position(|note| note.path.as_deref() == Some(path.as_path()))
            {
                self.data.active = index;
                self.heading_picker_open = false;
                self.tab_scroll_handle.scroll_to_item(index);
                set_native_note(
                    &self.text_view,
                    &self.data.notes[index].text,
                    self.data.notes[index].rich_text.as_deref(),
                );
                self.persist(cx);
                self.focus_editor(window, cx);
                cx.notify();
                return;
            }

            match read_note_contents(&path, &self.text_view) {
                Ok((text, raw_contents, rich_text)) => {
                    let text = normalize_newlines(&text);
                    let baseline = baseline_for_contents(&path, &raw_contents);
                    self.data.notes.push(Note {
                        text: text.clone(),
                        path: Some(path),
                        baseline: Some(baseline),
                        baseline_text: Some(text.clone()),
                        baseline_rich_text: rich_text.clone(),
                        rich_text,
                    });
                    self.data.active = self.data.notes.len() - 1;
                    self.heading_picker_open = false;
                    self.tab_scroll_handle.scroll_to_item(self.data.active);
                    set_native_note(
                        &self.text_view,
                        &text,
                        self.data.notes[self.data.active].rich_text.as_deref(),
                    );
                    self.status = None;
                    self.persist(cx);
                    self.focus_editor(window, cx);
                    cx.notify();
                }
                Err(error) => self.show_status(&format!("Could not open that note: {error}"), cx),
            }
        }

        fn save_note(&mut self, _: &SaveNote, window: &mut Window, cx: &mut Context<Self>) {
            self.capture_and_persist(cx);
            let Some(path) = self.data.notes[self.data.active].path.clone() else {
                self.save_note_to_default_folder(window, cx);
                return;
            };

            let note = self.data.notes[self.data.active].clone();
            if !is_supported_note_path(&path) {
                self.show_status(
                    "Pad saves text (.txt, .md, .markdown) and Rich Text (.rtf) files.",
                    cx,
                );
                return;
            }
            let rich_changed = note.rich_text.as_deref() != note.baseline_rich_text.as_deref();
            if !is_rtf_path(&path) && rich_changed {
                self.show_status(
                    "This file format cannot store rich formatting. Use Save As and choose .rtf to preserve it.",
                    cx,
                );
                return;
            }
            if note.baseline_text.as_deref() == Some(note.text.as_str()) && !rich_changed {
                self.status = None;
                cx.notify();
                return;
            }

            match fs::read(&path) {
                Ok(disk_contents)
                    if baseline_matches(&path, &disk_contents, note.baseline.as_deref()) =>
                {
                    let bytes = if is_rtf_path(&path) {
                        note.rich_text
                            .clone()
                            .filter(|rtf| !rtf.is_empty())
                            .or_else(|| native_rtf(&self.text_view))
                            .unwrap_or_default()
                    } else {
                        note.text.as_bytes().to_vec()
                    };
                    match atomic_write(&path, &bytes, false) {
                        Ok(()) => {
                            let active = &mut self.data.notes[self.data.active];
                            active.baseline = Some(baseline_for_contents(&path, &bytes));
                            active.baseline_text = Some(note.text);
                            if is_rtf_path(&path) {
                                active.rich_text = Some(bytes.clone());
                                active.baseline_rich_text = Some(bytes);
                            }
                            self.status = None;
                            self.persist(cx);
                        }
                        Err(error) => self.show_status(&format!("Could not save that note: {error}"), cx),
                    }
                }
                Ok(_) => self.show_status(
                    "This file changed outside Pad. Pad left it untouched; use Save As to keep your edit.",
                    cx,
                ),
                Err(error) if error.kind() == io::ErrorKind::NotFound => self.show_status(
                    "This file was moved or removed outside Pad. Pad left it untouched; use Save As to keep your edit.",
                    cx,
                ),
                Err(error) => self.show_status(&format!("Could not check that file before saving: {error}"), cx),
            }
            self.focus_editor(window, cx);
        }

        fn save_note_to_default_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let Some(directory) = prepare_pads_directory() else {
                self.show_status("Pad could not prepare ~/Documents/Pads for saving.", cx);
                return;
            };
            let note = self.data.notes[self.data.active].clone();
            let extension = default_save_extension(&note);
            let bytes = if extension == "rtf" {
                note.rich_text
                    .clone()
                    .or_else(|| native_rtf(&self.text_view))
                    .unwrap_or_default()
            } else {
                note.text.as_bytes().to_vec()
            };

            for number in 1..=10_000 {
                let name = if number == 1 {
                    "Untitled".to_string()
                } else {
                    format!("Untitled {number}")
                };
                let path = directory.join(format!("{name}.{extension}"));
                match atomic_create_new(&path, &bytes) {
                    Ok(()) => {
                        let active = &mut self.data.notes[self.data.active];
                        active.path = Some(path.clone());
                        active.baseline = Some(baseline_for_contents(&path, &bytes));
                        active.baseline_text = Some(active.text.clone());
                        active.baseline_rich_text = active.rich_text.clone();
                        self.status = None;
                        self.persist(cx);
                        self.focus_editor(window, cx);
                        cx.notify();
                        return;
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => {
                        self.show_status(&format!("Could not save that note: {error}"), cx);
                        return;
                    }
                }
            }
            self.show_status(
                "Pad could not find an unused Untitled filename in ~/Documents/Pads.",
                cx,
            );
        }

        fn save_note_as_action(
            &mut self,
            _: &SaveNoteAs,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.save_note_as(window, cx);
        }

        fn save_note_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            self.capture_and_persist(cx);
            let dialog = AsyncFileDialog::new().set_title("Save Note As");
            let dialog = if let Some(directory) = prepare_pads_directory() {
                dialog.set_directory(directory)
            } else {
                dialog
            };
            let file_name = format!(
                "Untitled.{}",
                default_save_extension(&self.data.notes[self.data.active])
            );
            let dialog = dialog
                .add_filter("Text and Rich Text", &["txt", "md", "markdown", "rtf"])
                .set_file_name(file_name)
                .set_parent(window);
            let window_handle = window
                .window_handle()
                .downcast::<Self>()
                .expect("Pad view is the root of its window");
            cx.spawn(async move |_this, cx| {
                let Some(file) = dialog.save_file().await else {
                    return;
                };
                let path = file.path().to_path_buf();
                let _ = window_handle.update(cx, |this, window, cx| {
                    this.save_note_as_path(path, window, cx)
                });
            })
            .detach();
        }

        fn save_note_as_path(
            &mut self,
            path: PathBuf,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let path = if path.extension().is_none() {
                let extension = default_save_extension(&self.data.notes[self.data.active]);
                path.with_extension(extension)
            } else {
                path
            };
            if !is_supported_note_path(&path) {
                self.show_status(
                    "Pad saves text (.txt, .md, .markdown) and Rich Text (.rtf) files.",
                    cx,
                );
                return;
            }
            let note = &self.data.notes[self.data.active];
            let rich_changed = note.rich_text.as_deref() != note.baseline_rich_text.as_deref();
            if !is_rtf_path(&path) && rich_changed {
                self.show_status(
                    "This file format cannot store rich formatting. Choose .rtf to preserve it.",
                    cx,
                );
                return;
            }

            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    self.show_status("Pad will not replace a symbolic link.", cx);
                    return;
                }
                Ok(_) => {
                    let dialog = AsyncMessageDialog::new()
                        .set_level(MessageLevel::Warning)
                        .set_title("Replace existing file?")
                        .set_description(
                            "A file with this name already exists. Replace it with this note?",
                        )
                        .set_buttons(MessageButtons::YesNo)
                        .set_parent(window)
                        .show();
                    let window_handle = window
                        .window_handle()
                        .downcast::<Self>()
                        .expect("Pad view is the root of its window");
                    cx.spawn(async move |_this, cx| {
                        if dialog.await == MessageDialogResult::Yes {
                            let _ = window_handle.update(cx, |this, window, cx| {
                                this.write_save_as(path, window, cx)
                            });
                        }
                    })
                    .detach();
                    return;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    self.show_status(
                        &format!("Could not check that file before saving: {error}"),
                        cx,
                    );
                    return;
                }
            }

            self.write_save_as(path, window, cx);
        }

        fn write_save_as(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
            let note = self.data.notes[self.data.active].clone();
            let bytes = if is_rtf_path(&path) {
                note.rich_text
                    .clone()
                    .filter(|rtf| !rtf.is_empty())
                    .or_else(|| native_rtf(&self.text_view))
                    .unwrap_or_default()
            } else {
                note.text.as_bytes().to_vec()
            };
            match atomic_write(&path, &bytes, false) {
                Ok(()) => {
                    let note = &mut self.data.notes[self.data.active];
                    note.path = Some(path);
                    note.baseline = Some(baseline_for_contents(
                        note.path.as_deref().expect("saved note has a path"),
                        &bytes,
                    ));
                    note.baseline_text = Some(note.text.clone());
                    if note.path.as_deref().is_some_and(is_rtf_path) {
                        note.rich_text = Some(bytes.clone());
                        note.baseline_rich_text = Some(bytes);
                    } else {
                        note.baseline_rich_text = note.rich_text.clone();
                    }
                    self.tab_scroll_handle.scroll_to_item(self.data.active);
                    self.status = None;
                    self.persist(cx);
                }
                Err(error) => self.show_status(&format!("Could not save that note: {error}"), cx),
            }
            self.focus_editor(window, cx);
        }

        fn previous_note(&mut self, _: &PreviousNote, window: &mut Window, cx: &mut Context<Self>) {
            self.switch_note(false, window, cx);
        }

        fn next_note(&mut self, _: &NextNote, window: &mut Window, cx: &mut Context<Self>) {
            self.switch_note(true, window, cx);
        }

        fn switch_note(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
            if self.data.notes.len() < 2 {
                return;
            }
            let len = self.data.notes.len();
            let index = if next {
                (self.data.active + 1) % len
            } else {
                (self.data.active + len - 1) % len
            };
            self.select_note(index, window, cx);
        }

        fn select_note(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
            if index >= self.data.notes.len() {
                return;
            }
            if index == self.data.active {
                self.focus_editor(window, cx);
                return;
            }

            self.capture_and_persist(cx);
            self.data.active = index;
            self.heading_picker_open = false;
            self.tab_scroll_handle.scroll_to_item(index);
            set_native_note(
                &self.text_view,
                &self.data.notes[index].text,
                self.data.notes[index].rich_text.as_deref(),
            );
            self.status = None;
            self.persist(cx);
            self.focus_editor(window, cx);
            cx.notify();
        }

        fn quit(&mut self, _: &QuitPad, _window: &mut Window, cx: &mut Context<Self>) {
            self.flush(cx);
            cx.quit();
        }

        fn show_status(&mut self, message: &str, cx: &mut Context<Self>) {
            self.status = Some(message.to_string());
            cx.notify();
        }

        fn close_note(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
            self.capture_and_persist(cx);
            let Some(note) = self.data.notes.get(index).cloned() else {
                return;
            };

            let confirmation = if note.path.is_none() && !note.text.is_empty() {
                Some((
                    "Close untitled note?",
                    "This note is stored only in Pad. Closing it removes its local copy.",
                ))
            } else if note.path.is_some() && note_has_unsaved_changes(&note) {
                Some((
                    "Close edited note?",
                    "This note has edits that have not been saved to its file. Close it and discard those edits?",
                ))
            } else {
                None
            };

            if let Some((title, description)) = confirmation {
                let dialog = AsyncMessageDialog::new()
                    .set_level(MessageLevel::Warning)
                    .set_title(title)
                    .set_description(description)
                    .set_buttons(MessageButtons::YesNo)
                    .set_parent(window)
                    .show();
                let window_handle = window
                    .window_handle()
                    .downcast::<Self>()
                    .expect("Pad view is the root of its window");
                cx.spawn(async move |_this, cx| {
                    if dialog.await == MessageDialogResult::Yes {
                        let _ = window_handle.update(cx, |this, window, cx| {
                            this.close_note_at(index, window, cx);
                        });
                    }
                })
                .detach();
                return;
            }

            self.close_note_at(index, window, cx);
        }

        fn close_note_at(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
            if index >= self.data.notes.len() {
                return;
            }

            self.capture_and_persist(cx);
            let was_active = index == self.data.active;
            self.data.notes.remove(index);

            if self.data.notes.is_empty() {
                self.data.notes.push(Note::blank());
                self.data.active = 0;
            } else if index < self.data.active {
                self.data.active -= 1;
            } else if was_active {
                self.data.active = index.min(self.data.notes.len() - 1);
            }

            if was_active || self.data.notes.len() == 1 {
                self.heading_picker_open = false;
                set_native_note(
                    &self.text_view,
                    &self.data.notes[self.data.active].text,
                    self.data.notes[self.data.active].rich_text.as_deref(),
                );
            }
            self.tab_scroll_handle.set_offset(point(px(0.), px(0.)));
            if self.data.notes.len() > 1 {
                self.tab_scroll_handle.scroll_to_item(self.data.active);
            }
            self.status = None;
            self.persist(cx);
            self.focus_editor(window, cx);
            cx.notify();
        }

        fn undo_text(&mut self, _: &UndoText, _window: &mut Window, cx: &mut Context<Self>) {
            // SAFETY: NSTextView owns an undo manager while undo is enabled.
            unsafe {
                let undo_manager: Option<Retained<AnyObject>> =
                    msg_send![&*self.text_view, undoManager];
                if let Some(undo_manager) = undo_manager {
                    let _: () = msg_send![&*undo_manager, undo];
                }
            }
            self.capture_and_persist(cx);
        }

        fn redo_text(&mut self, _: &RedoText, _window: &mut Window, cx: &mut Context<Self>) {
            // SAFETY: NSTextView owns an undo manager while undo is enabled.
            unsafe {
                let undo_manager: Option<Retained<AnyObject>> =
                    msg_send![&*self.text_view, undoManager];
                if let Some(undo_manager) = undo_manager {
                    let _: () = msg_send![&*undo_manager, redo];
                }
            }
            self.capture_and_persist(cx);
        }

        fn cut_text(&mut self, _: &CutText, _window: &mut Window, cx: &mut Context<Self>) {
            // SAFETY: The selector is sent to Pad's live NSTextView on the main thread.
            unsafe {
                let _: () = msg_send![&*self.text_view, cut: &*self.text_view];
            }
            self.capture_and_persist(cx);
        }

        fn copy_text(&mut self, _: &CopyText, _window: &mut Window, _cx: &mut Context<Self>) {
            // SAFETY: The selector is sent to Pad's live NSTextView on the main thread.
            unsafe {
                let _: () = msg_send![&*self.text_view, copy: &*self.text_view];
            }
        }

        fn paste_text(&mut self, _: &PasteText, _window: &mut Window, cx: &mut Context<Self>) {
            // SAFETY: The selector is sent to Pad's live NSTextView on the main thread.
            unsafe {
                let _: () = msg_send![&*self.text_view, paste: &*self.text_view];
            }
            self.capture_and_persist(cx);
        }

        fn select_all_text(
            &mut self,
            _: &SelectAllText,
            _window: &mut Window,
            _cx: &mut Context<Self>,
        ) {
            // SAFETY: The selector is sent to Pad's live NSTextView on the main thread.
            unsafe {
                let _: () = msg_send![&*self.text_view, selectAll: &*self.text_view];
            }
        }

        fn bold_text(&mut self, _: &BoldText, window: &mut Window, cx: &mut Context<Self>) {
            self.apply_format_action(FormatAction::Bold, window, cx);
        }

        fn italic_text(&mut self, _: &ItalicText, window: &mut Window, cx: &mut Context<Self>) {
            self.apply_format_action(FormatAction::Italic, window, cx);
        }

        fn underline_text(
            &mut self,
            _: &UnderlineText,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.apply_format_action(FormatAction::Underline, window, cx);
        }

        fn strikethrough_text(
            &mut self,
            _: &StrikethroughText,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.apply_format_action(FormatAction::Strikethrough, window, cx);
        }
    }

    struct TitlebarMoveDrag;
    struct TitlebarMoveGhost;

    impl Render for TitlebarMoveGhost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(0.)).h(px(0.))
        }
    }

    impl Render for PadView {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let focus = self.native_view.focus_handle(cx);
            let sidebar_visible = self.sidebar_visible;
            let sidebar_width = px(DEFAULT_SIDEBAR_WIDTH);
            let editor_left = if sidebar_visible {
                sidebar_width
            } else {
                px(0.)
            };
            let heading_menu_left = if sidebar_visible {
                DEFAULT_SIDEBAR_WIDTH + 12.0
            } else {
                12.0
            };
            let native_editor_left = if self.heading_picker_open {
                px(
                    (heading_menu_left + HEADING_MENU_WIDTH + HEADING_MENU_GAP).max(
                        if sidebar_visible {
                            DEFAULT_SIDEBAR_WIDTH
                        } else {
                            0.0
                        },
                    ),
                )
            } else {
                editor_left
            };
            let editor_bottom = if sidebar_visible {
                px(0.)
            } else {
                px(COLLAPSED_BOTTOM_GUTTER)
            };
            let editor_background_left = if sidebar_visible {
                sidebar_width
            } else {
                px(0.)
            };
            let sidebar_content_width = (sidebar_width - px(32.)).max(px(120.));
            let tab_label_width = sidebar_content_width - px(24.);
            let active_note = &self.data.notes[self.data.active];
            let active_note_name = if let Some(path) = &active_note.path {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Untitled".to_string())
            } else {
                let untitled_number = self.data.notes[..=self.data.active]
                    .iter()
                    .filter(|note| note.path.is_none())
                    .count();
                format!("Untitled {untitled_number}")
            };
            let active_note_modified = note_has_unsaved_changes(active_note);
            let collapsed_note_label = if active_note_modified {
                format!("{active_note_name} *")
            } else {
                active_note_name
            };
            let heading_picker_open = self.heading_picker_open;
            let heading_style_label = self.toolbar_state.heading.label();
            let heading_style_button = div()
                .id("heading-style-picker")
                .role(Role::Button)
                .h(px(28.))
                .pl(px(8.))
                .pr(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .rounded(px(4.))
                .bg(rgb(0x252525))
                .border_1()
                .border_color(rgb(0x454545))
                .text_size(px(12.))
                .text_color(rgb(0xc8c8c8))
                .aria_label(heading_style_label.clone())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.heading_picker_open = !this.heading_picker_open;
                    cx.notify();
                }))
                .child(heading_style_label)
                .child("▾");
            let heading_style_options = std::iter::once((None::<u8>, "Body".to_string()))
                .chain((1..=6).map(|level| (Some(level), format!("Heading {level}"))))
                .map(|(level, label)| {
                    let accessible_label = label.clone();
                    div()
                        .id(format!("heading-style-{}", level.map_or(0, |value| value)))
                        .role(Role::Button)
                        .aria_label(accessible_label)
                        .w(px(132.))
                        .h(px(28.))
                        .pl(px(8.))
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .text_color(rgb(0xe0e0e0))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_heading_style(level, window, cx);
                        }))
                        .child(label)
                })
                .collect::<Vec<_>>();
            let formatting_buttons = [
                (FormatAction::Bold, "B", "Bold", None, true),
                (FormatAction::Italic, "I", "Italic", None, false),
                (FormatAction::Underline, "U", "Underline", None, false),
                (
                    FormatAction::Strikethrough,
                    "S̶",
                    "Strikethrough",
                    None,
                    false,
                ),
                (FormatAction::BulletList, "•", "Bulleted list", None, false),
                (
                    FormatAction::NumberedList,
                    "1.",
                    "Numbered list",
                    None,
                    false,
                ),
                (
                    FormatAction::AlignLeft,
                    "",
                    "Align left",
                    Some(TOOLBAR_ALIGN_LEFT),
                    false,
                ),
                (
                    FormatAction::AlignCenter,
                    "",
                    "Align center",
                    Some(TOOLBAR_ALIGN_CENTER),
                    false,
                ),
                (
                    FormatAction::AlignRight,
                    "",
                    "Align right",
                    Some(TOOLBAR_ALIGN_RIGHT),
                    false,
                ),
            ]
            .into_iter()
            .map(|(action, label, accessible_name, icon, emphasized)| {
                let state = self.toolbar_state.for_action(action);
                let (background, border) = match state {
                    ToggleState::Off => (0x111111, 0x111111),
                    ToggleState::On => (0x303030, 0x4a4a4a),
                    ToggleState::Mixed => (0x242424, 0x606060),
                };
                let button = div()
                    .id(format!("format-{accessible_name}"))
                    .role(Role::Button)
                    .aria_label(accessible_name)
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(rgb(background))
                    .border_1()
                    .border_color(rgb(border))
                    .text_color(rgb(0xc8c8c8))
                    .font_weight(if emphasized {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.apply_format_action(action, window, cx);
                    }));
                if let Some(icon) = icon {
                    button.child(svg().data(icon).size(px(15.)).text_color(rgb(0xc8c8c8)))
                } else {
                    button.child(label)
                }
            })
            .collect::<Vec<_>>();
            let mut root = div()
                .size_full()
                .relative()
                .bg(rgb(0x181818))
                .font_family(UI_FONT_FAMILY)
                .key_context("Pad")
                .track_focus(&focus)
                .on_action(cx.listener(Self::new_note))
                .on_action(cx.listener(Self::open_note))
                .on_action(cx.listener(Self::save_note))
                .on_action(cx.listener(Self::save_note_as_action))
                .on_action(cx.listener(Self::previous_note))
                .on_action(cx.listener(Self::next_note))
                .on_action(cx.listener(Self::quit))
                .on_action(cx.listener(Self::undo_text))
                .on_action(cx.listener(Self::redo_text))
                .on_action(cx.listener(Self::cut_text))
                .on_action(cx.listener(Self::copy_text))
                .on_action(cx.listener(Self::paste_text))
                .on_action(cx.listener(Self::select_all_text))
                .on_action(cx.listener(Self::bold_text))
                .on_action(cx.listener(Self::italic_text))
                .on_action(cx.listener(Self::underline_text))
                .on_action(cx.listener(Self::strikethrough_text))
                .child(
                    div()
                        .absolute()
                        .top(px(TITLEBAR_HEIGHT))
                        .left(editor_background_left)
                        .right(px(0.))
                        .bottom(px(0.))
                        .bg(rgb(0x111111)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(TITLEBAR_HEIGHT + FORMATTING_BAR_HEIGHT))
                        .left(native_editor_left)
                        .right(px(0.))
                        .bottom(editor_bottom)
                        .child(self.native_view.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(TITLEBAR_HEIGHT))
                        .left(editor_left)
                        .right(px(0.))
                        .h(px(FORMATTING_BAR_HEIGHT))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.))
                        .pl(px(12.))
                        .bg(rgb(0x111111))
                        .border_b_1()
                        .border_color(rgb(0x303030))
                        .id("formatting-toolbar")
                        .overflow_x_scroll()
                        .child(heading_style_button)
                        .gap(px(6.))
                        .children(formatting_buttons),
                );

            if sidebar_visible {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(TITLEBAR_HEIGHT))
                        .bottom(px(0.))
                        .w(sidebar_width)
                        .bg(rgb(0x181818))
                        .border_r_1()
                        .border_color(rgb(0x303030)),
                );

                let mut untitled_count = 0;
                let tabs = self
                    .data
                    .notes
                    .iter()
                    .enumerate()
                    .map(|(index, note)| {
                        let name = if let Some(path) = &note.path {
                            path.file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Untitled".to_string())
                        } else {
                            untitled_count += 1;
                            format!("Untitled {untitled_count}")
                        };
                        let modified = note_has_unsaved_changes(note);
                        let label = if modified {
                            format!("{name} *")
                        } else {
                            name.clone()
                        };
                        let is_active = index == self.data.active;

                        let tab_label = div()
                            .id(format!("note-tab-{index}"))
                            .role(Role::Button)
                            .aria_label(format!("Select {name}"))
                            .w(tab_label_width)
                            .text_sm()
                            .font_weight(if is_active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                rgb(0xffffff)
                            } else {
                                rgb(0x808080)
                            })
                            .truncate()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_note(index, window, cx);
                            }))
                            .child(label);
                        let close_label = format!("Close {name}");

                        div()
                            .w(sidebar_content_width)
                            .h(px(30.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(tab_label)
                            .child(
                                div()
                                    .id(format!("note-tab-close-{index}"))
                                    .role(Role::Button)
                                    .aria_label(close_label)
                                    .size(px(18.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(if is_active {
                                        rgb(0xffffff)
                                    } else {
                                        rgb(0x808080)
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.close_note(index, window, cx);
                                    }))
                                    .child(
                                        svg()
                                            .data(if is_active {
                                                FEATHER_CLOSE_ACTIVE
                                            } else {
                                                FEATHER_CLOSE_INACTIVE
                                            })
                                            .size(px(12.))
                                            .text_color(if is_active {
                                                rgb(0xffffff)
                                            } else {
                                                rgb(0x808080)
                                            }),
                                    ),
                            )
                    })
                    .collect::<Vec<_>>();

                root = root.child(
                    div()
                        .absolute()
                        .left(px(16.))
                        .top(px(TITLEBAR_HEIGHT + SIDEBAR_TOP_PADDING))
                        .bottom(px(56.))
                        .w(sidebar_content_width)
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .id("pad-tabs")
                        .overflow_y_scroll()
                        .scrollbar_width(px(0.))
                        .track_scroll(&self.tab_scroll_handle)
                        .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                            let delta = event.delta.pixel_delta(window.line_height());
                            let scroll_delta = if delta.x.abs() > delta.y.abs() {
                                delta.x
                            } else {
                                delta.y
                            };
                            if !this.tab_scroll_handle.max_offset().y.is_zero()
                                && !scroll_delta.is_zero()
                            {
                                let offset = this.tab_scroll_handle.offset();
                                this.tab_scroll_handle
                                    .set_offset(point(offset.x, offset.y + scroll_delta));
                                cx.notify();
                                cx.stop_propagation();
                            }
                        }))
                        .children(tabs),
                );

                root = root.child(
                    div()
                        .absolute()
                        .left(px(12.))
                        .right(px(12.))
                        .bottom(px(12.))
                        .h(px(32.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("new-note-button")
                                .role(Role::Button)
                                .aria_label("New Note")
                                .w(sidebar_width - px(64.))
                                .h(px(32.))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(7.))
                                .bg(linear_gradient(
                                    0.0,
                                    linear_color_stop(rgb(0x2b2b2b), 0.0),
                                    linear_color_stop(rgb(0x242424), 1.0),
                                ))
                                .border_1()
                                .border_color(rgba(0x85858555))
                                .rounded(px(8.))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.new_note(&NewNote, window, cx);
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(0xffffff))
                                        .child("New Note"),
                                )
                                .child(
                                    svg()
                                        .data(FEATHER_PLUS)
                                        .size(px(12.))
                                        .text_color(rgb(0xffffff)),
                                ),
                        )
                        .child(
                            div()
                                .id("hide-note-list-button")
                                .role(Role::Button)
                                .aria_label("Hide note list")
                                .size(px(32.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sidebar_visible = false;
                                    this.set_editor_left_padding(COLLAPSED_CONTENT_LEFT_PADDING);
                                    cx.notify();
                                }))
                                .child(
                                    svg()
                                        .data(FEATHER_PANEL_HIDE)
                                        .size(px(18.))
                                        .text_color(rgb(0xb3b3b3)),
                                ),
                        ),
                );
            } else {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(12.))
                        .right(px(12.))
                        .bottom(px(12.))
                        .h(px(32.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("show-note-list-button")
                                .role(Role::Button)
                                .aria_label("Show note list")
                                .size(px(32.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sidebar_visible = true;
                                    this.set_editor_left_padding(CONTENT_LEFT_PADDING);
                                    cx.notify();
                                }))
                                .child(
                                    svg()
                                        .data(FEATHER_PANEL_SHOW)
                                        .size(px(18.))
                                        .text_color(rgb(0xffffff)),
                                ),
                        )
                        .child(
                            div()
                                .id("collapsed-note-title")
                                .flex_1()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xffffff))
                                .child(collapsed_note_label),
                        ),
                );
            }
            if heading_picker_open {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(heading_menu_left))
                        .top(px(TITLEBAR_HEIGHT + FORMATTING_BAR_HEIGHT - 2.0))
                        .w(px(HEADING_MENU_WIDTH))
                        .p(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .bg(rgb(0x181818))
                        .border_1()
                        .border_color(rgb(0x454545))
                        .rounded(px(5.))
                        .id("heading-style-menu")
                        .children(heading_style_options),
                );
            }
            root = root.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .right(px(0.))
                    .h(px(TITLEBAR_HEIGHT))
                    .bg(rgb(0x181818))
                    .border_b_1()
                    .border_color(rgb(0x303030)),
            );
            root = root.child(
                div()
                    .absolute()
                    .left(px(110.))
                    .top(px(0.))
                    .right(px(0.))
                    .h(px(TITLEBAR_HEIGHT))
                    .id("pad-titlebar")
                    .on_click(cx.listener(|_, event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            window.zoom_window();
                            cx.stop_propagation();
                        }
                    }))
                    .on_drag(TitlebarMoveDrag, |_, _, _, cx| {
                        cx.new(|_| TitlebarMoveGhost)
                    })
                    .on_drag_move(cx.listener(
                        |_, _: &DragMoveEvent<TitlebarMoveDrag>, window, _cx| {
                            window.start_window_move();
                        },
                    )),
            );

            if let Some(message) = self.status.clone() {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(20.))
                        .bottom(px(18.))
                        .text_sm()
                        .text_color(rgb(0xffffff))
                        .child(message),
                );
            }
            root
        }
    }

    fn register_editor_font() -> Result<(), String> {
        for filename in [
            "IBMPlexMono-Regular.ttf",
            "IBMPlexMono-Italic.ttf",
            "IBMPlexMono-Bold.ttf",
            "IBMPlexMono-BoldItalic.ttf",
        ] {
            let font_path = std::env::current_exe()
                .ok()
                .and_then(|executable| {
                    executable
                        .parent()
                        .map(|directory| directory.join("../Resources").join(filename))
                })
                .filter(|path| path.is_file())
                .or_else(|| {
                    let source_font = Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("resources")
                        .join(filename);
                    source_font.is_file().then_some(source_font)
                })
                .ok_or_else(|| format!("bundled font file {filename} is missing"))?
                .canonicalize()
                .map_err(|error| format!("could not resolve bundled font file: {error}"))?;
            let font_path = font_path
                .to_str()
                .ok_or_else(|| "bundled font path is not valid UTF-8".to_string())?;
            let font_path = NSString::from_str(font_path);
            let font_url: Retained<AnyObject> =
                unsafe { msg_send![class!(NSURL), fileURLWithPath: &*font_path] };
            let font_url = (&*font_url as *const AnyObject).cast::<c_void>();
            let mut error = std::ptr::null();
            let _registered = unsafe { CTFontManagerRegisterFontsForURL(font_url, 1, &mut error) };
            if !error.is_null() {
                unsafe { CFRelease(error) };
            }
        }

        let regular_name = NSString::from_str("IBMPlexMono");
        let regular: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(NSFont), fontWithName: &*regular_name, size: 16.0] };
        regular
            .map(|_| ())
            .ok_or_else(|| "CoreText could not register IBM Plex Mono for Pad".to_string())
    }

    fn create_editor(
        window: &mut Window,
        cx: &mut Context<PadView>,
    ) -> (NativeView, Retained<AnyObject>, Retained<AnyObject>) {
        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(900.0, 700.0));
        // SAFETY: AppKit classes and views are created on GPUI's main thread.
        let (scroll_view, text_view) = unsafe {
            let scroll_alloc: Allocated<AnyObject> = msg_send![class!(NSScrollView), alloc];
            let scroll_view: Retained<AnyObject> = msg_send![scroll_alloc, initWithFrame: frame];
            let text_alloc: Allocated<AnyObject> = msg_send![class!(NSTextView), alloc];
            let text_view: Retained<AnyObject> = msg_send![text_alloc, initWithFrame: frame];

            let content_background: Retained<AnyObject> =
                msg_send![class!(NSColor), colorWithWhite: 0.0666666666667, alpha: 1.0];
            let white: Retained<AnyObject> = msg_send![class!(NSColor), whiteColor];
            let selection_background: Retained<AnyObject> =
                msg_send![class!(NSColor), colorWithWhite: 0.18823529411764706, alpha: 1.0];
            let _: () = msg_send![&*scroll_view, setDrawsBackground: Bool::YES];
            let _: () = msg_send![&*scroll_view, setBackgroundColor: &*content_background];
            let _: () = msg_send![&*scroll_view, setHasVerticalScroller: Bool::YES];
            let _: () = msg_send![&*scroll_view, setAutohidesScrollers: Bool::YES];
            let _: () = msg_send![&*scroll_view, setBorderType: 0usize];

            let _: () = msg_send![&*text_view, setRichText: Bool::YES];
            let _: () = msg_send![&*text_view, setImportsGraphics: Bool::NO];
            let _: () = msg_send![&*text_view, setAllowsUndo: Bool::YES];
            let _: () = msg_send![&*text_view, setDrawsBackground: Bool::YES];
            let _: () = msg_send![&*text_view, setBackgroundColor: &*content_background];
            let _: () = msg_send![&*text_view, setTextColor: &*white];
            let _: () = msg_send![&*text_view, setInsertionPointColor: &*white];
            let _: () = msg_send![
                &*text_view,
                setTextContainerInset: CGSize::new(CONTENT_LEFT_PADDING, CONTENT_LEFT_PADDING)
            ];
            let _: () = msg_send![&*text_view, setVerticallyResizable: Bool::YES];
            let _: () = msg_send![&*text_view, setHorizontallyResizable: Bool::NO];
            let _: () = msg_send![&*text_view, setAutoresizingMask: 2usize];
            let _: () = msg_send![&*text_view, setMinSize: CGSize::new(0.0, 0.0)];
            let _: () = msg_send![&*text_view, setMaxSize: CGSize::new(1_000_000.0, 1_000_000.0)];

            let font_name = NSString::from_str("IBMPlexMono");
            let font: Option<Retained<AnyObject>> =
                msg_send![class!(NSFont), fontWithName: &*font_name, size: 16.0];
            let font = font.expect("registered IBM Plex Mono font must be available");
            let _: () = msg_send![&*text_view, setFont: &*font];

            let keys: &[&NSAttributedStringKey] = &[
                NSBackgroundColorAttributeName,
                NSForegroundColorAttributeName,
            ];
            // Keep selected text white so applying a heading never looks like a text-color change.
            let values: &[&AnyObject] = &[&*selection_background, &*white];
            let selected_attributes: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> =
                NSDictionary::from_slices(keys, values);
            let _: () = msg_send![&*text_view, setSelectedTextAttributes: &*selected_attributes];

            let text_container: Retained<AnyObject> = msg_send![&*text_view, textContainer];
            let _: () = msg_send![
                &*text_container,
                setContainerSize: CGSize::new(872.0, 1_000_000.0)
            ];
            let _: () = msg_send![&*text_container, setWidthTracksTextView: Bool::YES];
            let _: () = msg_send![&*scroll_view, setDocumentView: &*text_view];
            (scroll_view, text_view)
        };

        let native_view =
            unsafe { NativeView::new(NonNull::from(&*scroll_view).cast::<c_void>(), window, cx) }
                .expect("GPUI must composite AppKit views on macOS");
        native_view.reserve_action::<NewNote>();
        native_view.reserve_action::<OpenNote>();
        native_view.reserve_action::<SaveNote>();
        native_view.reserve_action::<SaveNoteAs>();
        native_view.reserve_action::<PreviousNote>();
        native_view.reserve_action::<NextNote>();
        native_view.reserve_action::<QuitPad>();
        native_view.reserve_action::<UndoText>();
        native_view.reserve_action::<RedoText>();
        native_view.reserve_action::<CutText>();
        native_view.reserve_action::<CopyText>();
        native_view.reserve_action::<PasteText>();
        native_view.reserve_action::<SelectAllText>();
        native_view.reserve_action::<BoldText>();
        native_view.reserve_action::<ItalicText>();
        native_view.reserve_action::<UnderlineText>();
        native_view.reserve_action::<StrikethroughText>();
        (native_view, scroll_view, text_view)
    }

    fn set_native_text(text_view: &Retained<AnyObject>, text: &str) {
        let string = NSString::from_str(text);
        // SAFETY: This is a live NSTextView on the main thread; NSString copies the input.
        unsafe {
            let _: () = msg_send![&**text_view, setString: &*string];
            let font_name = NSString::from_str("IBMPlexMono");
            let font: Option<Retained<AnyObject>> =
                msg_send![class!(NSFont), fontWithName: &*font_name, size: 16.0];
            if let Some(font) = font {
                let _: () = msg_send![&**text_view, setFont: &*font];
                let length = string.length();
                if length > 0 {
                    let range = NSRange::new(0, length);
                    let _: () = msg_send![&**text_view, setFont: &*font, range: range];
                    let white: Retained<AnyObject> = msg_send![class!(NSColor), whiteColor];
                    let _: () = msg_send![&**text_view, setTextColor: &*white, range: range];
                    let storage: Retained<AnyObject> = msg_send![&**text_view, textStorage];
                    let underline_key = NSString::from_str("NSUnderline");
                    let strike_key = NSString::from_str("NSStrikethrough");
                    let _: () =
                        msg_send![&*storage, removeAttribute: &*underline_key, range: range];
                    let _: () = msg_send![&*storage, removeAttribute: &*strike_key, range: range];
                    let _: () = msg_send![&**text_view, setSelectedRange: range];
                    let _: () = msg_send![&**text_view, alignLeft: &**text_view];
                    let _: () = msg_send![&**text_view, setSelectedRange: NSRange::new(0, 0)];
                }
                let typing_attributes: Retained<AnyObject> =
                    msg_send![&**text_view, typingAttributes];
                let mutable_attributes: Retained<AnyObject> =
                    msg_send![&*typing_attributes, mutableCopy];
                let font_key = NSString::from_str("NSFont");
                let color_key = NSString::from_str("NSColor");
                let underline_key = NSString::from_str("NSUnderline");
                let strike_key = NSString::from_str("NSStrikethrough");
                let white: Retained<AnyObject> = msg_send![class!(NSColor), whiteColor];
                let _: () = msg_send![
                    &*mutable_attributes,
                    setObject: &*font,
                    forKey: &*font_key
                ];
                let _: () = msg_send![
                    &*mutable_attributes,
                    setObject: &*white,
                    forKey: &*color_key
                ];
                let _: () = msg_send![&*mutable_attributes, removeObjectForKey: &*underline_key];
                let _: () = msg_send![&*mutable_attributes, removeObjectForKey: &*strike_key];
                let _: () = msg_send![&**text_view, setTypingAttributes: &*mutable_attributes];
            }
            let undo_manager: Option<Retained<AnyObject>> = msg_send![&**text_view, undoManager];
            if let Some(undo_manager) = undo_manager {
                let _: () = msg_send![&*undo_manager, removeAllActions];
            }
        }
    }

    fn set_native_note(text_view: &Retained<AnyObject>, text: &str, rich_text: Option<&[u8]>) {
        unsafe {
            let _: () = msg_send![&**text_view, setEditable: Bool::YES];
            let _: () = msg_send![&**text_view, setSelectable: Bool::YES];
        }
        if let Some(rtf) = rich_text.filter(|rtf| !rtf.is_empty()) {
            set_native_rtf(text_view, rtf);
        } else {
            set_native_text(text_view, text);
        }
    }

    fn set_native_rtf(text_view: &Retained<AnyObject>, rtf: &[u8]) {
        if rtf.is_empty() {
            return;
        }
        // SAFETY: NSTextView and NSData are used on GPUI's main thread; NSData copies the RTF bytes.
        unsafe {
            set_native_text(text_view, "");
            let data: Retained<AnyObject> =
                msg_send![class!(NSData), dataWithBytes: rtf.as_ptr(), length: rtf.len()];
            let _: () = msg_send![
                &**text_view,
                replaceCharactersInRange: NSRange::new(0, 0),
                withRTF: &*data
            ];

            let string: Retained<NSString> = msg_send![&**text_view, string];
            let length = string.length();
            if length > 0 {
                let white: Retained<AnyObject> = msg_send![class!(NSColor), whiteColor];
                let _: () = msg_send![
                    &**text_view,
                    setTextColor: &*white,
                    range: NSRange::new(0, length)
                ];
            }
            let undo_manager: Option<Retained<AnyObject>> = msg_send![&**text_view, undoManager];
            if let Some(undo_manager) = undo_manager {
                let _: () = msg_send![&*undo_manager, removeAllActions];
            }
        }
    }

    fn native_text(text_view: &Retained<AnyObject>) -> String {
        // SAFETY: NSTextView.string is a retained NSString and we read it on the main thread.
        let string: Retained<NSString> = unsafe { msg_send![&**text_view, string] };
        string.to_string()
    }

    fn native_rtf(text_view: &Retained<AnyObject>) -> Option<Vec<u8>> {
        // SAFETY: NSTextView owns the returned RTF data while the retained reference is alive.
        unsafe {
            let string: Retained<NSString> = msg_send![&**text_view, string];
            let data: Option<Retained<AnyObject>> = msg_send![
                &**text_view,
                RTFFromRange: NSRange::new(0, string.length())
            ];
            data.map(|data| {
                let length: usize = msg_send![&*data, length];
                let bytes: *const u8 = msg_send![&*data, bytes];
                if length == 0 || bytes.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(bytes, length).to_vec()
                }
            })
        }
    }

    fn read_format_toolbar_state(text_view: &Retained<AnyObject>) -> FormatToolbarState {
        let text = native_text(text_view);
        let selection: NSRange = unsafe { msg_send![&**text_view, selectedRange] };
        let alignment = read_alignment_states(text_view);
        FormatToolbarState {
            heading: read_heading_style(text_view),
            bold: read_font_trait_state(text_view, 0x02),
            italic: read_font_trait_state(text_view, 0x01),
            underline: read_underline_state(text_view),
            strikethrough: read_strikethrough_state(text_view),
            bullet_list: read_list_state(&text, selection, false),
            numbered_list: read_list_state(&text, selection, true),
            align_left: alignment[0],
            align_center: alignment[1],
            align_right: alignment[2],
        }
    }

    fn read_heading_style(text_view: &Retained<AnyObject>) -> HeadingStyle {
        let (selection, length) = selected_range(text_view);
        let font_key = NSString::from_str("NSFont");
        if selection.length == 0 {
            // The insertion point reports the style new text will receive.
            return unsafe {
                let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
                let font: Option<Retained<AnyObject>> =
                    msg_send![&*attributes, objectForKey: &*font_key];
                let font = font.or_else(|| msg_send![&**text_view, font]);
                font.map_or(HeadingStyle::Body, |font| {
                    let size: f64 = msg_send![&*font, pointSize];
                    heading_style_for_size(size)
                })
            };
        }

        let storage: Retained<AnyObject> = unsafe { msg_send![&**text_view, textStorage] };
        let end = selection
            .location
            .saturating_add(selection.length)
            .min(length);
        let mut position = selection.location.min(end);
        let mut style = None;
        while position < end {
            let mut effective_range = NSRange::default();
            let attributes: Retained<AnyObject> = unsafe {
                msg_send![
                    &*storage,
                    attributesAtIndex: position,
                    effectiveRange: &mut effective_range
                ]
            };
            let run_end = effective_range
                .location
                .saturating_add(effective_range.length)
                .min(end);
            if run_end <= position {
                break;
            }
            let run_style = unsafe {
                let font: Option<Retained<AnyObject>> =
                    msg_send![&*attributes, objectForKey: &*font_key];
                font.map_or(HeadingStyle::Body, |font| {
                    let size: f64 = msg_send![&*font, pointSize];
                    heading_style_for_size(size)
                })
            };
            if style.is_some_and(|first| first != run_style) {
                return HeadingStyle::Mixed;
            }
            style = Some(run_style);
            position = run_end;
        }
        style.unwrap_or(HeadingStyle::Body)
    }

    fn heading_style_for_size(size: f64) -> HeadingStyle {
        if (size - 16.0).abs() < 0.5 {
            HeadingStyle::Body
        } else {
            [
                (32.0, 1),
                (28.0, 2),
                (24.0, 3),
                (20.0, 4),
                (18.0, 5),
                (15.0, 6),
            ]
            .into_iter()
            .find_map(|(heading_size, level)| {
                ((size - heading_size).abs() < 0.5).then_some(HeadingStyle::Heading(level))
            })
            .unwrap_or(HeadingStyle::Body)
        }
    }

    fn selected_range(text_view: &Retained<AnyObject>) -> (NSRange, usize) {
        unsafe {
            let selection: NSRange = msg_send![&**text_view, selectedRange];
            let string: Retained<NSString> = msg_send![&**text_view, string];
            let length = string.length();
            let start = selection.location.min(length);
            let end = start.saturating_add(selection.length).min(length);
            (NSRange::new(start, end.saturating_sub(start)), length)
        }
    }

    fn range_toggle_state(
        text_view: &Retained<AnyObject>,
        range: NSRange,
        mut is_enabled: impl FnMut(&Retained<AnyObject>) -> bool,
    ) -> ToggleState {
        if range.length == 0 {
            return ToggleState::Off;
        }
        // SAFETY: The text storage and UTF-16 range belong to the live NSTextView.
        unsafe {
            let storage: Retained<AnyObject> = msg_send![&**text_view, textStorage];
            let end = range.location.saturating_add(range.length);
            let mut position = range.location;
            let mut saw_on = false;
            let mut saw_off = false;
            while position < end {
                let mut effective_range = NSRange::default();
                let attributes: Retained<AnyObject> = msg_send![
                    &*storage,
                    attributesAtIndex: position,
                    effectiveRange: &mut effective_range
                ];
                let run_end = effective_range
                    .location
                    .saturating_add(effective_range.length)
                    .min(end);
                if run_end <= position {
                    break;
                }
                if is_enabled(&attributes) {
                    saw_on = true;
                } else {
                    saw_off = true;
                }
                if saw_on && saw_off {
                    return ToggleState::Mixed;
                }
                position = run_end;
            }
            if saw_on {
                ToggleState::On
            } else {
                ToggleState::Off
            }
        }
    }

    fn font_has_trait(attributes: &Retained<AnyObject>, trait_mask: usize) -> bool {
        // SAFETY: Attributes contain NSFont objects supplied by AppKit.
        unsafe {
            let font_key = NSString::from_str("NSFont");
            let font: Option<Retained<AnyObject>> =
                msg_send![&**attributes, objectForKey: &*font_key];
            let Some(font) = font else {
                return false;
            };
            let manager: Retained<AnyObject> = msg_send![class!(NSFontManager), sharedFontManager];
            let traits: usize = msg_send![&*manager, traitsOfFont: &*font];
            traits & trait_mask != 0
        }
    }

    fn read_font_trait_state(text_view: &Retained<AnyObject>, trait_mask: usize) -> ToggleState {
        let (selection, _) = selected_range(text_view);
        if selection.length > 0 {
            return range_toggle_state(text_view, selection, |attributes| {
                font_has_trait(attributes, trait_mask)
            });
        }
        // A zero-length selection uses NSTextView's pending typing attributes, which
        // is what the next character will receive.
        unsafe {
            let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
            let font_key = NSString::from_str("NSFont");
            let font: Option<Retained<AnyObject>> =
                msg_send![&*attributes, objectForKey: &*font_key];
            let font = font.or_else(|| msg_send![&**text_view, font]);
            let Some(font) = font else {
                return ToggleState::Off;
            };
            let manager: Retained<AnyObject> = msg_send![class!(NSFontManager), sharedFontManager];
            let traits: usize = msg_send![&*manager, traitsOfFont: &*font];
            if traits & trait_mask != 0 {
                ToggleState::On
            } else {
                ToggleState::Off
            }
        }
    }

    fn has_underline(attributes: &Retained<AnyObject>) -> bool {
        // SAFETY: Underline values are NSNumber instances in AppKit attributed text.
        unsafe {
            let key = NSString::from_str("NSUnderline");
            let value: Option<Retained<AnyObject>> = msg_send![&**attributes, objectForKey: &*key];
            value.is_some_and(|value| {
                let raw: isize = msg_send![&*value, integerValue];
                raw != 0
            })
        }
    }

    fn read_underline_state(text_view: &Retained<AnyObject>) -> ToggleState {
        let (selection, _) = selected_range(text_view);
        if selection.length > 0 {
            return range_toggle_state(text_view, selection, has_underline);
        }
        unsafe {
            let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
            if has_underline(&attributes) {
                return ToggleState::On;
            }
            ToggleState::Off
        }
    }

    fn has_strikethrough(attributes: &Retained<AnyObject>) -> bool {
        unsafe {
            let key = NSString::from_str("NSStrikethrough");
            let value: Option<Retained<AnyObject>> = msg_send![&**attributes, objectForKey: &*key];
            value.is_some_and(|value| {
                let raw: isize = msg_send![&*value, integerValue];
                raw != 0
            })
        }
    }

    fn read_strikethrough_state(text_view: &Retained<AnyObject>) -> ToggleState {
        let (selection, _) = selected_range(text_view);
        if selection.length > 0 {
            return range_toggle_state(text_view, selection, has_strikethrough);
        }
        unsafe {
            let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
            if has_strikethrough(&attributes) {
                ToggleState::On
            } else {
                ToggleState::Off
            }
        }
    }

    fn set_strikethrough(text_view: &Retained<AnyObject>, enabled: bool) {
        let (selection, _) = selected_range(text_view);
        unsafe {
            let key = NSString::from_str("NSStrikethrough");
            if selection.length > 0 {
                let storage: Retained<AnyObject> = msg_send![&**text_view, textStorage];
                if enabled {
                    let value: Retained<AnyObject> =
                        msg_send![class!(NSNumber), numberWithInteger: 1isize];
                    let _: () = msg_send![
                        &*storage,
                        addAttribute: &*key,
                        value: &*value,
                        range: selection
                    ];
                } else {
                    let _: () = msg_send![&*storage, removeAttribute: &*key, range: selection];
                }
            } else {
                let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
                let mutable_attributes: Retained<AnyObject> = msg_send![&*attributes, mutableCopy];
                if enabled {
                    let value: Retained<AnyObject> =
                        msg_send![class!(NSNumber), numberWithInteger: 1isize];
                    let _: () = msg_send![
                        &*mutable_attributes,
                        setObject: &*value,
                        forKey: &*key
                    ];
                } else {
                    let _: () = msg_send![&*mutable_attributes, removeObjectForKey: &*key];
                }
                let _: () = msg_send![&**text_view, setTypingAttributes: &*mutable_attributes];
            }
        }
    }

    fn alignment_for_attributes(attributes: &Retained<AnyObject>) -> isize {
        unsafe {
            let key = NSString::from_str("NSParagraphStyle");
            let style: Option<Retained<AnyObject>> = msg_send![&**attributes, objectForKey: &*key];
            style.map_or(0, |style| msg_send![&*style, alignment])
        }
    }

    fn read_alignment_states(text_view: &Retained<AnyObject>) -> [ToggleState; 3] {
        let (selection, _) = selected_range(text_view);
        // The live NSTextView paragraph styles report left=0, center=1, right=2.
        let values = [0isize, 1isize, 2isize];
        std::array::from_fn(|index| {
            let alignment = values[index];
            if selection.length > 0 {
                range_toggle_state(text_view, selection, |attributes| {
                    alignment_for_attributes(attributes) == alignment
                })
            } else {
                unsafe {
                    let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
                    if alignment_for_attributes(&attributes) == alignment {
                        ToggleState::On
                    } else {
                        ToggleState::Off
                    }
                }
            }
        })
    }

    fn selected_line_texts(text: &str, selection: NSRange) -> Vec<&str> {
        let text_length = utf16_length(text);
        let start = selection.location.min(text_length);
        let end = start.saturating_add(selection.length).min(text_length);
        let first_byte = byte_offset_for_utf16(text, start);
        let last_position = if end > start { end - 1 } else { start };
        let last_byte = byte_offset_for_utf16(text, last_position);
        let first_line_start = text[..first_byte].rfind('\n').map_or(0, |index| index + 1);
        let last_line_start = text[..last_byte].rfind('\n').map_or(0, |index| index + 1);
        let last_line_end = text[last_line_start..]
            .find('\n')
            .map_or(text.len(), |index| last_line_start + index);
        text[first_line_start..last_line_end]
            .split('\n')
            .collect::<Vec<_>>()
    }

    fn read_list_state(text: &str, selection: NSRange, numbered: bool) -> ToggleState {
        let states = selected_line_texts(text, selection)
            .into_iter()
            .map(|line| {
                if numbered {
                    list_prefix_len(line, true).is_some()
                } else {
                    list_prefix_len(line, false).is_some()
                }
            })
            .collect::<Vec<_>>();
        toggle_state_from_bools(&states)
    }

    fn toggle_state_from_bools(states: &[bool]) -> ToggleState {
        if !states.is_empty() && states.iter().all(|state| *state) {
            ToggleState::On
        } else if states.iter().any(|state| *state) {
            ToggleState::Mixed
        } else {
            ToggleState::Off
        }
    }

    fn set_font_trait(text_view: &Retained<AnyObject>, trait_mask: usize, enabled: bool) {
        let (selection, length) = selected_range(text_view);
        // SAFETY: Font and text-storage APIs target the live NSTextView on the main thread.
        unsafe {
            let font_key = NSString::from_str("NSFont");
            let font_manager: Retained<AnyObject> =
                msg_send![class!(NSFontManager), sharedFontManager];
            if selection.length > 0 {
                let storage: Retained<AnyObject> = msg_send![&**text_view, textStorage];
                let end = selection
                    .location
                    .saturating_add(selection.length)
                    .min(length);
                let mut position = selection.location;
                while position < end {
                    let mut effective_range = NSRange::default();
                    let attributes: Retained<AnyObject> = msg_send![
                        &*storage,
                        attributesAtIndex: position,
                        effectiveRange: &mut effective_range
                    ];
                    let run_end = effective_range
                        .location
                        .saturating_add(effective_range.length)
                        .min(end);
                    if run_end <= position {
                        break;
                    }
                    let font: Option<Retained<AnyObject>> =
                        msg_send![&*attributes, objectForKey: &*font_key];
                    if let Some(font) = font {
                        let traits: usize = msg_send![&*font_manager, traitsOfFont: &*font];
                        let currently_enabled = traits & trait_mask != 0;
                        if currently_enabled != enabled {
                            let converted: Option<Retained<AnyObject>> = if enabled {
                                msg_send![
                                    &*font_manager,
                                    convertFont: &*font,
                                    toHaveTrait: trait_mask
                                ]
                            } else {
                                msg_send![
                                    &*font_manager,
                                    convertFont: &*font,
                                    toNotHaveTrait: trait_mask
                                ]
                            };
                            if let Some(converted) = converted {
                                let _: () = msg_send![
                                    &**text_view,
                                    setFont: &*converted,
                                    range: NSRange::new(position, run_end - position)
                                ];
                            }
                        }
                    }
                    position = run_end;
                }
            } else {
                let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
                let font: Option<Retained<AnyObject>> =
                    msg_send![&*attributes, objectForKey: &*font_key];
                let font = font.or_else(|| msg_send![&**text_view, font]);
                let Some(font) = font else {
                    return;
                };
                let traits: usize = msg_send![&*font_manager, traitsOfFont: &*font];
                if (traits & trait_mask != 0) != enabled {
                    let converted: Option<Retained<AnyObject>> = if enabled {
                        msg_send![&*font_manager, convertFont: &*font, toHaveTrait: trait_mask]
                    } else {
                        msg_send![&*font_manager, convertFont: &*font, toNotHaveTrait: trait_mask]
                    };
                    if let Some(converted) = converted {
                        let mutable_attributes: Retained<AnyObject> =
                            msg_send![&*attributes, mutableCopy];
                        let _: () = msg_send![
                            &*mutable_attributes,
                            setObject: &*converted,
                            forKey: &*font_key
                        ];
                        let _: () = msg_send![
                            &**text_view,
                            setTypingAttributes: &*mutable_attributes
                        ];
                    }
                }
            }
        }
    }

    fn set_underline(text_view: &Retained<AnyObject>, enabled: bool) {
        let (selection, _) = selected_range(text_view);
        // SAFETY: Underline attributes are written to the live NSTextView's attributed text.
        unsafe {
            let underline_key = NSString::from_str("NSUnderline");
            if selection.length > 0 {
                let storage: Retained<AnyObject> = msg_send![&**text_view, textStorage];
                if enabled {
                    let value: Retained<AnyObject> =
                        msg_send![class!(NSNumber), numberWithInteger: 1isize];
                    let _: () = msg_send![
                        &*storage,
                        addAttribute: &*underline_key,
                        value: &*value,
                        range: selection
                    ];
                } else {
                    let _: () = msg_send![
                        &*storage,
                        removeAttribute: &*underline_key,
                        range: selection
                    ];
                }
            } else {
                let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
                let mutable_attributes: Retained<AnyObject> = msg_send![&*attributes, mutableCopy];
                if enabled {
                    let value: Retained<AnyObject> =
                        msg_send![class!(NSNumber), numberWithInteger: 1isize];
                    let _: () = msg_send![
                        &*mutable_attributes,
                        setObject: &*value,
                        forKey: &*underline_key
                    ];
                } else {
                    let _: () =
                        msg_send![&*mutable_attributes, removeObjectForKey: &*underline_key];
                }
                let _: () = msg_send![&**text_view, setTypingAttributes: &*mutable_attributes];
            }
        }
    }

    fn set_font_size_for_range(text_view: &Retained<AnyObject>, range: NSRange, size: f64) {
        let end = range.location.saturating_add(range.length);
        let storage: Retained<AnyObject> = unsafe { msg_send![&**text_view, textStorage] };
        let font_key = NSString::from_str("NSFont");
        let default_name = NSString::from_str("IBMPlexMono");
        let mut position = range.location;

        while position < end {
            let mut effective_range = NSRange::default();
            let attributes: Retained<AnyObject> = unsafe {
                msg_send![
                    &*storage,
                    attributesAtIndex: position,
                    effectiveRange: &mut effective_range
                ]
            };
            let run_end = effective_range
                .location
                .saturating_add(effective_range.length)
                .min(end);
            if run_end <= position {
                break;
            }
            let font: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*attributes, objectForKey: &*font_key] };
            let sized_font: Option<Retained<AnyObject>> = if let Some(font) = font {
                unsafe { msg_send![&*font, fontWithSize: size] }
            } else {
                unsafe { msg_send![class!(NSFont), fontWithName: &*default_name, size: size] }
            };
            if let Some(font) = sized_font {
                unsafe {
                    let _: () = msg_send![
                        &**text_view,
                        setFont: &*font,
                        range: NSRange::new(position, run_end - position)
                    ];
                }
            }
            position = run_end;
        }
    }

    fn set_typing_font_size(text_view: &Retained<AnyObject>, size: f64) {
        let font_key = NSString::from_str("NSFont");
        let default_name = NSString::from_str("IBMPlexMono");
        // SAFETY: NSTextView typing attributes and bundled fonts are accessed on AppKit's main thread.
        unsafe {
            let attributes: Retained<AnyObject> = msg_send![&**text_view, typingAttributes];
            let font: Option<Retained<AnyObject>> =
                msg_send![&*attributes, objectForKey: &*font_key];
            let resized: Option<Retained<AnyObject>> = if let Some(font) = font {
                msg_send![&*font, fontWithSize: size]
            } else {
                msg_send![class!(NSFont), fontWithName: &*default_name, size: size]
            };
            if let Some(font) = resized {
                let mutable_attributes: Retained<AnyObject> = msg_send![&*attributes, mutableCopy];
                let _: () = msg_send![
                    &*mutable_attributes,
                    setObject: &*font,
                    forKey: &*font_key
                ];
                let _: () = msg_send![&**text_view, setTypingAttributes: &*mutable_attributes];
            }
        }
    }

    fn set_heading_style(text_view: &Retained<AnyObject>, level: Option<u8>) {
        let text = native_text(text_view);
        let (selection, text_length) = selected_range(text_view);
        let start_offset = selection.location.min(text_length);
        let end_offset = start_offset
            .saturating_add(selection.length)
            .min(text_length);
        let first_byte = byte_offset_for_utf16(&text, start_offset);
        let last_byte = byte_offset_for_utf16(
            &text,
            if end_offset > start_offset {
                end_offset - 1
            } else {
                start_offset
            },
        );
        let first_line_start = text[..first_byte].rfind('\n').map_or(0, |index| index + 1);
        let last_line_start = text[..last_byte].rfind('\n').map_or(0, |index| index + 1);
        let last_line_end = text[last_line_start..]
            .find('\n')
            .map_or(text.len(), |index| last_line_start + index + 1);
        let range = NSRange::new(
            utf16_length(&text[..first_line_start]),
            utf16_length(&text[first_line_start..last_line_end]),
        );
        if range.length > 0 {
            set_font_size_for_range(text_view, range, heading_font_size(level));
        }
        set_typing_font_size(text_view, heading_font_size(level));
        unsafe {
            let _: () = msg_send![&**text_view, setSelectedRange: selection];
        }
    }

    fn heading_font_size(level: Option<u8>) -> f64 {
        match level {
            Some(1) => 32.0,
            Some(2) => 28.0,
            Some(3) => 24.0,
            Some(4) => 20.0,
            Some(5) => 18.0,
            Some(6) => 15.0,
            _ => 16.0,
        }
    }

    fn translate_selection(position: usize, edits: &[(NSRange, String)]) -> usize {
        let mut shift = 0isize;
        for (range, replacement) in edits {
            let new_length = utf16_length(replacement);
            let old_end = range.location.saturating_add(range.length);
            if position >= old_end {
                shift += new_length as isize - range.length as isize;
            } else if position >= range.location {
                return range
                    .location
                    .saturating_add_signed(shift)
                    .saturating_add(new_length);
            } else {
                break;
            }
        }
        position.saturating_add_signed(shift)
    }

    fn set_list_prefix(text_view: &Retained<AnyObject>, numbered: bool, enabled: bool) {
        let text = native_text(text_view);
        let (selection, _) = selected_range(text_view);
        let text_length = utf16_length(&text);
        let start_offset = selection.location.min(text_length);
        let end_offset = start_offset
            .saturating_add(selection.length)
            .min(text_length);
        let start_byte = byte_offset_for_utf16(&text, start_offset);
        let last_byte = byte_offset_for_utf16(
            &text,
            if end_offset > start_offset {
                end_offset - 1
            } else {
                start_offset
            },
        );
        let first_line_start = text[..start_byte].rfind('\n').map_or(0, |index| index + 1);
        let last_line_start = text[..last_byte].rfind('\n').map_or(0, |index| index + 1);
        let last_line_end = text[last_line_start..]
            .find('\n')
            .map_or(text.len(), |index| last_line_start + index + 1);
        let old_segment = &text[first_line_start..last_line_end];
        let lines = old_segment.split_inclusive('\n').collect::<Vec<_>>();
        let mut counter = 1usize;
        let mut operations = Vec::<(NSRange, String)>::new();
        let mut byte_cursor = 0usize;

        for line in lines {
            let (content, newline) = line
                .strip_suffix('\n')
                .map_or((line, ""), |content| (content, "\n"));
            let existing_prefix_len = list_prefix_len(content, false)
                .or_else(|| list_prefix_len(content, true))
                .unwrap_or(0);
            let old_prefix = &content[..existing_prefix_len];
            let replacement_prefix = if enabled {
                if numbered {
                    let prefix = format!("{counter}. ");
                    counter += 1;
                    prefix
                } else {
                    "• ".to_string()
                }
            } else if list_prefix_len(content, numbered).is_some() {
                String::new()
            } else {
                old_prefix.to_string()
            };
            if old_prefix != replacement_prefix {
                let line_start = first_line_start + byte_cursor;
                operations.push((
                    NSRange::new(utf16_length(&text[..line_start]), utf16_length(old_prefix)),
                    replacement_prefix,
                ));
            }
            byte_cursor += line.len();
            let _ = newline;
        }

        if old_segment.is_empty() && enabled {
            let prefix = if numbered { "1. " } else { "• " };
            operations.push((
                NSRange::new(utf16_length(&text[..first_line_start]), 0),
                prefix.to_string(),
            ));
        }
        if operations.is_empty() {
            return;
        }

        let selection_start = selection.location.min(text_length);
        let selection_end = selection_start
            .saturating_add(selection.length)
            .min(text_length);
        let adjusted_start = translate_selection(selection_start, &operations);
        let adjusted_end = translate_selection(selection_end, &operations);
        // SAFETY: Prefix edits and selection use the NSTextView's UTF-16 indexing.
        unsafe {
            for (range, prefix) in operations.iter().rev() {
                let replacement = NSString::from_str(prefix);
                let _: () = msg_send![
                    &**text_view,
                    replaceCharactersInRange: *range,
                    withString: &*replacement
                ];
            }
            let _: () = msg_send![
                &**text_view,
                setSelectedRange: NSRange::new(
                    adjusted_start,
                    adjusted_end.saturating_sub(adjusted_start),
                )
            ];
        }
    }

    fn continue_text_list(
        previous: &str,
        current: &str,
        selection: NSRange,
    ) -> Option<TextListEdit> {
        let mut common = 0usize;
        for ((left_index, left), (right_index, right)) in
            previous.char_indices().zip(current.char_indices())
        {
            if left != right {
                break;
            }
            common = left_index + left.len_utf8();
            debug_assert_eq!(common, right_index + right.len_utf8());
        }
        let max_suffix = previous
            .len()
            .saturating_sub(common)
            .min(current.len().saturating_sub(common));
        let mut suffix = 0usize;
        for (left, right) in previous[previous.len() - max_suffix..]
            .chars()
            .rev()
            .zip(current[current.len() - max_suffix..].chars().rev())
        {
            if left != right {
                break;
            }
            suffix += left.len_utf8();
        }
        let inserted = &current[common..current.len().saturating_sub(suffix)];
        let newline_in_insert = inserted.find('\n')?;
        let newline_byte = common + newline_in_insert;
        let line_start = current[..newline_byte]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        let line = &current[line_start..newline_byte];
        let prefix_len = list_prefix_len(line, false).or_else(|| list_prefix_len(line, true))?;
        let prefix = &line[..prefix_len];
        let content = &line[prefix_len..];

        if content.trim().is_empty() {
            let line_start_utf16 = utf16_length(&current[..line_start]);
            let prefix_utf16 = utf16_length(prefix);
            let adjusted_selection = if selection.location >= line_start_utf16 + prefix_utf16 {
                NSRange::new(selection.location - prefix_utf16, selection.length)
            } else {
                selection
            };
            return Some(TextListEdit {
                range: NSRange::new(line_start_utf16, prefix_utf16),
                replacement: String::new(),
                selection: adjusted_selection,
            });
        }

        let next_prefix = if prefix.ends_with(". ") {
            let number = prefix[..prefix.len() - 2].parse::<usize>().ok()? + 1;
            format!("{number}. ")
        } else {
            "• ".to_string()
        };
        let next_line_start = newline_byte + 1;
        if current[next_line_start..].starts_with(&next_prefix) {
            return None;
        }
        let insertion_location = utf16_length(&current[..next_line_start]);
        let prefix_length = utf16_length(&next_prefix);
        let adjusted_selection = if selection.location >= insertion_location {
            NSRange::new(selection.location + prefix_length, selection.length)
        } else {
            selection
        };
        Some(TextListEdit {
            range: NSRange::new(insertion_location, 0),
            replacement: next_prefix,
            selection: adjusted_selection,
        })
    }

    fn replace_text_range(
        text_view: &Retained<AnyObject>,
        range: NSRange,
        replacement: &str,
        selection: NSRange,
    ) {
        let replacement = NSString::from_str(replacement);
        unsafe {
            let _: () = msg_send![
                &**text_view,
                replaceCharactersInRange: range,
                withString: &*replacement
            ];
            let _: () = msg_send![&**text_view, setSelectedRange: selection];
        }
    }

    fn list_prefix_len(line: &str, numbered: bool) -> Option<usize> {
        if numbered {
            let digits = line.bytes().take_while(u8::is_ascii_digit).count();
            (digits > 0 && line.as_bytes().get(digits..digits + 2) == Some(b". "))
                .then_some(digits + 2)
        } else if line.starts_with("• ") {
            Some("• ".len())
        } else if line.starts_with("- ") || line.starts_with("* ") {
            Some(2)
        } else {
            None
        }
    }

    fn utf16_length(text: &str) -> usize {
        text.encode_utf16().count()
    }

    fn byte_offset_for_utf16(text: &str, offset: usize) -> usize {
        let mut units = 0usize;
        for (index, character) in text.char_indices() {
            if units >= offset {
                return index;
            }
            let next_units = units + character.len_utf16();
            if offset < next_units {
                return index;
            }
            units = next_units;
        }
        text.len()
    }

    fn note_has_unsaved_changes(note: &Note) -> bool {
        note.path.is_none()
            || note.baseline_text.as_deref() != Some(note.text.as_str())
            || note.rich_text.as_deref() != note.baseline_rich_text.as_deref()
    }

    fn is_rtf_path(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rtf"))
    }

    fn default_save_extension(note: &Note) -> &'static str {
        if note.path.as_deref().is_some_and(is_rtf_path)
            || note.rich_text.as_deref().is_some_and(|rtf| !rtf.is_empty())
        {
            "rtf"
        } else {
            "txt"
        }
    }

    fn is_supported_note_path(path: &Path) -> bool {
        is_rtf_path(path)
            || matches!(
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("txt" | "md" | "markdown")
            )
    }

    fn read_note_contents(
        path: &Path,
        text_view: &Retained<AnyObject>,
    ) -> io::Result<(String, Vec<u8>, Option<Vec<u8>>)> {
        let raw_contents = fs::read(path)?;
        if is_rtf_path(path) {
            if !raw_contents.starts_with(b"{\\rtf") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the selected file is not valid Rich Text Format",
                ));
            }
            set_native_rtf(text_view, &raw_contents);
            let text = native_text(text_view);
            let rich_text = native_rtf(text_view).or_else(|| Some(raw_contents.clone()));
            return Ok((text, raw_contents, rich_text));
        }
        let raw_text = String::from_utf8(raw_contents.clone())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok((raw_text, raw_contents, None))
    }

    fn baseline_for_contents(path: &Path, contents: &[u8]) -> String {
        if is_rtf_path(path) {
            format!("rtfhex:{}", encode_hex(contents))
        } else {
            String::from_utf8_lossy(contents).into_owned()
        }
    }

    fn baseline_matches(path: &Path, contents: &[u8], baseline: Option<&str>) -> bool {
        let Some(baseline) = baseline else {
            return false;
        };
        if is_rtf_path(path) {
            baseline.strip_prefix("rtfhex:") == Some(encode_hex(contents).as_str())
        } else {
            std::str::from_utf8(contents).is_ok_and(|contents| contents == baseline)
        }
    }

    fn encode_hex(contents: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut encoded = String::with_capacity(contents.len() * 2);
        for byte in contents {
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 0x0f) as usize] as char);
        }
        encoded
    }

    fn pads_directory() -> Option<PathBuf> {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Documents").join("Pads"))
    }

    fn prepare_pads_directory() -> Option<PathBuf> {
        let directory = pads_directory()?;
        match fs::create_dir_all(&directory) {
            Ok(()) => Some(directory),
            Err(error) => {
                eprintln!("Pad could not prepare its Documents/Pads folder: {error}");
                None
            }
        }
    }

    fn data_path() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from).map(|home| {
            home.join("Library")
                .join("Application Support")
                .join("Pad")
                .join("notes.json")
        })
    }

    fn load_data(path: &Path) -> (PadData, bool, Option<String>) {
        match fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<PadData>(&bytes) {
                Ok(mut data) => {
                    data.normalize();
                    (data, true, None)
                }
                Err(error) => (
                    PadData::blank(),
                    false,
                    Some(format!("Pad could not read local autosave data: {error}")),
                ),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (PadData::blank(), true, None),
            Err(error) => (
                PadData::blank(),
                false,
                Some(format!("Pad could not read local autosave data: {error}")),
            ),
        }
    }

    fn atomic_write(path: &Path, bytes: &[u8], create_parent: bool) -> io::Result<()> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "file has no parent folder")
        })?;
        if create_parent {
            fs::create_dir_all(parent)?;
        }
        if let Ok(metadata) = fs::symlink_metadata(path) {
            if metadata.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "refusing to replace a symbolic link",
                ));
            }
        }

        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("note");
        let mut temp_path = None;
        let mut file = None;
        for _ in 0..8 {
            let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate =
                parent.join(format!(".{name}.pad-{}-{counter}.tmp", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(created) => {
                    temp_path = Some(candidate);
                    file = Some(created);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        let temp_path = temp_path.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not allocate a temporary save file",
            )
        })?;
        let mut file = file.expect("temporary file exists when its path exists");

        let result = (|| {
            if let Ok(metadata) = fs::metadata(path) {
                file.set_permissions(metadata.permissions())?;
            }
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_path, path)?;
            if let Ok(directory) = File::open(parent) {
                let _ = directory.sync_all();
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp_path);
        }
        result
    }

    fn atomic_create_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "file has no parent folder")
        })?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("note");
        let mut temp_path = None;
        let mut file = None;
        for _ in 0..8 {
            let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate =
                parent.join(format!(".{name}.pad-{}-{counter}.tmp", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(created) => {
                    temp_path = Some(candidate);
                    file = Some(created);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        let temp_path = temp_path.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not allocate a temporary save file",
            )
        })?;
        let mut file = file.expect("temporary file exists when its path exists");
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::hard_link(&temp_path, path)?;
            fs::remove_file(&temp_path)?;
            if let Ok(directory) = File::open(parent) {
                let _ = directory.sync_all();
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp_path);
        }
        result
    }

    fn normalize_newlines(text: &str) -> String {
        text.replace("\r\n", "\n").replace('\r', "\n")
    }

    fn setup_menus(cx: &mut App) {
        cx.set_menus([
            Menu::new("Pad").items([
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Quit Pad", QuitPad),
            ]),
            Menu::new("File").items([
                MenuItem::action("New Note", NewNote),
                MenuItem::action("Open…", OpenNote),
                MenuItem::separator(),
                MenuItem::action("Save", SaveNote),
                MenuItem::action("Save As…", SaveNoteAs),
                MenuItem::separator(),
                MenuItem::action("Previous Note", PreviousNote),
                MenuItem::action("Next Note", NextNote),
            ]),
            Menu::new("Edit").items([
                MenuItem::os_action("Undo", UndoText, OsAction::Undo),
                MenuItem::os_action("Redo", RedoText, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", CutText, OsAction::Cut),
                MenuItem::os_action("Copy", CopyText, OsAction::Copy),
                MenuItem::os_action("Paste", PasteText, OsAction::Paste),
                MenuItem::separator(),
                MenuItem::os_action("Select All", SelectAllText, OsAction::SelectAll),
            ]),
        ]);
        cx.bind_keys([
            KeyBinding::new("cmd-n", NewNote, None),
            KeyBinding::new("cmd-o", OpenNote, Some("Pad")),
            KeyBinding::new("cmd-s", SaveNote, Some("Pad")),
            KeyBinding::new("cmd-shift-s", SaveNoteAs, Some("Pad")),
            KeyBinding::new("ctrl-shift-tab", PreviousNote, Some("Pad")),
            KeyBinding::new("ctrl-tab", NextNote, Some("Pad")),
            KeyBinding::new("cmd-q", QuitPad, Some("Pad")),
            KeyBinding::new("cmd-z", UndoText, None),
            KeyBinding::new("cmd-shift-z", RedoText, None),
            KeyBinding::new("cmd-x", CutText, None),
            KeyBinding::new("cmd-c", CopyText, None),
            KeyBinding::new("cmd-v", PasteText, None),
            KeyBinding::new("cmd-a", SelectAllText, None),
            KeyBinding::new("cmd-b", BoldText, None),
            KeyBinding::new("cmd-i", ItalicText, None),
            KeyBinding::new("cmd-u", UnderlineText, None),
            KeyBinding::new("cmd-shift-x", StrikethroughText, None),
        ]);
    }

    pub fn run() {
        application().run(|cx: &mut App| {
            cx.text_system()
                .add_fonts(vec![
                    Cow::Borrowed(
                        include_bytes!("../resources/IBMPlexMono-Regular.ttf").as_slice(),
                    ),
                    Cow::Borrowed(include_bytes!("../resources/IBMPlexMono-Italic.ttf").as_slice()),
                    Cow::Borrowed(include_bytes!("../resources/IBMPlexMono-Bold.ttf").as_slice()),
                    Cow::Borrowed(
                        include_bytes!("../resources/IBMPlexMono-BoldItalic.ttf").as_slice(),
                    ),
                ])
                .expect("Pad must load its bundled IBM Plex Mono UI fonts");
            setup_menus(cx);
            let bounds = Bounds::centered(None, size(px(900.0), px(700.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Pad".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| PadView::new(window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    }
}

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
}
