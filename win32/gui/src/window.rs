//! The main window
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use crate::command::{self, Value};
use crate::image;
use crate::options::{Kind, Opt, Text, Tool};
use crate::process::{self, Running, wide};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const IMAGE: i32 = 100;
const BROWSE: i32 = 101;
const TABS: i32 = 102;
const COMMAND: i32 = 103;
const RUN: i32 = 104;
const STOP: i32 = 105;
const RESET: i32 = 106;
const STATUS: i32 = 107;
const YES: i32 = 108;
const NO: i32 = 109;
const LOG: i32 = 110;
const NEW_SIZE: i32 = 120;
const NEW_UNIT: i32 = 121;
const NEW_CREATE: i32 = 122;
const MENU_OPEN: i32 = 201;
const MENU_SAVE: i32 = 202;
const MENU_EXIT: i32 = 203;
const MENU_MKFS_OPTIONS: i32 = 211;
const MENU_MKFS_VERSION: i32 = 212;
const MENU_FSCK_OPTIONS: i32 = 213;
const MENU_FSCK_VERSION: i32 = 214;
const MENU_ABOUT: i32 = 215;
/// Fields of the pages, one block of numbers for each page
const FIELDS: i32 = 1000;

const POLL_TIMER: usize = 1;
const PREVIEW_TIMER: usize = 2;

/// The question of fsck.f2fs ends with this.
const QUESTION: &[u8] = b"[Y/N] ";
/// Characters that stay in the output field. Saving always gives all of it.
const LOG_LIMIT: i32 = 2_000_000;

const UNITS: [(&str, u64); 3] = [("MiB", 1 << 20), ("GiB", 1 << 30), ("TiB", 1 << 40)];

struct Row {
    option: &'static Opt,
    label: HWND,
    fields: Vec<HWND>,
}

struct Section {
    column: usize,
    frame: HWND,
    rows: Vec<Row>,
}

/// Fields for an image file that does not exist yet
struct NewImage {
    frame: HWND,
    label: HWND,
    size: HWND,
    unit: HWND,
    create: HWND,
}

struct Page {
    tool: Tool,
    window: HWND,
    new_image: Option<NewImage>,
    sections: Vec<Section>,
    extra_label: HWND,
    extra: HWND,
    scroll: Cell<i32>,
    height: Cell<i32>,
}

struct Job {
    running: Running,
    /// None if it only shows its options or version
    tool: Option<Tool>,
    started: Instant,
    asking: bool,
    stopped: bool,
}

struct Prepared {
    folder: Option<PathBuf>,
    words: Vec<String>,
}

struct App {
    main: HWND,
    image_label: HWND,
    image: HWND,
    browse: HWND,
    tabs: HWND,
    pages: [Page; 2],
    command_label: HWND,
    command: HWND,
    run: HWND,
    stop: HWND,
    reset: HWND,
    progress: HWND,
    status: HWND,
    yes: HWND,
    no: HWND,
    log: HWND,
    tips: HWND,
    fonts: Cell<[HFONT; 2]>,
    focus: Cell<HWND>,
    job: RefCell<Option<Job>>,
    output: RefCell<Vec<u8>>,
    /// How much of the output is in its field
    shown: Cell<usize>,
}

thread_local! {
    static APP: OnceCell<&'static App> = const { OnceCell::new() };
}

fn app() -> Option<&'static App> {
    APP.with(|app| app.get().copied())
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { SendMessageW(window, message, wparam, lparam) }
}

fn send_text(window: HWND, message: u32, wparam: usize, text: &str) -> isize {
    send(window, message, wparam, wide(text).as_ptr() as isize)
}

fn text_of(window: HWND) -> String {
    unsafe {
        let mut buffer = vec![0; GetWindowTextLengthW(window) as usize + 1];
        let length = GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..length as usize])
    }
}

fn set_text(window: HWND, text: &str) {
    if text_of(window) != text {
        unsafe { SetWindowTextW(window, wide(text).as_ptr()) };
    }
}

fn show(window: HWND, visible: bool) {
    unsafe { ShowWindow(window, if visible { SW_SHOWNA } else { SW_HIDE }) };
}

fn enable(window: HWND, enabled: bool) {
    unsafe { EnableWindow(window, enabled as i32) };
}

fn client_size(window: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe { GetClientRect(window, &mut rect) };
    (rect.right, rect.bottom)
}

fn message(owner: HWND, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), w!("F2FS Tools"), style) }
}

/// Makes controls. The first one of a label and its field is the label, which is
/// where screen readers take the name of the field from.
struct Maker {
    tips: HWND,
    id: i32,
}

impl Maker {
    fn control(
        &mut self,
        parent: HWND,
        class: *const u16,
        text: &str,
        style: u32,
        id: i32,
    ) -> HWND {
        let sunken = class == WC_EDITW || class == WC_LISTBOXW;
        unsafe {
            CreateWindowExW(
                if sunken { WS_EX_CLIENTEDGE } else { 0 },
                class,
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                parent,
                id as usize as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        }
    }

    fn next(&mut self, parent: HWND, class: *const u16, text: &str, style: u32) -> HWND {
        self.id += 1;
        self.control(parent, class, text, style, self.id)
    }

    fn label(&mut self, parent: HWND, text: &str) -> HWND {
        self.control(
            parent,
            WC_STATICW,
            text,
            SS_NOTIFY | SS_NOPREFIX | SS_CENTERIMAGE | SS_ENDELLIPSIS,
            0,
        )
    }

    fn edit(&mut self, parent: HWND) -> HWND {
        self.next(parent, WC_EDITW, "", WS_TABSTOP | ES_AUTOHSCROLL as u32)
    }

    fn combo(&mut self, parent: HWND, entries: impl Iterator<Item = &'static str>) -> HWND {
        let combo = self.next(
            parent,
            WC_COMBOBOXW,
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        for entry in entries {
            send_text(combo, CB_ADDSTRING, 0, entry);
        }
        send(combo, CB_SETCURSEL, 0, 0);
        combo
    }

    fn check(&mut self, parent: HWND, text: &str) -> HWND {
        self.next(
            parent,
            WC_BUTTONW,
            text,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        )
    }

    fn button(&mut self, parent: HWND, text: &str) -> HWND {
        self.next(parent, WC_BUTTONW, text, WS_TABSTOP)
    }

    fn frame(&mut self, parent: HWND, text: &str) -> HWND {
        self.control(parent, WC_BUTTONW, text, BS_GROUPBOX as u32, 0)
    }

    fn tip(&self, control: HWND, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut text = wide(text);
        let tool = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: unsafe { GetParent(control) },
            uId: control as usize,
            lpszText: text.as_mut_ptr(),
            ..Default::default()
        };
        send(self.tips, TTM_ADDTOOLW, 0, &raw const tool as isize);
    }

    fn row(&mut self, parent: HWND, option: &'static Opt) -> Row {
        let title = option.title();
        let mut label = null_mut();
        let fields = match &option.kind {
            Kind::Flag => vec![self.check(parent, &title)],
            Kind::Field(_) | Kind::Sectors => {
                label = self.label(parent, &title);
                vec![self.edit(parent)]
            }
            Kind::Choice(entries) => {
                label = self.label(parent, &title);
                vec![self.combo(parent, entries.iter().map(|entry| entry.1.get()))]
            }
            Kind::Features(names) => names.iter().map(|name| self.check(parent, name)).collect(),
            Kind::Files => vec![
                self.next(
                    parent,
                    WC_LISTBOXW,
                    "",
                    WS_TABSTOP | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
                ),
                self.button(parent, Text("Add…", "추가…").get()),
                self.button(parent, Text("Add as alias…", "별칭으로 추가…").get()),
                self.button(parent, Text("Remove", "빼기").get()),
            ],
        };
        for &control in fields
            .iter()
            .chain([&label])
            .filter(|control| !control.is_null())
        {
            self.tip(control, option.tip.get());
            enable(control, option.missing.is_none());
        }
        Row {
            option,
            label,
            fields,
        }
    }

    fn page(&mut self, main: HWND, tool: Tool) -> Page {
        // Without WS_CLIPCHILDREN, as group boxes do not paint what is inside.
        let window = self.control(main, w!("F2fsPage"), "", WS_VSCROLL, 0);
        unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, WS_EX_CONTROLPARENT as isize) };
        self.id = NEW_SIZE - 1;
        let new_image = (tool == Tool::Mkfs).then(|| {
            let new_image = NewImage {
                frame: self.frame(window, Text("New image file", "새 이미지 파일").get()),
                label: self.label(window, Text("Size", "크기").get()),
                size: self.edit(window),
                unit: self.combo(window, UNITS.iter().map(|unit| unit.0)),
                create: self.button(window, Text("Create…", "만들기…").get()),
            };
            let tip = Text("mkfs.f2fs formats an existing file. This makes one that takes no space until it is used.",
                "mkfs.f2fs는 이미 있는 파일을 포맷합니다. 실제로 쓰기 전에는 공간을 차지하지 않는 파일을 만듭니다.");
            self.tip(new_image.create, tip.get());
            set_text(new_image.size, "1024");
            new_image
        });
        self.id = FIELDS * (tool as i32 + 1);
        let sections = tool
            .sections()
            .iter()
            .map(|section| Section {
                column: section.column,
                frame: self.frame(window, section.title.get()),
                rows: section
                    .options
                    .iter()
                    .map(|option| self.row(window, option))
                    .collect(),
            })
            .collect();
        let extra_label = self.label(window, Text("Other arguments", "그 밖의 인수").get());
        let extra = self.edit(window);
        let tip = Text(
            "Added to the command line as they are.",
            "명령줄에 그대로 덧붙입니다.",
        );
        self.tip(extra_label, tip.get());
        self.tip(extra, tip.get());
        Page {
            tool,
            window,
            new_image,
            sections,
            extra_label,
            extra,
            scroll: Cell::new(0),
            height: Cell::new(0),
        }
    }
}

impl Row {
    fn value(&self) -> Value {
        let on = |field: &HWND| send(*field, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
        match self.option.kind {
            Kind::Flag => Value::Flag(on(&self.fields[0])),
            Kind::Field(_) | Kind::Sectors => Value::Text(text_of(self.fields[0])),
            Kind::Choice(_) => {
                Value::Choice(send(self.fields[0], CB_GETCURSEL, 0, 0).max(0) as usize)
            }
            Kind::Features(_) => Value::Features(self.fields.iter().map(on).collect()),
            Kind::Files => Value::Files(self.files()),
        }
    }

    fn files(&self) -> Vec<String> {
        let list = self.fields[0];
        (0..send(list, LB_GETCOUNT, 0, 0) as usize)
            .map(|index| {
                let mut buffer = vec![0u16; send(list, LB_GETTEXTLEN, index, 0) as usize + 1];
                let length = send(list, LB_GETTEXT, index, buffer.as_mut_ptr() as isize);
                String::from_utf16_lossy(&buffer[..length as usize])
            })
            .collect()
    }

    fn clear(&self) {
        for &field in &self.fields {
            match self.option.kind {
                Kind::Flag | Kind::Features(_) => {
                    send(field, BM_SETCHECK, BST_UNCHECKED as usize, 0)
                }
                Kind::Field(_) | Kind::Sectors => send_text(field, WM_SETTEXT, 0, ""),
                Kind::Choice(_) => send(field, CB_SETCURSEL, 0, 0),
                Kind::Files if field == self.fields[0] => send(field, LB_RESETCONTENT, 0, 0),
                Kind::Files => 0,
            };
        }
    }
}

impl Page {
    fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sections.iter().flat_map(|section| &section.rows)
    }

    /// Features that do not work on their own
    fn complete_features(&self, changed: HWND) {
        let Some((names, row, index)) = self.rows().find_map(|row| match row.option.kind {
            Kind::Features(names) => row
                .fields
                .iter()
                .position(|field| *field == changed)
                .map(|index| (names, row, index)),
            _ => None,
        }) else {
            return;
        };
        if send(changed, BM_GETCHECK, 0, 0) != BST_CHECKED as isize {
            return;
        }
        match names[index] {
            "project_quota"
            | "inode_checksum"
            | "flexible_inline_xattr"
            | "inode_crtime"
            | "compression" => {
                let extra_attr = names.iter().position(|name| *name == "extra_attr").unwrap();
                send(row.fields[extra_attr], BM_SETCHECK, BST_CHECKED as usize, 0);
            }
            "casefold" => {
                let encoding = self
                    .rows()
                    .find(|row| row.option.flags == ["-C"])
                    .unwrap()
                    .fields[0];
                if send(encoding, CB_GETCURSEL, 0, 0) == 0 {
                    send(encoding, CB_SETCURSEL, 1, 0);
                }
            }
            _ => {}
        }
    }

    /// Places the controls and notes how high they are together.
    fn arrange(&self, dpi: i32) {
        let s = |size: i32| size * dpi / 96;
        let (width, _) = client_size(self.window);
        let gap = s(10);
        let column_width = (width - 3 * gap) / 2;
        let line = s(27);
        let field_height = s(23);
        let top = -self.scroll.get();
        let mut bottom = [top + gap / 2; 2];
        let place = |window: HWND, x: i32, y: i32, width: i32, height: i32| unsafe {
            SetWindowPos(
                window,
                null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        };

        if let Some(new) = &self.new_image {
            let (x, y) = (gap, bottom[0]);
            let inner = y + s(20);
            let label_width = (column_width - s(20)) * 48 / 100;
            let mut left = x + s(10);
            place(new.label, left, inner, label_width - s(6), field_height);
            left += label_width;
            let rest = x + column_width - s(10) - left;
            place(new.size, left, inner, rest * 30 / 100, field_height);
            place(
                new.unit,
                left + rest * 33 / 100,
                inner,
                rest * 27 / 100,
                s(200),
            );
            place(
                new.create,
                left + rest * 63 / 100,
                inner - s(1),
                rest - rest * 63 / 100,
                field_height + s(2),
            );
            let height = s(20) + line + s(6);
            place(new.frame, x, y, column_width, height);
            bottom[0] += height + s(4);
        }

        for section in &self.sections {
            let x = gap + section.column as i32 * (column_width + gap);
            let left = x + s(10);
            let inner_width = column_width - s(20);
            let start = bottom[section.column];
            let mut y = start + s(20);
            let mut flags = 0;
            for row in &section.rows {
                if !matches!(row.option.kind, Kind::Flag) && flags % 2 == 1 {
                    flags = 0;
                    y += line - s(3);
                }
                match row.option.kind {
                    // Two next to each other
                    Kind::Flag => {
                        place(
                            row.fields[0],
                            left + flags % 2 * (inner_width / 2),
                            y,
                            inner_width / 2 - s(4),
                            s(22),
                        );
                        flags += 1;
                        if flags % 2 == 0 {
                            y += line - s(3);
                        }
                    }
                    Kind::Field(_) | Kind::Choice(_) | Kind::Sectors => {
                        let label_width = inner_width * 48 / 100;
                        let height = if matches!(row.option.kind, Kind::Choice(_)) {
                            s(300)
                        } else {
                            field_height
                        };
                        place(row.label, left, y, label_width - s(6), field_height);
                        place(
                            row.fields[0],
                            left + label_width,
                            y,
                            inner_width - label_width,
                            height,
                        );
                        y += line;
                    }
                    Kind::Features(_) => {
                        let columns = if inner_width < s(440) { 2 } else { 3 };
                        let cell = inner_width / columns;
                        for (index, field) in row.fields.iter().enumerate() {
                            let (across, down) = (index as i32 % columns, index as i32 / columns);
                            place(
                                *field,
                                left + across * cell,
                                y + down * s(22),
                                cell - s(2),
                                s(22),
                            );
                        }
                        y += (row.fields.len() as i32 + columns - 1) / columns * s(22) + s(4);
                    }
                    Kind::Files => {
                        let button_width = s(130);
                        place(
                            row.fields[0],
                            left,
                            y,
                            inner_width - button_width - s(8),
                            3 * line - s(2),
                        );
                        for (index, button) in row.fields[1..].iter().enumerate() {
                            place(
                                *button,
                                left + inner_width - button_width,
                                y + index as i32 * line,
                                button_width,
                                s(25),
                            );
                        }
                        y += 3 * line + s(2);
                    }
                }
            }
            if flags % 2 == 1 {
                y += line - s(3);
            }
            y += s(6);
            place(section.frame, x, start, column_width, y - start);
            bottom[section.column] = y + s(4);
        }

        let y = bottom[0].max(bottom[1]) + s(4);
        let label_width = s(150);
        place(
            self.extra_label,
            gap + s(10),
            y,
            label_width - s(6),
            field_height,
        );
        place(
            self.extra,
            gap + s(10) + label_width,
            y,
            width - 2 * gap - s(20) - label_width,
            field_height,
        );
        self.height.set(y + line + gap / 2 - top);
    }

    fn update_scroll(&self) {
        let (_, height) = client_size(self.window);
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMax: self.height.get() - 1,
            nPage: height as u32,
            nPos: self.scroll.get(),
            ..Default::default()
        };
        unsafe { SetScrollInfo(self.window, SB_VERT, &info, 1) };
    }

    fn scroll_to(&self, position: i32) {
        let (_, height) = client_size(self.window);
        let position = position.clamp(0, (self.height.get() - height).max(0));
        let moved = self.scroll.replace(position) - position;
        if moved != 0 {
            unsafe {
                ScrollWindowEx(
                    self.window,
                    0,
                    moved,
                    null(),
                    null(),
                    null_mut(),
                    null_mut(),
                    SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE,
                );
            }
            self.update_scroll();
        }
    }
}

impl App {
    fn new(main: HWND) -> App {
        let tips = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                main,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        send(tips, TTM_SETDELAYTIME, TTDT_AUTOPOP as usize, 30_000);
        let mut make = Maker { tips, id: 0 };
        let image_label = make.label(main, Text("Image file", "이미지 파일").get());
        let image = make.control(
            main,
            WC_EDITW,
            "",
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            IMAGE,
        );
        let browse = make.control(
            main,
            WC_BUTTONW,
            Text("Browse…", "찾아보기…").get(),
            WS_TABSTOP,
            BROWSE,
        );
        let tabs = make.control(main, WC_TABCONTROLW, "", WS_TABSTOP | WS_CLIPSIBLINGS, TABS);
        for (index, name) in [
            Text("Format (mkfs.f2fs)", "포맷 (mkfs.f2fs)"),
            Text("Check and repair (fsck.f2fs)", "검사 및 복구 (fsck.f2fs)"),
        ]
        .iter()
        .enumerate()
        {
            let mut name = wide(name.get());
            let item = TCITEMW {
                mask: TCIF_TEXT,
                pszText: name.as_mut_ptr(),
                ..Default::default()
            };
            send(tabs, TCM_INSERTITEMW, index, &raw const item as isize);
        }
        let pages = [make.page(main, Tool::Mkfs), make.page(main, Tool::Fsck)];
        for page in &pages {
            // Above the tab control, which would paint over it, and before it
            // for the Tab key
            unsafe {
                SetWindowPos(
                    page.window,
                    browse,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
            };
        }
        let command_label = make.label(main, "");
        let command = make.control(
            main,
            WC_EDITW,
            "",
            WS_TABSTOP | (ES_AUTOHSCROLL | ES_READONLY) as u32,
            COMMAND,
        );
        let run = make.control(main, WC_BUTTONW, "", WS_TABSTOP, RUN);
        let stop = make.control(
            main,
            WC_BUTTONW,
            Text("Stop", "중지").get(),
            WS_TABSTOP,
            STOP,
        );
        let reset = make.control(
            main,
            WC_BUTTONW,
            Text("Reset options", "옵션 초기화").get(),
            WS_TABSTOP,
            RESET,
        );
        let progress = make.control(main, PROGRESS_CLASSW, "", PBS_MARQUEE, 0);
        let status = make.control(
            main,
            WC_STATICW,
            "",
            SS_NOPREFIX | SS_CENTERIMAGE | SS_ENDELLIPSIS,
            STATUS,
        );
        let yes = make.control(main, WC_BUTTONW, Text("Yes", "예").get(), WS_TABSTOP, YES);
        let no = make.control(main, WC_BUTTONW, Text("No", "아니요").get(), WS_TABSTOP, NO);
        let log = make.control(
            main,
            WC_EDITW,
            "",
            WS_TABSTOP
                | WS_VSCROLL
                | WS_HSCROLL
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | ES_AUTOHSCROLL) as u32,
            LOG,
        );
        send(log, EM_SETLIMITTEXT, 0, 0);
        send(progress, PBM_SETMARQUEE, 1, 0);
        for hidden in [progress, yes, no] {
            show(hidden, false);
        }
        enable(stop, false);
        App {
            main,
            image_label,
            image,
            browse,
            tabs,
            pages,
            command_label,
            command,
            run,
            stop,
            reset,
            progress,
            status,
            yes,
            no,
            log,
            tips,
            fonts: Cell::new([null_mut(); 2]),
            focus: Cell::new(image),
            job: RefCell::new(None),
            output: RefCell::new(Vec::new()),
            shown: Cell::new(0),
        }
    }

    fn page(&self) -> &Page {
        &self.pages[send(self.tabs, TCM_GETCURSEL, 0, 0).max(0) as usize]
    }

    fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.main) as i32 }
    }

    fn set_fonts(&self) {
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        let fonts = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                &raw mut metrics as *mut c_void,
                0,
                self.dpi() as u32,
            );
            let normal = CreateFontIndirectW(&metrics.lfMessageFont);
            let mut fixed = metrics.lfMessageFont;
            fixed.lfFaceName = [0; 32];
            let name = wide("Consolas");
            fixed.lfFaceName[..name.len()].copy_from_slice(&name);
            [normal, CreateFontIndirectW(&fixed)]
        };
        unsafe extern "system" fn set(window: HWND, font: LPARAM) -> i32 {
            send(window, WM_SETFONT, font as usize, 1);
            1
        }
        unsafe { EnumChildWindows(self.main, Some(set), fonts[0] as isize) };
        send(self.tips, WM_SETFONT, fonts[0] as usize, 1);
        send(
            self.tips,
            TTM_SETMAXTIPWIDTH,
            0,
            (420 * self.dpi() / 96) as isize,
        );
        send(self.log, WM_SETFONT, fonts[1] as usize, 1);
        for old in self
            .fonts
            .replace(fonts)
            .into_iter()
            .filter(|font| !font.is_null())
        {
            unsafe { DeleteObject(old) };
        }
    }

    fn arrange(&self) {
        let dpi = self.dpi();
        let s = |size: i32| size * dpi / 96;
        let (width, height) = client_size(self.main);
        if width == 0 || height == 0 {
            return;
        }
        let place = |window: HWND, x: i32, y: i32, width: i32, height: i32| unsafe {
            SetWindowPos(
                window,
                null_mut(),
                x,
                y,
                width.max(0),
                height.max(0),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        };
        let gap = s(10);
        let inner = width - 2 * gap;
        let mut y = gap;
        place(self.image_label, gap, y, s(90), s(24));
        place(self.image, gap + s(94), y, inner - s(94) - s(108), s(24));
        place(self.browse, width - gap - s(100), y - s(1), s(100), s(26));
        y += s(34);

        // The options get the height they need as long as the output keeps some.
        let page = self.page();
        let mut rect = RECT {
            left: gap,
            top: y,
            right: width - gap,
            bottom: y + s(400),
        };
        send(self.tabs, TCM_ADJUSTRECT, 0, &raw mut rect as isize);
        let frame = rect.top - y + y + s(400) - rect.bottom;
        place(
            page.window,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        );
        page.arrange(dpi);
        let below = s(22 + 24 + 8 + 28 + 8 + 10);
        let tabs_height = (page.height.get() + frame)
            .min(height - y - below - s(130))
            .max(s(120));
        place(self.tabs, gap, y, inner, tabs_height);
        place(
            page.window,
            rect.left,
            rect.top,
            rect.right - rect.left,
            tabs_height - frame,
        );
        // A scroll bar that came or went changes the width.
        page.update_scroll();
        page.scroll_to(page.scroll.get());
        page.arrange(dpi);
        unsafe {
            RedrawWindow(
                page.window,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            )
        };
        y += tabs_height + s(4);

        place(self.command_label, gap, y, inner, s(20));
        y += s(21);
        place(self.command, gap, y, inner, s(24));
        y += s(32);
        let mut x = gap;
        for (button, button_width) in [(self.run, 150), (self.stop, 90), (self.reset, 130)] {
            place(button, x, y, s(button_width), s(28));
            x += s(button_width + 8);
        }
        x += s(4);
        place(self.progress, x, y + s(7), s(110), s(14));
        let job = self.job.borrow();
        let asking = job.as_ref().is_some_and(|job| job.asking);
        if job.is_some() && !asking {
            x += s(120);
        }
        let answers = if asking { s(176) } else { 0 };
        place(self.status, x, y, width - gap - x - answers, s(28));
        place(self.yes, width - gap - s(168), y, s(80), s(28));
        place(self.no, width - gap - s(80), y, s(80), s(28));
        y += s(36);
        place(self.log, gap, y, inner, height - gap - y);
    }

    fn show_page(&self) {
        let page = self.page();
        for other in &self.pages {
            show(other.window, other.window == page.window);
        }
        let run = match page.tool {
            Tool::Mkfs => Text("Format", "포맷"),
            Tool::Fsck => Text("Run check", "검사 실행"),
        };
        set_text(self.run, run.get());
        self.arrange();
        self.preview();
    }

    fn image_path(&self) -> String {
        // Explorer copies paths with quotation marks.
        text_of(self.image).trim().trim_matches('"').to_string()
    }

    fn prepare(&self) -> Result<Prepared, String> {
        let page = self.page();
        let image = self.image_path();
        if image.is_empty() {
            return Err(Text(
                "Choose an image file first.",
                "먼저 이미지 파일을 고르세요.",
            )
            .get()
            .into());
        }
        if !Path::new(&image).is_absolute() {
            return Err(Text(
                "Enter the full path of the image file.",
                "이미지 파일의 전체 경로를 입력하세요.",
            )
            .get()
            .into());
        }
        let mut words = Vec::new();
        let mut last = Vec::new();
        for row in page.rows().filter(|row| row.option.missing.is_none()) {
            let (before, after) = command::words(row.option, &row.value())?;
            words.extend(before);
            last.extend(after);
        }
        words.extend(command::split(&text_of(page.extra)));
        let (folder, mut name) = command::place(&image);
        if let (Tool::Fsck, Some(folder)) = (page.tool, &folder) {
            name = command::stored_name(folder, &name).unwrap_or(name);
        }
        words.push(name);
        words.extend(last);
        Ok(Prepared { folder, words })
    }

    fn preview(&self) {
        let prepared = self.prepare();
        enable(self.run, prepared.is_ok() && self.job.borrow().is_none());
        let label = Text("Command", "명령").get();
        match prepared {
            Ok(Prepared { folder, words }) => {
                let folder = folder
                    .map(|folder| format!(" ({})", folder.display()))
                    .unwrap_or_default();
                set_text(self.command_label, &format!("{label}{folder}"));
                set_text(self.command, &line(self.page().tool, &words));
            }
            Err(problem) => {
                set_text(self.command_label, label);
                set_text(self.command, &problem);
            }
        }
    }

    fn preview_soon(&self) {
        unsafe { SetTimer(self.main, PREVIEW_TIMER, 100, None) };
    }

    fn start(&self, tool: Tool, words: &[String], folder: Option<&Path>, real: bool) {
        if self.job.borrow().is_some() {
            return;
        }
        let program = std::env::current_exe()
            .unwrap_or_default()
            .with_file_name(format!("{}.exe", tool.name()));
        self.output.borrow_mut().clear();
        self.shown.set(0);
        set_text(self.log, "");
        let running = if program.is_file() {
            process::start(&program, words, folder).map_err(|error| error.to_string())
        } else {
            Err(Text(
                "{} is missing. It must be in the folder of this program.",
                "{} 파일이 없습니다. 이 프로그램과 같은 폴더에 있어야 합니다.",
            )
            .get()
            .replace("{}", &format!("{}.exe", tool.name())))
        };
        match running {
            Ok(running) => {
                let tool = real.then_some(tool);
                self.job.replace(Some(Job {
                    running,
                    tool,
                    started: Instant::now(),
                    asking: false,
                    stopped: false,
                }));
                set_text(self.status, Text("Running…", "실행 중…").get());
                self.show_job();
                unsafe { SetTimer(self.main, POLL_TIMER, 100, None) };
            }
            Err(problem) => {
                set_text(self.status, Text("Not started", "시작하지 못함").get());
                message(self.main, &problem, MB_ICONERROR);
            }
        }
    }

    fn run(&self) {
        let Ok(prepared) = self.prepare() else { return };
        let tool = self.page().tool;
        if tool == Tool::Mkfs {
            let mut files = vec![self.image_path()];
            files.extend(
                self.page()
                    .rows()
                    .filter(|row| matches!(row.option.kind, Kind::Files))
                    .flat_map(Row::files),
            );
            let question = Text(
                "Everything in this will be lost:\n\n{}\n\nFormat it?",
                "다음 내용이 모두 지워집니다.\n\n{}\n\n포맷할까요?",
            )
            .get()
            .replace("{}", &files.join("\n"));
            if message(
                self.main,
                &question,
                MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
            ) != IDYES
            {
                return;
            }
        }
        self.start(tool, &prepared.words, prepared.folder.as_deref(), true);
    }

    /// Shows what belongs to a running job.
    fn show_job(&self) {
        let (running, asking) = self
            .job
            .borrow()
            .as_ref()
            .map_or((false, false), |job| (true, job.asking));
        show(self.progress, running && !asking);
        show(self.yes, asking);
        show(self.no, asking);
        enable(self.stop, running);
        self.arrange();
        self.preview();
    }

    fn poll(&self) {
        let mut borrowed = self.job.borrow_mut();
        let Some(job) = borrowed.as_mut() else { return };
        let (new, exit_code) = job.running.take();
        let mut output = self.output.borrow_mut();
        output.extend(&new);
        let asks = exit_code.is_none() && output.ends_with(QUESTION);
        drop(output);
        let began_asking = asks && !job.asking;
        job.asking = asks;
        let seconds = job.started.elapsed().as_secs();
        let (tool, stopped) = (job.tool, job.stopped);
        if exit_code.is_some() {
            borrowed.take();
        }
        drop(borrowed);

        self.show_output(exit_code.is_some() || asks);
        if let Some(code) = exit_code {
            unsafe { KillTimer(self.main, POLL_TIMER) };
            let usage = self
                .output
                .borrow()
                .windows(7)
                .any(|text| text == b"\nUsage:");
            set_text(self.status, &result(tool, code, stopped, usage));
            self.show_job();
        } else if began_asking {
            let output = self.output.borrow();
            let question = output
                .rsplit(|byte| *byte == b'\n')
                .next()
                .unwrap_or_default();
            set_text(self.status, &String::from_utf8_lossy(question));
            drop(output);
            self.show_job();
            let flash = FLASHWINFO {
                cbSize: size_of::<FLASHWINFO>() as u32,
                hwnd: self.main,
                dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
                uCount: 3,
                dwTimeout: 0,
            };
            unsafe { FlashWindowEx(&flash) };
        } else if !asks {
            set_text(
                self.status,
                &Text("Running… {} s", "실행 중… {}초")
                    .get()
                    .replace("{}", &seconds.to_string()),
            );
        }
    }

    /// Adds new output to its field. The last line waits until it is complete,
    /// or until there is no more for now.
    fn show_output(&self, all: bool) {
        let output = self.output.borrow();
        let new = &output[self.shown.get()..];
        let end = if all {
            new.len()
        } else {
            new.iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |at| at + 1)
        };
        if end == 0 {
            return;
        }
        self.shown.set(self.shown.get() + end);
        let text = readable(&new[..end]);
        drop(output);
        send(self.log, WM_SETREDRAW, 0, 0);
        send(self.log, EM_SETSEL, i32::MAX as usize, i32::MAX as isize);
        send_text(self.log, EM_REPLACESEL, 0, &text);
        let length = unsafe { GetWindowTextLengthW(self.log) };
        if length > LOG_LIMIT {
            send(self.log, EM_SETSEL, 0, (length - LOG_LIMIT / 2) as isize);
            send_text(self.log, EM_REPLACESEL, 0, "…");
        }
        send(self.log, EM_SETSEL, i32::MAX as usize, i32::MAX as isize);
        send(self.log, WM_SETREDRAW, 1, 0);
        send(self.log, EM_SCROLLCARET, 0, 0);
        unsafe { InvalidateRect(self.log, null(), 1) };
    }

    fn answer(&self, answer: &str) {
        if let Some(job) = self.job.borrow_mut().as_mut().filter(|job| job.asking) {
            job.asking = false;
            // The echo that a console would give
            self.output
                .borrow_mut()
                .extend(format!("{answer}\n").bytes());
            let _ = job.running.answer(answer);
        } else {
            return;
        }
        self.show_job();
    }

    /// Whether it is stopped or was not running any more
    fn stop(&self) -> bool {
        let Some(tool) = self.job.borrow().as_ref().map(|job| job.tool) else {
            return true;
        };
        let warning = match tool {
            Some(Tool::Mkfs) => Text(
                "An image that is only partly formatted cannot be used. Stop?",
                "포맷이 끝나지 않은 이미지는 쓸 수 없습니다. 중지할까요?",
            ),
            _ => Text(
                "Stopping in the middle of a repair can damage the volume further. Stop?",
                "복구하는 도중에 멈추면 볼륨이 더 손상될 수 있습니다. 중지할까요?",
            ),
        };
        if message(
            self.main,
            warning.get(),
            MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
        ) != IDYES
        {
            return false;
        }
        // It may have ended while the question was open.
        if let Some(job) = self.job.borrow_mut().as_mut() {
            job.stopped = true;
            job.running.stop();
        }
        true
    }

    /// Asks for a file. Returns nothing if the user cancels.
    fn choose_file(&self, save: bool, filter: Text, extension: &str) -> Option<PathBuf> {
        let mut buffer = vec![0u16; 32768];
        let filter: Vec<u16> = filter
            .get()
            .replace('|', "\0")
            .encode_utf16()
            .chain([0, 0])
            .collect();
        let extension = wide(extension);
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.main,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: buffer.len() as u32,
            lpstrDefExt: extension.as_ptr(),
            Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
            ..Default::default()
        };
        let chosen = unsafe {
            if save {
                dialog.Flags |= OFN_OVERWRITEPROMPT;
                GetSaveFileNameW(&mut dialog)
            } else {
                dialog.Flags |= OFN_FILEMUSTEXIST;
                GetOpenFileNameW(&mut dialog)
            }
        };
        let length = buffer.iter().position(|c| *c == 0)?;
        (chosen != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
    }

    fn choose_image(&self) -> Option<PathBuf> {
        let filter = Text(
            "All files|*.*|Images (*.img, *.bin, *.raw)|*.img;*.bin;*.raw",
            "모든 파일|*.*|이미지 (*.img, *.bin, *.raw)|*.img;*.bin;*.raw",
        );
        self.choose_file(false, filter, "")
    }

    fn browse(&self) {
        if let Some(path) = self.choose_image() {
            set_text(self.image, &path.to_string_lossy());
        }
    }

    fn create_image(&self) {
        let Some(new) = &self.pages[0].new_image else {
            return;
        };
        let unit = UNITS[send(new.unit, CB_GETCURSEL, 0, 0).max(0) as usize].1;
        let Some(size) = image::bytes(&text_of(new.size), unit) else {
            message(
                self.main,
                Text(
                    "Enter a size such as 1024 or 1.5.",
                    "1024나 1.5 같은 크기를 입력하세요.",
                )
                .get(),
                MB_ICONERROR,
            );
            return;
        };
        let filter = Text(
            "Images (*.img)|*.img|All files|*.*",
            "이미지 (*.img)|*.img|모든 파일|*.*",
        );
        let mut buffer = None;
        while buffer.is_none() {
            let Some(path) = self.choose_file(true, filter, "img") else {
                return;
            };
            if path.exists() {
                message(
                    self.main,
                    Text(
                        "Choose a name that does not exist yet.",
                        "아직 없는 이름을 고르세요.",
                    )
                    .get(),
                    MB_ICONERROR,
                );
            } else {
                buffer = Some(path);
            }
        }
        let path = buffer.unwrap();
        match image::create(&path, size) {
            Ok(()) => {
                set_text(self.image, &path.to_string_lossy());
                set_text(
                    self.status,
                    Text("Image file created", "이미지 파일을 만들었습니다").get(),
                );
            }
            Err(error) => {
                message(
                    self.main,
                    &format!("{}\n\n{error}", path.display()),
                    MB_ICONERROR,
                );
            }
        }
    }

    fn save_output(&self) {
        let filter = Text(
            "Text (*.txt)|*.txt|All files|*.*",
            "텍스트 (*.txt)|*.txt|모든 파일|*.*",
        );
        if let Some(path) = self.choose_file(true, filter, "txt")
            && let Err(error) = fs::write(&path, readable(&self.output.borrow()))
        {
            message(
                self.main,
                &format!("{}\n\n{error}", path.display()),
                MB_ICONERROR,
            );
        }
    }

    /// The buttons next to the list of additional files
    fn change_files(&self, button: HWND) {
        let Some((row, index)) = self.page().rows().find_map(|row| match row.option.kind {
            Kind::Files => row.fields[1..]
                .iter()
                .position(|field| *field == button)
                .map(|index| (row, index)),
            _ => None,
        }) else {
            return;
        };
        let list = row.fields[0];
        if index == 2 {
            let selected = send(list, LB_GETCURSEL, 0, 0);
            if selected >= 0 {
                send(list, LB_DELETESTRING, selected as usize, 0);
            }
        } else if let Some(file) = self.choose_image() {
            let (folder, _) = command::place(&self.image_path());
            send_text(
                list,
                LB_ADDSTRING,
                0,
                &command::additional(&file, folder.as_deref(), index == 1),
            );
        }
        self.preview_soon();
    }

    fn command(&self, id: i32, code: u32, control: HWND) {
        match id {
            BROWSE | MENU_OPEN => self.browse(),
            NEW_CREATE => self.create_image(),
            NEW_SIZE | NEW_UNIT => {}
            RUN => self.run(),
            STOP => {
                self.stop();
            }
            RESET => {
                self.page().rows().for_each(Row::clear);
                set_text(self.page().extra, "");
                self.preview_soon();
            }
            YES => self.answer("y"),
            NO => self.answer("n"),
            MENU_SAVE => self.save_output(),
            MENU_EXIT => unsafe {
                PostMessageW(self.main, WM_CLOSE, 0, 0);
            },
            MENU_MKFS_OPTIONS => self.start(Tool::Mkfs, &["-h".into()], None, false),
            MENU_MKFS_VERSION => self.start(Tool::Mkfs, &["-V".into()], None, false),
            // It has no option for this, but shows them when it misses the image.
            MENU_FSCK_OPTIONS => self.start(Tool::Fsck, &[], None, false),
            MENU_FSCK_VERSION => self.start(Tool::Fsck, &["-V".into()], None, false),
            MENU_ABOUT => {
                let about = Text(
                    "A window for mkfs.f2fs and fsck.f2fs of f2fs-tools-windows.\nOnly image files are supported.\n\nGPL-2.0, without any warranty. See the file COPYING.",
                    "f2fs-tools-windows의 mkfs.f2fs와 fsck.f2fs를 쓰는 창입니다.\n이미지 파일만 지원합니다.\n\nGPL-2.0이며 어떤 보증도 없습니다. COPYING 파일을 보세요.",
                );
                message(
                    self.main,
                    &format!("f2fs-gui {}\n\n{}", env!("CARGO_PKG_VERSION"), about.get()),
                    MB_ICONINFORMATION,
                );
            }
            IMAGE if code == EN_CHANGE => self.preview_soon(),
            FIELDS.. => match code {
                BN_CLICKED => {
                    self.page().complete_features(control);
                    self.change_files(control);
                    self.preview_soon();
                }
                EN_CHANGE | CBN_SELCHANGE => self.preview_soon(),
                _ => {}
            },
            _ => {}
        }
    }

    /// Scrolls to a field that got the focus.
    fn reveal(&self, field: HWND) {
        let page = self.page();
        if unsafe { GetParent(field) } != page.window {
            return;
        }
        let (_, height) = client_size(page.window);
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            GetWindowRect(field, &mut rect);
            ClientToScreen(page.window, &mut origin);
        }
        let margin = 8 * self.dpi() / 96;
        let (top, bottom) = (
            rect.top - origin.y - margin,
            rect.bottom - origin.y + margin,
        );
        if top < 0 {
            page.scroll_to(page.scroll.get() + top);
        } else if bottom > height {
            page.scroll_to(page.scroll.get() + bottom - height);
        }
    }

    /// The wheel scrolls what is below the pointer. A list with the focus would
    /// change its entry otherwise.
    fn wheel(&self, message: &mut MSG) -> bool {
        let below = unsafe { WindowFromPoint(message.pt) };
        let open_list = send(unsafe { GetFocus() }, CB_GETDROPPEDSTATE, 0, 0) != 0;
        if open_list || unsafe { IsChild(self.main, below) } == 0 {
            return false;
        }
        let page = self.page();
        if below == page.window || unsafe { IsChild(page.window, below) } != 0 {
            let delta = (message.wParam >> 16) as i16 as i32;
            page.scroll_to(page.scroll.get() - delta * self.dpi() / 96 * 60 / 120);
            return true;
        }
        message.hwnd = below;
        false
    }
}

/// The command line as somebody would type it
fn line(tool: Tool, words: &[String]) -> String {
    let words: Vec<_> = words.iter().map(|word| command::quote(word)).collect();
    format!("{}.exe {}", tool.name(), words.join(" "))
}

/// The output as it looks in a console
pub fn readable(output: &[u8]) -> String {
    // Erases the line so far. fsck.f2fs -M takes back files without a map.
    const ERASE: &str = "\x1b[2K\r";
    let text = String::from_utf8_lossy(output);
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .map(|line| {
            line.rsplit(ERASE)
                .next()
                .unwrap_or_default()
                .replace('\0', " ")
        })
        .collect();
    lines.join("\r\n")
}

/// What an exit code means
fn result(tool: Option<Tool>, code: u32, stopped: bool, usage: bool) -> String {
    let meaning = match (tool, code) {
        _ if stopped => return Text("Stopped", "중지함").get().into(),
        (None, _) => return String::new(),
        (_, 0xc000_0000..) => {
            return Text("The program crashed ({})", "프로그램이 비정상 종료됨 ({})")
                .get()
                .replace("{}", &format!("{code:#x}"));
        }
        // fsck.f2fs has the same exit code for a wrong option and a repair.
        (_, 1) if usage => Text("An option is wrong", "옵션이 잘못됨"),
        (Some(Tool::Mkfs), 0) => Text("Formatted", "포맷 완료"),
        (Some(Tool::Fsck), 0) => Text("No errors reported", "보고된 오류 없음"),
        (Some(Tool::Fsck), 1) => Text("Errors were corrected", "오류를 고침"),
        (Some(Tool::Fsck), 4) => Text("Errors were left uncorrected", "고치지 않은 오류가 있음"),
        (Some(Tool::Fsck), 8) => Text("The check could not be done", "검사하지 못함"),
        _ => Text("Failed", "실패"),
    };
    format!(
        "{} ({} {code})",
        meaning.get(),
        Text("exit code", "종료 코드").get()
    )
}

unsafe extern "system" fn main_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(app) = app() else {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    match message {
        WM_COMMAND => app.command(
            (wparam & 0xffff) as i32,
            (wparam >> 16) as u32,
            lparam as HWND,
        ),
        WM_NOTIFY if unsafe { (*(lparam as *const NMHDR)).code } == TCN_SELCHANGE => {
            app.show_page()
        }
        WM_SIZE => app.arrange(),
        WM_GETMINMAXINFO => unsafe {
            let size = 96.max(app.dpi());
            (*(lparam as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: 820 * size / 96,
                y: 560 * size / 96,
            };
        },
        WM_DPICHANGED => {
            app.set_fonts();
            let rect = unsafe { *(lparam as *const RECT) };
            unsafe {
                SetWindowPos(
                    window,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            app.arrange();
        }
        WM_TIMER if wparam == POLL_TIMER => app.poll(),
        WM_TIMER if wparam == PREVIEW_TIMER => {
            unsafe { KillTimer(window, PREVIEW_TIMER) };
            app.preview();
        }
        WM_ACTIVATE => {
            // Nobody else remembers which field had the focus.
            if wparam & 0xffff == WA_INACTIVE as usize {
                app.focus.set(unsafe { GetFocus() });
            } else {
                unsafe { SetFocus(app.focus.get()) };
            }
        }
        WM_CTLCOLORSTATIC if lparam as HWND == app.log || lparam as HWND == app.command => {
            return unsafe { DefWindowProcW(window, WM_CTLCOLOREDIT, wparam, lparam) };
        }
        WM_CLOSE => {
            if app.stop() {
                unsafe { DestroyWindow(window) };
            }
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

unsafe extern "system" fn page_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => return send(unsafe { GetParent(window) }, message, wparam, lparam),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => unsafe {
            SetBkColor(wparam as HDC, GetSysColor(COLOR_WINDOW));
            return GetSysColorBrush(COLOR_WINDOW) as isize;
        },
        WM_VSCROLL => {
            if let Some(app) = app() {
                let page = app.page();
                let (_, height) = client_size(window);
                let mut info = SCROLLINFO {
                    cbSize: size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_TRACKPOS,
                    ..Default::default()
                };
                unsafe { GetScrollInfo(window, SB_VERT, &mut info) };
                let at = page.scroll.get();
                let step = 30 * app.dpi() / 96;
                page.scroll_to(match (wparam & 0xffff) as i32 {
                    SB_LINEUP => at - step,
                    SB_LINEDOWN => at + step,
                    SB_PAGEUP => at - height,
                    SB_PAGEDOWN => at + height,
                    SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
                    SB_TOP => 0,
                    SB_BOTTOM => i32::MAX,
                    _ => at,
                });
            }
            return 0;
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn menu() -> HMENU {
    let entries = [
        (
            Text("&File", "파일(&F)"),
            &[
                (MENU_OPEN, Text("&Open image…", "이미지 열기(&O)…")),
                (MENU_SAVE, Text("&Save output…", "출력 저장(&S)…")),
                (MENU_EXIT, Text("E&xit", "끝내기(&X)")),
            ][..],
        ),
        (
            Text("&Help", "도움말(&H)"),
            &[
                (
                    MENU_MKFS_OPTIONS,
                    Text("Options of mkfs.f2fs (-h)", "mkfs.f2fs 옵션 (-h)"),
                ),
                (
                    MENU_MKFS_VERSION,
                    Text("Version of mkfs.f2fs (-V)", "mkfs.f2fs 버전 (-V)"),
                ),
                (
                    MENU_FSCK_OPTIONS,
                    Text("Options of fsck.f2fs", "fsck.f2fs 옵션"),
                ),
                (
                    MENU_FSCK_VERSION,
                    Text("Version of fsck.f2fs (-V)", "fsck.f2fs 버전 (-V)"),
                ),
                (MENU_ABOUT, Text("&About", "정보(&A)")),
            ][..],
        ),
    ];
    unsafe {
        let bar = CreateMenu();
        for (title, items) in entries {
            let popup = CreatePopupMenu();
            for (id, text) in items {
                AppendMenuW(popup, MF_STRING, *id as usize, wide(text.get()).as_ptr());
            }
            AppendMenuW(bar, MF_POPUP, popup as usize, wide(title.get()).as_ptr());
        }
        bar
    }
}

pub fn run() {
    unsafe {
        let instance = GetModuleHandleW(null());
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_TAB_CLASSES | ICC_PROGRESS_CLASS | ICC_BAR_CLASSES,
        };
        InitCommonControlsEx(&classes);
        let class = |name, procedure, background: SYS_COLOR_INDEX| WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: instance,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(background),
            lpszClassName: name,
            ..mem::zeroed()
        };
        RegisterClassW(&class(w!("F2fsTools"), Some(main_proc), COLOR_BTNFACE));
        RegisterClassW(&class(w!("F2fsPage"), Some(page_proc), COLOR_WINDOW));
        let main = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            w!("F2fsTools"),
            w!("F2FS Tools"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            null_mut(),
            menu(),
            instance,
            null(),
        );
        let app: &'static App = Box::leak(Box::new(App::new(main)));
        APP.with(|cell| cell.set(app).ok());
        app.set_fonts();

        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        );
        let work = monitor.rcWork;
        let width = (1080 * app.dpi() / 96).min(work.right - work.left);
        let height = (980 * app.dpi() / 96).min(work.bottom - work.top);
        SetWindowPos(
            main,
            null_mut(),
            (work.left + work.right - width) / 2,
            (work.top + work.bottom - height) / 2,
            width,
            height,
            SWP_NOZORDER,
        );
        app.show_page();
        ShowWindow(main, SW_SHOWDEFAULT);

        let mut message = MSG::default();
        let mut focus = null_mut();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if message.message == WM_MOUSEWHEEL && app.wheel(&mut message) {
                continue;
            }
            // A field of several lines keeps the key outside of a real dialog.
            if message.message == WM_KEYDOWN
                && message.wParam == VK_TAB as usize
                && message.hwnd == app.log
            {
                SetFocus(GetNextDlgTabItem(
                    main,
                    app.log,
                    (GetKeyState(VK_SHIFT as i32) < 0) as i32,
                ));
            } else if IsDialogMessageW(main, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let now = GetFocus();
            if now != focus {
                focus = now;
                app.reveal(focus);
            }
        }
    }
}
