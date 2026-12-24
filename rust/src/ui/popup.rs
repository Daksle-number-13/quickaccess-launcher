//! Cursor-positioned launcher popup.
//!
//! The window stays mapped but DWM-cloaked between invocations, so showing it
//! never remaps an HWND. Layout and the first frame happen while cloaked, which
//! means the first visible frame is already at its final position and DPI.

use std::collections::HashMap;
use std::sync::Arc;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::Ime::{ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, GCS_COMPSTR};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_C, VK_CONTROL, VK_LBUTTON, VK_DOWN, VK_END, VK_ESCAPE, VK_F,
    VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, LoadCursorW, RegisterClassW,
    SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow, SW_SHOW, CS_HREDRAW, CS_VREDRAW, ES_AUTOHSCROLL,
    HMENU, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNA, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT,
    WM_DPICHANGED, WM_ERASEBKGND, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW, WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};

use crate::app::{dispatch, with_app, Action, App};
use crate::filesearch::{format_modified, format_size, Hit, Sort, SortKey, Status as FileStatus};
use crate::geometry::{
    clamp_to_work_area, grid_navigation_target, pane_dimensions, popup_dimensions, Direction, Point,
    PopupLayout, Rect, Size, BUTTON_HEIGHT, BUTTON_WIDTH, GAP, HEADER_GAP, HEADER_HEIGHT, PADDING,
};
use crate::icons::{icon_key, IconImage};
use crate::model::{ItemType, LauncherConfig, LauncherItem};
use crate::platform::MonitorContext;
use crate::pyish::wide;
use crate::search::SearchIndex;
use crate::ui::gfx::{Align, Painter, Surface, TextStyle, R};
use crate::ui::kit::{
    self, apply_round_region, apply_window_chrome, button, edit_colors, edit_text, guard_panic, physical,
    pointer, run_paint, scroll_from_pointer, scrollbar, set_cue_banner, set_edit_text, wheel_delta,
    ButtonStyle, EditFont, Kit, Wid,
};
use crate::ui::theme::{Palette, GLYPH_FILE, GLYPH_FOLDER, GLYPH_LINK, GLYPH_SEARCH, GLYPH_SETTINGS};
use crate::validation::PathStatus;

const W_SEARCH: Wid = 1;
const W_SETTINGS: Wid = 2;
const W_EMPTY_BUTTON: Wid = 3;
const W_SCROLL: Wid = 4;
const W_FILE_NOTICE: Wid = 5;
const W_FILE_SEARCH: Wid = 6;
const W_FILE_TOGGLE: Wid = 7;
const W_FILE_SCROLL: Wid = 8;
const W_PANE_CLOSE: Wid = 9;
/// Column headers of the PC file list, `W_SORT + column`.
const W_SORT: Wid = 20;
const W_CARD: Wid = 1000;
const W_FILE: Wid = 3000;
const FILE_ROW: f32 = 30.0;
const FILE_ROW_GAP: f32 = 2.0;
const COLUMN_HEADER: f32 = 28.0;
const SORT_KEYS: [SortKey; 4] = [SortKey::Name, SortKey::Folder, SortKey::Modified, SortKey::Size];
const COLUMN_TITLES: [&str; 4] = ["이름", "위치", "수정한 날짜", "크기"];
const GLYPH_SORT_UP: &str = "\u{E70E}";
const GLYPH_SORT_DOWN: &str = "\u{E70D}";
const PANE_SUMMARY: f32 = 26.0;
const GLYPH_CLOSE: &str = "\u{E711}";
const EN_CHANGE: u32 = 0x0300;
const EN_SETFOCUS: u32 = 0x0100;
const WA_INACTIVE: u32 = 0;
const WINDOW_RADIUS: i32 = 8;
const CARD_RADIUS: f32 = kit::SURFACE_RADIUS;
const WHEEL_STEP: f32 = 76.0;
const ROW_PITCH: i32 = BUTTON_HEIGHT + GAP;
/// Uncloaking can deliver a delayed focus loss right after the panel opens.
pub const FOCUS_ARMING_MS: u32 = 240;
/// Pointer travel (DIPs) that turns a press on a card or row into a drag.
const DRAG_THRESHOLD: f32 = 5.0;

/// The state a window needs to draw, borrowed from the application.
pub struct ViewData<'a> {
    pub config: &'a LauncherConfig,
    pub statuses: &'a HashMap<String, PathStatus>,
    pub icons: &'a HashMap<String, Arc<IconImage>>,
    pub palette: &'a Palette,
    pub files: &'a FileView,
}

/// What the popup needs to know about PC file search.
#[derive(Clone)]
pub struct FileView {
    pub enabled: bool,
    pub status: FileStatus,
}

/// The row that stands in for results: a hint, progress or a problem.
#[derive(Clone, PartialEq)]
struct FileNotice {
    text: String,
    clickable: bool,
}

fn file_notice(view: &FileView, has_query: bool, has_hits: bool, searching: bool) -> Option<FileNotice> {
    let notice = |text: &str, clickable| Some(FileNotice { text: text.to_string(), clickable });
    match &view.status {
        FileStatus::NeedsAdmin => notice("PC 파일 검색은 관리자 권한이 필요합니다 · 눌러서 관리자 권한으로 다시 시작", true),
        FileStatus::Failed(error) => {
            Some(FileNotice { text: format!("PC 파일 검색을 사용할 수 없습니다: {error}"), clickable: false })
        }
        _ if has_hits => None,
        FileStatus::Indexing { files } => Some(FileNotice {
            text: format!("PC 파일 목록을 만드는 중입니다… ({}개)", group_digits(*files)),
            clickable: false,
        }),
        _ if !has_query => notice("찾을 파일이나 폴더 이름을 입력하세요", false),
        // Until the answer arrives, "no match" would be a guess.
        FileStatus::Ready { .. } if searching => notice("검색하는 중입니다…", false),
        FileStatus::Ready { .. } => notice("일치하는 PC 파일이 없습니다", false),
        FileStatus::Off => notice("PC 파일 검색을 준비하는 중입니다", false),
    }
}

pub fn group_digits(value: usize) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

fn edit_query(edit: HWND) -> String {
    let text = edit_text(edit);
    // SAFETY: the IME context is released below; the buffer size is taken
    // from the byte count the API reports.
    let composing = unsafe {
        let context = ImmGetContext(edit);
        if context.is_invalid() {
            String::new()
        } else {
            let bytes = ImmGetCompositionStringW(context, GCS_COMPSTR, None, 0);
            let mut value = String::new();
            if bytes > 0 {
                let mut units = vec![0_u16; bytes as usize / 2];
                ImmGetCompositionStringW(context, GCS_COMPSTR, Some(units.as_mut_ptr().cast()), bytes as u32);
                value = String::from_utf16_lossy(&units);
            }
            let _ = ImmReleaseContext(edit, context);
            value
        }
    };
    // Some IMEs keep the composing syllable out of the control's text;
    // searching it too keeps results live while a Korean syllable forms.
    if composing.is_empty() || text.ends_with(&composing) {
        text
    } else {
        text + &composing
    }
}

fn status_text(item: &LauncherItem, status: Option<PathStatus>) -> &'static str {
    match status {
        Some(PathStatus::Missing) => "경로 없음 · 재지정",
        Some(PathStatus::Timeout) => "응답 지연 · 열기 시도",
        Some(PathStatus::Error) => "확인 실패 · 재지정",
        _ => match item.item_type {
            ItemType::Url => "웹 링크",
            ItemType::Folder => "폴더",
            ItemType::File => "파일",
        },
    }
}

pub fn set_cloak(hwnd: HWND, cloaked: bool) -> bool {
    let value: i32 = i32::from(cloaked);
    // SAFETY: the attribute pointer and size describe a live BOOL-sized value.
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&value as *const i32).cast(), 4).is_ok()
    }
}

pub struct Popup {
    pub hwnd: HWND,
    pub edit: HWND,
    /// The PC file pane's own search box.
    pub file_edit: HWND,
    file_edit_rect: Option<R>,
    surface: Surface,
    kit: Kit,
    pub visible: bool,
    cloak_available: bool,
    dpi: u32,
    layout: PopupLayout,
    edit_font: Option<EditFont>,
    edit_font_pixels: i32,
    edit_rect: Option<R>,
    index: Option<SearchIndex>,
    index_generation: u64,
    /// Positions into `config.items`, in result order.
    results: Vec<usize>,
    has_query: bool,
    /// The PC file pane is open to the right of the launcher grid.
    pub pane_open: bool,
    /// Width of the launcher part, which never changes with the pane.
    base_width: i32,
    pane_width: i32,
    files: Arc<Vec<Hit>>,
    file_total: usize,
    /// Hits that scrolling can reach (a column-sorted list is capped).
    file_reachable: usize,
    /// Column order of the PC file list, kept while the app runs.
    pub file_sort: Sort,
    /// More hits were asked for and have not arrived yet.
    more_pending: bool,
    file_has_query: bool,
    file_notice: Option<FileNotice>,
    pub file_generation: u64,
    /// A query was sent and its results have not arrived yet.
    pub file_searching: bool,
    file_scroll: f32,
    dragging_file_scroll: bool,
    pointer_x: f32,
    scroll: f32,
    dragging_scroll: bool,
    previous_foreground: isize,
    dwm_rounded: bool,
    anchor: Point,
    work_area: Rect,
    /// Set while a context menu runs, which must not count as losing focus.
    pub suppress_deactivate: bool,
    /// Where a press on a card or file row started; moving past the drag
    /// threshold with the button held turns it into a file drag.
    drag_origin: Option<(f32, f32, Wid)>,
    pending_drag: Option<Wid>,
    pub show_generation: u64,
    shown_at: std::time::Instant,
}

pub fn register_class(instance: HINSTANCE) {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(popup_proc),
        hInstance: instance,
        lpszClassName: w!("QuickAccessPopup"),
        // SAFETY: loading a stock system cursor.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        ..Default::default()
    };
    // SAFETY: the class struct refers to static strings and a valid procedure.
    unsafe { RegisterClassW(&class) };
}

impl Popup {
    pub fn create() -> windows::core::Result<Self> {
        // SAFETY: standard window creation on the UI thread; the created
        // handles are owned by this struct for the process lifetime.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            register_class(instance);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("QuickAccessPopup"),
                w!("DAKSLE DockFind"),
                WS_POPUP,
                0,
                0,
                400,
                300,
                None,
                None,
                Some(instance),
                None,
            )?;
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                100,
                20,
                Some(hwnd),
                Some(HMENU(1 as *mut _)),
                Some(instance),
                None,
            )?;
            let _ = SetWindowSubclass(edit, Some(search_edit_proc), 1, 0);
            set_cue_banner(edit, "바로가기 검색");
            let file_edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                100,
                20,
                Some(hwnd),
                Some(HMENU(2 as *mut _)),
                Some(instance),
                None,
            )?;
            let _ = SetWindowSubclass(file_edit, Some(file_edit_proc), 2, 0);
            set_cue_banner(file_edit, "PC 파일 이름 검색");
            let dpi = GetDpiForWindow(hwnd).max(96);
            Ok(Self {
                hwnd,
                edit,
                file_edit,
                file_edit_rect: None,
                surface: Surface::new(hwnd, dpi),
                kit: Kit::default(),
                visible: false,
                cloak_available: true,
                dpi,
                layout: popup_dimensions(0, 3, Rect { left: 0, top: 0, right: 1280, bottom: 720 }, 1.0),
                edit_font: None,
                edit_font_pixels: 0,
                edit_rect: None,
                index: None,
                index_generation: u64::MAX,
                results: Vec::new(),
                has_query: false,
                pane_open: false,
                base_width: 400,
                pane_width: 0,
                files: Arc::new(Vec::new()),
                file_total: 0,
                file_reachable: 0,
                file_sort: Sort::default(),
                more_pending: false,
                file_has_query: false,
                file_notice: None,
                file_generation: 0,
                file_searching: false,
                file_scroll: 0.0,
                dragging_file_scroll: false,
                pointer_x: 0.0,
                scroll: 0.0,
                dragging_scroll: false,
                previous_foreground: 0,
                dwm_rounded: false,
                anchor: Point { x: 0, y: 0 },
                work_area: Rect { left: 0, top: 0, right: 1280, bottom: 720 },
                suppress_deactivate: false,
                drag_origin: None,
                pending_drag: None,
                show_generation: 0,
                shown_at: std::time::Instant::now(),
            })
        }
    }

    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn sync_index(&mut self, config: &LauncherConfig, generation: u64) {
        if generation != self.index_generation {
            self.index = Some(SearchIndex::new(&config.items));
            self.index_generation = generation;
            self.apply_query(&self.query_text());
        }
    }

    pub fn query_text(&self) -> String {
        edit_query(self.edit)
    }

    pub fn file_query_text(&self) -> String {
        edit_query(self.file_edit)
    }

    pub fn has_file_query(&self) -> bool {
        self.file_has_query
    }

    /// Adopt file results; keyboard focus on a file row returns to the box.
    /// `extended` keeps the scroll position and focus: the hits are the
    /// same query's list, only longer.
    pub fn set_files(&mut self, hits: Vec<Hit>, total: usize, reachable: usize, extended: bool) {
        self.more_pending = false;
        self.file_searching = false;
        if extended {
            let rows = hits.len();
            if matches!(self.kit.focus, Some(id) if id >= W_FILE && (id - W_FILE) as usize >= rows) {
                self.kit.focus = Some(W_FILE_SEARCH);
            }
        } else {
            if matches!(self.kit.focus, Some(id) if id == W_FILE_NOTICE || id >= W_FILE) {
                self.kit.focus = Some(W_FILE_SEARCH);
            }
            self.file_scroll = 0.0;
        }
        self.files = Arc::new(hits);
        self.file_total = total;
        self.file_reachable = reachable;
        self.file_scroll = self.file_scroll.clamp(0.0, self.file_max_scroll());
        self.invalidate();
        self.request_more_if_needed();
    }

    pub fn clear_files(&mut self) {
        self.set_files(Vec::new(), 0, 0, false);
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Ask for the next page when the view nears the end of the loaded hits.
    fn request_more_if_needed(&mut self) {
        if !self.pane_open || self.more_pending || self.files.len() >= self.file_reachable {
            return;
        }
        let viewport = self.pane_viewport();
        let pitch = FILE_ROW + FILE_ROW_GAP;
        let last_visible = ((self.file_scroll + viewport.h) / pitch).ceil() as usize;
        let focused = self.focused_file_row().unwrap_or(0);
        if last_visible.max(focused) + 30 >= self.files.len() {
            self.more_pending = true;
            crate::app::post_event(crate::app::Event::MoreFiles);
        }
    }

    /// The file box changed; returns whether it holds a query.
    pub fn on_file_query_changed(&mut self) -> bool {
        let query = self.file_query_text();
        self.file_has_query = query.split(crate::pyish::is_space).any(|part| !part.is_empty());
        if !self.file_has_query {
            self.files = Arc::new(Vec::new());
            self.file_total = 0;
        }
        self.more_pending = false;
        if self.kit.focus != Some(W_FILE_SEARCH) {
            self.kit.focus = Some(W_FILE_SEARCH);
        }
        self.file_scroll = 0.0;
        self.invalidate();
        self.file_has_query
    }

    /// Open or close the PC file pane. Opening starts from the shortcut
    /// query when the file box is still empty.
    pub fn set_pane(&mut self, open: bool) {
        if self.pane_open == open {
            return;
        }
        self.pane_open = open;
        self.dragging_file_scroll = false;
        self.file_scroll = 0.0;
        if open {
            if edit_text(self.file_edit).is_empty() {
                let query = edit_text(self.edit);
                if !query.trim().is_empty() {
                    set_edit_text(self.file_edit, &query);
                    // SAFETY: selecting text in a child edit of this thread.
                    unsafe {
                        windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                            self.file_edit,
                            0x00B1, // EM_SETSEL
                            Some(WPARAM(0)),
                            Some(LPARAM(-1)),
                        );
                    }
                }
            }
        } else {
            set_edit_text(self.file_edit, "");
            self.files = Arc::new(Vec::new());
            self.file_total = 0;
            self.file_has_query = false;
            self.more_pending = false;
            if matches!(self.kit.focus, Some(id) if is_pane_widget(id)) {
                self.kit.focus = Some(W_SEARCH);
            }
        }
        self.file_edit_rect = None;
        self.edit_rect = None;
    }

    pub fn is_foreground(&self) -> bool {
        crate::platform::foreground_window() == self.hwnd.0 as isize
    }

    /// Reactivate a popup left open behind another app, keeping its query.
    pub fn bring_to_front(&mut self) {
        // SAFETY: the process just received the hotkey that entitles it to
        // take the foreground.
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.focus_file_search();
    }

    /// Move keyboard focus into the pane's search box.
    pub fn focus_file_search(&mut self) {
        self.kit.focus = Some(W_FILE_SEARCH);
        // SAFETY: focusing a child of this thread's own active window.
        unsafe {
            let _ = SetFocus(Some(self.file_edit));
        }
        self.invalidate();
    }

    /// Hand the shown notice to the frame and hit testing.
    fn sync_notice(&mut self, view: &FileView) {
        self.file_notice = if self.pane_open { file_notice(view, self.file_has_query, !self.files.is_empty(), self.file_searching) } else { None };
    }

    fn apply_query(&mut self, query: &str) {
        let Some(index) = &self.index else { return };
        self.results = index.search(query);
        self.has_query = query.split(crate::pyish::is_space).any(|part| !part.is_empty());
        self.scroll = 0.0;
    }

    pub fn on_search_changed(&mut self) {
        self.apply_query(&self.query_text());
        if !matches!(self.kit.focus, Some(W_SEARCH)) {
            self.kit.focus = Some(W_SEARCH);
        }
        self.invalidate();
    }

    pub fn invalidate(&self) {
        // SAFETY: invalidating a window owned by this thread.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn apply_placement(&mut self, config: &LauncherConfig, monitor_dpi: u32) {
        let scale = f64::from(monitor_dpi) / 96.0;
        self.dpi = monitor_dpi;
        let base = popup_dimensions(config.items.len() as i32, config.columns as i32, self.work_area, scale);
        self.base_width = base.width;
        self.layout = if self.pane_open && config.file_search {
            let (layout, pane) = pane_dimensions(base, self.work_area, scale);
            self.pane_width = pane;
            layout
        } else {
            self.pane_open = false;
            self.pane_width = 0;
            base
        };
        let width = (f64::from(self.layout.width) * scale).round() as i32;
        let height = (f64::from(self.layout.height) * scale).round() as i32;
        let position = clamp_to_work_area(self.anchor, Size { width, height }, self.work_area);
        // SAFETY: moving a window owned by this thread. A monitor change sends
        // WM_DPICHANGED during this call; layout is handled explicitly here.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                position.x,
                position.y,
                width,
                height,
                SWP_NOACTIVATE,
            );
        }
        if !self.dwm_rounded {
            apply_round_region(self.hwnd, width, height, (WINDOW_RADIUS as f32 * self.scale()) as i32);
        }
    }

    /// Stage geometry and the first frame while the window stays cloaked.
    fn layout_hidden(&mut self, data: &ViewData<'_>, generation: u64, monitor: &MonitorContext) {
        self.sync_index(data.config, generation);
        self.work_area = monitor.work_area;
        self.apply_placement(data.config, monitor.dpi);
        // SAFETY: querying a window owned by this thread.
        let actual = unsafe { GetDpiForWindow(self.hwnd) };
        if actual != 0 && actual != monitor.dpi {
            // A display-setting race: re-lay out for the DPI Windows assigned.
            self.apply_placement(data.config, actual);
        }
        self.surface.set_dpi(self.dpi);
        self.surface.sync_size();
        kit::set_edit_palette(data.palette);
        self.paint(data);
    }

    /// Build the window and pay device creation before hotkeys become active.
    pub fn prepare(&mut self, data: &ViewData<'_>, generation: u64, monitor: &MonitorContext) {
        self.dwm_rounded = apply_window_chrome(self.hwnd, data.palette, true);
        self.anchor = Point { x: monitor.work_area.left + 8, y: monitor.work_area.top + 8 };
        if set_cloak(self.hwnd, true) {
            // SAFETY: showing a cloaked window owned by this thread.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            }
        } else {
            self.cloak_available = false;
        }
        self.layout_hidden(data, generation, monitor);
    }

    pub fn show(
        &mut self,
        data: &ViewData<'_>,
        generation: u64,
        anchor: Point,
        monitor: &MonitorContext,
    ) {
        self.previous_foreground = crate::platform::foreground_window();
        self.anchor = anchor;
        self.scroll = 0.0;
        self.kit.focus = Some(W_SEARCH);
        self.kit.hover = None;
        self.dwm_rounded = apply_window_chrome(self.hwnd, data.palette, true);
        // Search state belongs to one invocation. Reset while still hidden so
        // a reopened popup never flashes stale results.
        set_edit_text(self.edit, "");
        // Each invocation opens as the plain launcher; the pane is on demand.
        self.set_pane(false);
        self.index_generation = u64::MAX;
        self.layout_hidden(data, generation, monitor);
        self.expose();
        self.visible = true;
        self.show_generation += 1;
        self.shown_at = std::time::Instant::now();
        // SAFETY: the process just received the hotkey or activation signal
        // that entitles it to take the foreground.
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.edit));
        }
    }

    fn expose(&mut self) {
        if self.cloak_available && set_cloak(self.hwnd, false) {
            return;
        }
        // A DWM reset is exceptionally rare; ordinary mapping is the safe path.
        self.cloak_available = false;
        // SAFETY: showing a window owned by this thread.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
        }
    }

    /// Hide; `restore` returns focus to the app that was active before.
    pub fn hide(&mut self, restore: bool) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.dragging_scroll = false;
        self.dragging_file_scroll = false;
        if !(self.cloak_available && set_cloak(self.hwnd, true)) {
            // SAFETY: hiding a window owned by this thread.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        if restore && self.previous_foreground != 0 {
            // SAFETY: the handle may be stale, in which case the call fails.
            unsafe {
                let _ = SetForegroundWindow(HWND(self.previous_foreground as *mut _));
            }
        }
    }

    /// Update an open popup after a config change without moving it.
    pub fn refresh_layout(&mut self, data: &ViewData<'_>, generation: u64) {
        if !self.visible {
            return;
        }
        let monitor = MonitorContext {
            identifier: String::new(),
            bounds: self.work_area,
            work_area: self.work_area,
            dpi: self.dpi,
        };
        self.layout_hidden(data, generation, &monitor);
    }

    /// Whether a focus loss now may just be the native show transition.
    pub fn is_arming(&self) -> bool {
        self.shown_at.elapsed().as_millis() < u128::from(FOCUS_ARMING_MS)
    }

    fn viewport(&self) -> R {
        let top = (PADDING + HEADER_HEIGHT + HEADER_GAP) as f32;
        R::new(
            PADDING as f32,
            top,
            self.base_width as f32 - PADDING as f32 * 2.0,
            self.layout.viewport_height as f32,
        )
    }

    fn pane_left(&self) -> f32 {
        (self.base_width + PADDING) as f32
    }

    fn pane_right(&self) -> f32 {
        (self.base_width + self.pane_width - PADDING) as f32
    }

    fn pane_viewport(&self) -> R {
        pane_viewport(self.pane_left(), self.pane_right(), self.layout.height as f32)
    }

    fn file_targets(&self) -> usize {
        if !self.pane_open {
            return 0;
        }
        self.files.len().max(usize::from(self.file_notice.is_some()))
    }

    fn file_content_height(&self) -> f32 {
        let rows = self.file_targets() as f32;
        (rows * (FILE_ROW + FILE_ROW_GAP) - FILE_ROW_GAP).max(0.0)
    }

    fn file_max_scroll(&self) -> f32 {
        (self.file_content_height() - self.pane_viewport().h).max(0.0)
    }

    fn file_scroll_track(&self) -> R {
        let viewport = self.pane_viewport();
        R::new(viewport.right() - 12.0, viewport.y, 12.0, viewport.h)
    }

    fn file_row_rect(&self, row: usize) -> R {
        let viewport = self.pane_viewport();
        let scrolling = self.file_content_height() > viewport.h;
        R::new(
            viewport.x,
            viewport.y + row as f32 * (FILE_ROW + FILE_ROW_GAP) - self.file_scroll,
            viewport.w - if scrolling { 16.0 } else { 0.0 },
            FILE_ROW,
        )
    }

    fn rows(&self) -> i32 {
        ((self.results.len() as i32 + self.layout.columns - 1) / self.layout.columns.max(1)).max(1)
    }

    fn content_height(&self) -> f32 {
        let rows = self.rows();
        (rows * BUTTON_HEIGHT + (rows - 1).max(0) * GAP) as f32
    }

    fn max_scroll(&self) -> f32 {
        (self.content_height() - self.viewport().h).max(0.0)
    }

    fn card_rect(&self, position: usize) -> R {
        let columns = self.layout.columns.max(1) as usize;
        let (row, column) = (position / columns, position % columns);
        let viewport = self.viewport();
        R::new(
            viewport.x + (column as i32 * (BUTTON_WIDTH + GAP)) as f32,
            viewport.y + (row as i32 * ROW_PITCH) as f32 - self.scroll,
            BUTTON_WIDTH as f32,
            BUTTON_HEIGHT as f32,
        )
    }

    fn scroll_track(&self) -> R {
        let viewport = self.viewport();
        R::new(self.base_width as f32 - 15.0, viewport.y, 12.0, viewport.h)
    }

    pub fn paint(&mut self, data: &ViewData<'_>) {
        self.sync_notice(data.files);
        let pane = self.pane_open.then(|| PaneFrame {
            left: self.pane_left(),
            right: self.pane_right(),
            files: Arc::clone(&self.files),
            file_total: self.file_total,
            notice: self.file_notice.clone(),
            sort: self.file_sort,
            scroll: self.file_scroll,
            viewport: self.pane_viewport(),
            content_height: self.file_content_height(),
            terms: self
                .file_query_text()
                .split(crate::pyish::is_space)
                .filter(|part| !part.is_empty())
                .map(str::to_lowercase)
                .collect(),
        });
        let frame = FrameState {
            layout: self.layout,
            base_width: self.base_width as f32,
            compact: self.layout.columns == 1,
            results: self.results.clone(),
            has_query: self.has_query,
            scroll: self.scroll,
            rounded: self.dwm_rounded,
            viewport: self.viewport(),
            content_height: self.content_height(),
            pane,
        };
        let Self { surface, kit, .. } = self;
        let mut fields = (R::default(), None);
        surface.draw(|painter| {
            fields = paint_frame(painter, kit, data, &frame);
        });
        self.place_edit(fields.0);
        self.place_file_edit(fields.1);
    }

    fn ensure_font(&mut self) {
        let pixels = (12.0 * self.scale()).round() as i32;
        if self.edit_font.as_ref().map_or(true, |font| !font.matches(pixels, self.edit_font_pixels)) {
            let font = EditFont::create(pixels);
            font.apply(self.edit);
            font.apply(self.file_edit);
            self.edit_font = Some(font);
            self.edit_font_pixels = pixels;
            self.edit_rect = None;
            self.file_edit_rect = None;
        }
    }

    fn move_edit(edit: HWND, field: R, scale: f32) {
        let line = 18.0;
        let inner = R::new(field.x + 10.0, field.y + (field.h - line) / 2.0, (field.w - 18.0).max(1.0), line);
        let rect = physical(inner, scale);
        // SAFETY: positioning a child window owned by this thread.
        unsafe {
            let _ = SetWindowPos(
                edit,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn place_edit(&mut self, field: R) {
        self.ensure_font();
        if self.edit_rect == Some(field) {
            return;
        }
        self.edit_rect = Some(field);
        Self::move_edit(self.edit, field, self.scale());
    }

    fn place_file_edit(&mut self, field: Option<R>) {
        self.ensure_font();
        if self.file_edit_rect == field {
            return;
        }
        self.file_edit_rect = field;
        match field {
            Some(field) => {
                Self::move_edit(self.file_edit, field, self.scale());
                // SAFETY: showing a child window owned by this thread.
                unsafe {
                    let _ = ShowWindow(self.file_edit, SW_SHOW);
                }
            }
            None => {
                // SAFETY: hiding a child window owned by this thread; focus
                // must not stay in a hidden box.
                unsafe {
                    if windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == self.file_edit {
                        let _ = SetFocus(Some(self.edit));
                    }
                    let _ = ShowWindow(self.file_edit, SW_HIDE);
                }
            }
        }
    }

    pub fn mouse_move(&mut self, lparam: LPARAM) {
        let (x, y) = pointer(lparam, self.scale());
        self.pointer_x = x;
        if self.dragging_scroll {
            self.scroll = scroll_from_pointer(y, self.scroll_track(), self.content_height());
            self.invalidate();
            return;
        }
        if self.dragging_file_scroll {
            self.file_scroll = scroll_from_pointer(y, self.file_scroll_track(), self.file_content_height());
            self.request_more_if_needed();
            self.invalidate();
            return;
        }
        if let Some((origin_x, origin_y, id)) = self.drag_origin {
            // SAFETY: GetKeyState only reads this thread's input state.
            let held = unsafe { GetKeyState(VK_LBUTTON.0.into()) < 0 };
            if !held {
                self.drag_origin = None;
            } else if (x - origin_x).abs() > DRAG_THRESHOLD || (y - origin_y).abs() > DRAG_THRESHOLD {
                self.drag_origin = None;
                self.pending_drag = Some(id);
            }
        }
        if self.kit.mouse_move(self.hwnd, x, y) {
            self.invalidate();
        }
    }

    /// The file drag that the last pointer move started, if any.
    pub fn take_drag(&mut self, config: &LauncherConfig, statuses: &HashMap<String, PathStatus>) -> Vec<Action> {
        let Some(id) = self.pending_drag.take() else {
            return Vec::new();
        };
        // The release lands in the drop target, so this press never clicks.
        self.kit.pressed = None;
        self.transfer_path(id, config, statuses)
            .map(Action::DragFile)
            .into_iter()
            .collect()
    }

    /// The file or folder a card or PC file row stands for, when it can be
    /// handed to another app (web links and missing targets cannot).
    fn transfer_path(&self, id: Wid, config: &LauncherConfig, statuses: &HashMap<String, PathStatus>) -> Option<String> {
        if id >= W_FILE {
            return self.files.get((id - W_FILE) as usize).map(|hit| hit.path.clone());
        }
        if id < W_CARD {
            return None;
        }
        let item = config.items.get(*self.results.get((id - W_CARD) as usize)?)?;
        let broken = statuses.get(&item.id).copied().is_some_and(PathStatus::is_broken);
        (item.item_type != ItemType::Url && !broken).then(|| item.path.clone())
    }

    pub fn mouse_leave(&mut self) {
        self.kit.mouse_leave();
        self.invalidate();
    }

    pub fn wants_hand_cursor(&self) -> bool {
        let notice = self.file_notice.as_ref().is_some_and(|notice| notice.clickable);
        matches!(self.kit.hover, Some(id) if id >= W_CARD || (id == W_FILE_NOTICE && notice))
    }

    pub fn mouse_down(&mut self, lparam: LPARAM) {
        let (x, y) = pointer(lparam, self.scale());
        self.drag_origin = None;
        match self.kit.mouse_down(x, y) {
            Some(id) if id >= W_CARD => {
                self.drag_origin = Some((x, y, id));
                return;
            }
            Some(W_SCROLL) => {
                self.dragging_scroll = true;
                self.scroll = scroll_from_pointer(y, self.scroll_track(), self.content_height());
            }
            Some(W_FILE_SCROLL) => {
                self.dragging_file_scroll = true;
                self.file_scroll = scroll_from_pointer(y, self.file_scroll_track(), self.file_content_height());
            }
            _ => return,
        }
        // SAFETY: capturing the mouse for a window owned by this thread.
        unsafe {
            SetCapture(self.hwnd);
        }
        self.invalidate();
    }

    pub fn mouse_up(&mut self, lparam: LPARAM, config: &LauncherConfig, statuses: &HashMap<String, PathStatus>) -> Vec<Action> {
        self.drag_origin = None;
        if self.dragging_scroll || self.dragging_file_scroll {
            self.dragging_scroll = false;
            self.dragging_file_scroll = false;
            self.kit.pressed = None;
            // SAFETY: releasing this thread's mouse capture.
            unsafe {
                let _ = ReleaseCapture();
            }
            return Vec::new();
        }
        let (x, y) = pointer(lparam, self.scale());
        match self.kit.mouse_up(x, y) {
            Some(W_SETTINGS | W_EMPTY_BUTTON) => {
                self.hide(false);
                vec![Action::OpenSettings]
            }
            Some(W_FILE_TOGGLE | W_PANE_CLOSE) => vec![Action::ToggleFilePane],
            Some(id) if (W_SORT..W_SORT + 4).contains(&id) => vec![Action::SortFiles(SORT_KEYS[(id - W_SORT) as usize])],
            Some(W_FILE_NOTICE) => self.activate_notice(),
            Some(id) if id >= W_FILE => self.open_file((id - W_FILE) as usize),
            Some(id) if id >= W_CARD => self.activate((id - W_CARD) as usize, config, statuses),
            _ => Vec::new(),
        }
    }

    pub fn context_menu(&mut self, lparam: LPARAM, config: &LauncherConfig) -> Vec<Action> {
        let (x, y) = pointer(lparam, self.scale());
        match self.kit.hit_test(x, y) {
            Some(id) if id >= W_FILE => self
                .files
                .get((id - W_FILE) as usize)
                .map(|hit| Action::CopyPathMenu { name: hit.name.clone(), path: hit.path.clone(), file: true })
                .into_iter()
                .collect(),
            Some(id) if id >= W_CARD => self
                .results
                .get((id - W_CARD) as usize)
                .and_then(|index| config.items.get(*index))
                .map(|item| Action::CopyPathMenu {
                    name: item.name.clone(),
                    path: item.path.clone(),
                    file: item.item_type != ItemType::Url,
                })
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn wheel(&mut self, delta: i32) {
        let notches = delta as f32 / 120.0;
        if self.pane_open && self.pointer_x >= self.base_width as f32 {
            self.file_scroll = (self.file_scroll - notches * WHEEL_STEP).clamp(0.0, self.file_max_scroll());
            self.request_more_if_needed();
        } else {
            self.scroll = (self.scroll - notches * WHEEL_STEP).clamp(0.0, self.max_scroll());
        }
        self.invalidate();
    }

    /// Open a PC file; with Ctrl held, show it in Explorer instead.
    fn open_file(&mut self, row: usize) -> Vec<Action> {
        let Some(hit) = self.files.get(row) else {
            return Vec::new();
        };
        // SAFETY: GetKeyState only reads this thread's input state.
        let control = unsafe { GetKeyState(VK_CONTROL.0.into()) < 0 };
        let path = hit.path.clone();
        self.hide(false);
        vec![if control { Action::RevealFile(path) } else { Action::OpenFile(path) }]
    }

    fn activate_notice(&mut self) -> Vec<Action> {
        if self.file_notice.as_ref().is_some_and(|notice| notice.clickable) {
            self.hide(false);
            return vec![Action::RestartElevated];
        }
        Vec::new()
    }

    /// The widget id of pane row `row` (a notice stands in for row 0).
    fn file_target(&self, row: usize) -> Option<Wid> {
        if row >= self.file_targets() {
            None
        } else if self.files.is_empty() {
            Some(W_FILE_NOTICE)
        } else {
            Some(W_FILE + row as Wid)
        }
    }

    fn focused_file_row(&self) -> Option<usize> {
        match self.kit.focus {
            Some(W_FILE_NOTICE) => Some(0),
            Some(id) if id >= W_FILE => Some((id - W_FILE) as usize),
            _ => None,
        }
    }

    fn file_scroll_into_view(&mut self, row: usize) {
        let rect = self.file_row_rect(row);
        let viewport = self.pane_viewport();
        if rect.y < viewport.y {
            self.file_scroll -= viewport.y - rect.y;
        } else if rect.bottom() > viewport.bottom() {
            self.file_scroll += rect.bottom() - viewport.bottom();
        }
        self.file_scroll = self.file_scroll.clamp(0.0, self.file_max_scroll());
        self.request_more_if_needed();
    }

    fn navigate_files(&mut self, row: usize, vk: u16) {
        let last = self.file_targets().saturating_sub(1);
        let per_page = ((self.pane_viewport().h / (FILE_ROW + FILE_ROW_GAP)) as usize).max(1);
        let target = if vk == VK_UP.0 {
            if row == 0 {
                self.focus_file_search();
                return;
            }
            row - 1
        } else if vk == VK_DOWN.0 {
            (row + 1).min(last)
        } else if vk == VK_HOME.0 {
            0
        } else if vk == VK_END.0 {
            last
        } else if vk == VK_PRIOR.0 {
            row.saturating_sub(per_page)
        } else if vk == VK_NEXT.0 {
            (row + per_page).min(last)
        } else if vk == VK_LEFT.0 && !self.results.is_empty() {
            self.focus_widget(W_CARD);
            return;
        } else {
            return;
        };
        if let Some(id) = self.file_target(target) {
            self.focus_widget(id);
        }
    }

    /// Escape inside the pane: clear its query, then close it.
    fn pane_escape(&mut self) -> Vec<Action> {
        if edit_text(self.file_edit).is_empty() {
            vec![Action::ToggleFilePane]
        } else {
            set_edit_text(self.file_edit, "");
            self.focus_file_search();
            vec![Action::FileQueryChanged]
        }
    }

    fn activate(&mut self, position: usize, config: &LauncherConfig, statuses: &HashMap<String, PathStatus>) -> Vec<Action> {
        let Some(item) = self.results.get(position).and_then(|index| config.items.get(*index)) else {
            return Vec::new();
        };
        let id = item.id.clone();
        let broken = statuses.get(&id).is_some_and(|status| status.is_broken());
        self.hide(false);
        vec![if broken { Action::RelocateItem(id) } else { Action::ActivateItem(id) }]
    }

    /// A native box took the focus (for example by a click): move the ring.
    pub fn mark_focus(&mut self, id: Wid) {
        if self.kit.focus != Some(id) {
            self.kit.focus = Some(id);
            self.invalidate();
        }
    }

    pub fn focus_search_box(&mut self) {
        self.focus_search();
    }

    fn focus_search(&mut self) {
        self.kit.focus = Some(W_SEARCH);
        // SAFETY: focusing a child of this thread's own active window.
        unsafe {
            let _ = SetFocus(Some(self.edit));
        }
        self.invalidate();
    }

    fn focus_widget(&mut self, id: Wid) {
        if id == W_SEARCH {
            self.focus_search();
            return;
        }
        if id == W_FILE_SEARCH {
            self.focus_file_search();
            return;
        }
        self.kit.focus = Some(id);
        // SAFETY: focusing this thread's own active window.
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
        if id >= W_FILE {
            self.file_scroll_into_view((id - W_FILE) as usize);
        } else if id == W_FILE_NOTICE {
            self.file_scroll_into_view(0);
        } else if id >= W_CARD {
            self.scroll_into_view((id - W_CARD) as usize);
        }
        self.invalidate();
    }

    fn scroll_into_view(&mut self, position: usize) {
        let card = self.card_rect(position);
        let viewport = self.viewport();
        if card.y < viewport.y {
            self.scroll -= viewport.y - card.y;
        } else if card.bottom() > viewport.bottom() {
            self.scroll += card.bottom() - viewport.bottom();
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn focused_position(&self) -> Option<usize> {
        match self.kit.focus {
            Some(id) if (W_CARD..W_FILE).contains(&id) => Some((id - W_CARD) as usize),
            _ => None,
        }
    }

    fn navigate(&mut self, position: usize, direction: Direction) {
        let columns = self.layout.columns.max(1);
        let index = position as i32;
        let target = grid_navigation_target(
            index / columns,
            index % columns,
            direction,
            columns,
            self.results.len() as i32,
        );
        match target {
            Some(target) => self.focus_widget(W_CARD + target as Wid),
            None if direction == Direction::Up && index / columns == 0 => self.focus_search(),
            None if direction == Direction::Right && self.pane_open => match self.file_target(0) {
                Some(id) => self.focus_widget(id),
                None => self.focus_file_search(),
            },
            None => {}
        }
    }

    fn page(&mut self, position: usize, direction: i32) {
        let columns = self.layout.columns.max(1);
        let index = position as i32;
        let rows_per_page = (self.layout.viewport_height / ROW_PITCH).max(1);
        let last_row = self.rows() - 1;
        let target_row = (index / columns + direction * rows_per_page).clamp(0, last_row);
        let target = (target_row * columns + index % columns).min(self.results.len() as i32 - 1);
        self.focus_widget(W_CARD + target.max(0) as Wid);
    }

    fn escape(&mut self) {
        if edit_text(self.edit).is_empty() {
            self.hide(true);
        } else {
            set_edit_text(self.edit, "");
            self.apply_query("");
            self.focus_search();
        }
    }

    /// Keys pressed while a card or button holds the keyboard focus.
    pub fn key_down(&mut self, vk: u16, config: &LauncherConfig, statuses: &HashMap<String, PathStatus>) -> Vec<Action> {
        // SAFETY: GetKeyState only reads this thread's input state.
        let (control, shift) = unsafe {
            (GetKeyState(VK_CONTROL.0.into()) < 0, GetKeyState(VK_SHIFT.0.into()) < 0)
        };
        let in_pane = matches!(self.kit.focus, Some(id) if is_pane_widget(id));
        if vk == VK_ESCAPE.0 {
            if in_pane {
                return self.pane_escape();
            }
            self.escape();
        } else if vk == VK_F.0 && control {
            self.focus_search();
        } else if vk == VK_C.0 && control {
            if let Some(path) = self.kit.focus.and_then(|id| self.transfer_path(id, config, statuses)) {
                return vec![Action::CopyFile(path)];
            }
        } else if vk == VK_TAB.0 {
            if let Some(next) = self.kit.next_focus(shift) {
                self.focus_widget(next);
            }
        } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
            if self.kit.focus == Some(W_SETTINGS) || self.kit.focus == Some(W_EMPTY_BUTTON) {
                self.hide(false);
                return vec![Action::OpenSettings];
            }
            if matches!(self.kit.focus, Some(W_FILE_TOGGLE | W_PANE_CLOSE)) {
                return vec![Action::ToggleFilePane];
            }
            if self.kit.focus == Some(W_FILE_NOTICE) {
                return self.activate_notice();
            }
            if let Some(row) = self.focused_file_row() {
                return self.open_file(row);
            }
            if let Some(position) = self.focused_position() {
                return self.activate(position, config, statuses);
            }
        } else if let Some(row) = self.focused_file_row() {
            self.navigate_files(row, vk);
        } else if let Some(position) = self.focused_position() {
            if vk == VK_UP.0 {
                self.navigate(position, Direction::Up);
            } else if vk == VK_DOWN.0 {
                self.navigate(position, Direction::Down);
            } else if vk == VK_LEFT.0 {
                self.navigate(position, Direction::Left);
            } else if vk == VK_RIGHT.0 {
                self.navigate(position, Direction::Right);
            } else if vk == VK_HOME.0 {
                self.focus_widget(W_CARD);
            } else if vk == VK_END.0 && !self.results.is_empty() {
                self.focus_widget(W_CARD + self.results.len() as Wid - 1);
            } else if vk == VK_PRIOR.0 {
                self.page(position, -1);
            } else if vk == VK_NEXT.0 {
                self.page(position, 1);
            }
        }
        Vec::new()
    }

    /// Keys pressed in the search box. `true` when the key was consumed.
    pub fn search_key(&mut self, vk: u16, config: &LauncherConfig, statuses: &HashMap<String, PathStatus>) -> (bool, Vec<Action>) {
        // SAFETY: GetKeyState only reads this thread's input state.
        let shift = unsafe { GetKeyState(VK_SHIFT.0.into()) < 0 };
        if vk == VK_UP.0 || vk == VK_DOWN.0 {
            if !self.results.is_empty() {
                let target = if vk == VK_DOWN.0 { 0 } else { self.results.len() - 1 };
                self.focus_widget(W_CARD + target as Wid);
            }
            (true, Vec::new())
        } else if vk == VK_RETURN.0 {
            (true, self.activate(0, config, statuses))
        } else if vk == VK_ESCAPE.0 {
            self.escape();
            (true, Vec::new())
        } else if vk == VK_TAB.0 {
            if let Some(next) = self.kit.next_focus(shift) {
                self.focus_widget(next);
            }
            (true, Vec::new())
        } else {
            (false, Vec::new())
        }
    }

    /// Keys pressed in the pane's search box. `true` when consumed.
    pub fn file_key(&mut self, vk: u16) -> (bool, Vec<Action>) {
        // SAFETY: GetKeyState only reads this thread's input state.
        let shift = unsafe { GetKeyState(VK_SHIFT.0.into()) < 0 };
        let targets = self.file_targets();
        if vk == VK_DOWN.0 || vk == VK_UP.0 {
            let row = if vk == VK_DOWN.0 { 0 } else { targets.saturating_sub(1) };
            if let Some(id) = self.file_target(row) {
                self.focus_widget(id);
            }
            (true, Vec::new())
        } else if vk == VK_RETURN.0 {
            let actions = if !self.files.is_empty() { self.open_file(0) } else { self.activate_notice() };
            (true, actions)
        } else if vk == VK_ESCAPE.0 {
            (true, self.pane_escape())
        } else if vk == VK_TAB.0 {
            if let Some(next) = self.kit.next_focus(shift) {
                self.focus_widget(next);
            }
            (true, Vec::new())
        } else {
            (false, Vec::new())
        }
    }
}

fn is_pane_widget(id: Wid) -> bool {
    matches!(id, W_FILE_SEARCH | W_PANE_CLOSE | W_FILE_NOTICE | W_FILE_SCROLL)
        || (W_SORT..W_SORT + 4).contains(&id)
        || id >= W_FILE
}

/// The rows area of the pane, under its search box and summary line.
fn pane_viewport(left: f32, right: f32, height: f32) -> R {
    let top = (PADDING + HEADER_HEIGHT + HEADER_GAP) as f32 + PANE_SUMMARY + COLUMN_HEADER;
    R::new(left, top, right - left, (height - PADDING as f32 - top).max(FILE_ROW))
}

/// `(x, width)` of the name, location, modified and size columns in a row
/// of width `w`; a width of 0 hides the column on a narrow pane.
fn file_columns(x: f32, w: f32) -> [(f32, f32); 4] {
    const DATE: f32 = 112.0;
    const SIZE: f32 = 78.0;
    let gap = 8.0;
    if w >= 500.0 {
        let flexible = w - DATE - SIZE - gap * 3.0;
        let name = (flexible * 0.56).floor();
        let folder = flexible - name;
        let folder_x = x + name + gap;
        let date_x = folder_x + folder + gap;
        [(x, name), (folder_x, folder), (date_x, DATE), (date_x + DATE + gap, SIZE)]
    } else if w >= 320.0 {
        let name = w - DATE - SIZE - gap * 2.0;
        [(x, name), (0.0, 0.0), (x + name + gap, DATE), (x + name + gap + DATE + gap, SIZE)]
    } else {
        [(x, w - SIZE - gap), (0.0, 0.0), (0.0, 0.0), (x + w - SIZE, SIZE)]
    }
}

struct PaneFrame {
    left: f32,
    right: f32,
    files: Arc<Vec<Hit>>,
    file_total: usize,
    notice: Option<FileNotice>,
    sort: Sort,
    scroll: f32,
    viewport: R,
    content_height: f32,
    /// Lowercased query words, highlighted in result names.
    terms: Vec<String>,
}

struct FrameState {
    layout: PopupLayout,
    /// Width of the launcher part; the pane, when open, lies to its right.
    base_width: f32,
    compact: bool,
    results: Vec<usize>,
    has_query: bool,
    scroll: f32,
    rounded: bool,
    viewport: R,
    content_height: f32,
    pane: Option<PaneFrame>,
}

/// Draw one frame; returns the field rectangles for the native edits.
fn paint_frame(painter: &mut Painter<'_>, kit: &mut Kit, data: &ViewData<'_>, frame: &FrameState) -> (R, Option<R>) {
    let palette = data.palette;
    let width = frame.layout.width as f32;
    let height = frame.layout.height as f32;
    kit.begin_frame();
    painter.clear(palette.bg);
    if !frame.rounded {
        painter.stroke(R::new(0.0, 0.0, width, height), WINDOW_RADIUS as f32, 1.0, palette.border);
    }

    let field = paint_header(painter, kit, data, frame, frame.base_width);

    let viewport = frame.viewport;
    if data.config.items.is_empty() {
        let card = R::new(viewport.x, viewport.y, viewport.w, BUTTON_HEIGHT as f32);
        kit::card(painter, palette, card, CARD_RADIUS, palette.layer);
        painter.text(
            R::new(card.x, card.y + 12.0, card.w, 24.0),
            "등록된 항목이 없습니다",
            TextStyle::new(12.0, true, palette.text).centered(),
        );
        painter.text(
            R::new(card.x, card.y + 36.0, card.w, 20.0),
            "설정에서 폴더나 파일을 추가하세요.",
            TextStyle::new(10.0, false, palette.muted).centered(),
        );
    } else if frame.results.is_empty() && frame.has_query {
        let card = R::new(viewport.x, viewport.y, viewport.w, BUTTON_HEIGHT as f32);
        kit::card(painter, palette, card, CARD_RADIUS, palette.layer);
        painter.text(
            R::new(card.x, card.y + 6.0, card.w, 22.0),
            "검색 결과가 없습니다",
            TextStyle::new(11.0, true, palette.text).centered(),
        );
        let target = R::new(card.x + (card.w - 92.0) / 2.0, card.y + 34.0, 92.0, 26.0);
        button(
            painter,
            kit,
            palette,
            W_EMPTY_BUTTON,
            target,
            "설정에서 추가",
            ButtonStyle::primary(palette).sized(9.0),
            true,
        );
    } else {
        let columns = frame.layout.columns.max(1) as usize;
        for (position, item_index) in frame.results.iter().enumerate() {
            kit.focusables.push(W_CARD + position as Wid);
            let (row, column) = (position / columns, position % columns);
            let card = R::new(
                viewport.x + (column as i32 * (BUTTON_WIDTH + GAP)) as f32,
                viewport.y + (row as i32 * ROW_PITCH) as f32 - frame.scroll,
                BUTTON_WIDTH as f32,
                BUTTON_HEIGHT as f32,
            );
            if !card.overlaps(viewport) {
                continue;
            }
            let item = &data.config.items[*item_index];
            let id = W_CARD + position as Wid;
            let visible_top = card.y.max(viewport.y);
            let visible_bottom = card.bottom().min(viewport.bottom());
            kit.hit(R::new(card.x, visible_top, card.w, visible_bottom - visible_top), id);
            paint_card(painter, kit, data, card, viewport, item, id);
        }
    }

    if frame.content_height > viewport.h && !(frame.results.is_empty()) {
        let track = R::new(frame.base_width - 15.0, viewport.y, 12.0, viewport.h);
        scrollbar(painter, kit, palette, W_SCROLL, track, frame.scroll, frame.content_height);
    }
    let file_field = frame.pane.as_ref().map(|pane| paint_pane(painter, kit, data, frame, pane));
    (field, file_field)
}

/// The PC file pane: its own search box, a summary line and result rows.
fn paint_pane(painter: &mut Painter<'_>, kit: &mut Kit, data: &ViewData<'_>, frame: &FrameState, pane: &PaneFrame) -> R {
    let palette = data.palette;
    let top = PADDING as f32;
    let header_height = HEADER_HEIGHT as f32;
    let divider = frame.base_width;
    painter.fill(R::new(divider, 0.0, 1.0, frame.layout.height as f32), 0.0, palette.stroke);

    let close = R::new(pane.right - 32.0, top + (header_height - 32.0) / 2.0, 32.0, 32.0);
    kit.focusables.push(W_FILE_SEARCH);
    let field = R::new(pane.left, top + 5.0, (close.x - 6.0 - pane.left).max(40.0), 32.0);
    let field = search_field(painter, palette, field, kit.focus == Some(W_FILE_SEARCH));
    button(
        painter,
        kit,
        palette,
        W_PANE_CLOSE,
        close,
        GLYPH_CLOSE,
        ButtonStyle::ghost(palette).sized(12.0).icon(),
        true,
    );

    let viewport = pane.viewport;
    let summary_row =
        R::new(pane.left + 2.0, viewport.y - COLUMN_HEADER - PANE_SUMMARY, pane.right - pane.left - 4.0, PANE_SUMMARY - 6.0);
    painter.text(summary_row.inset(4.0, 0.0), "PC 파일", TextStyle::new(10.0, true, palette.muted));
    let summary = match (&data.files.status, pane.file_total) {
        (FileStatus::Indexing { files }, _) => format!("목록 만드는 중 · {}개", group_digits(*files)),
        (_, 0) => String::new(),
        (_, total) if total > pane.files.len() => {
            format!("{}개 · 내리면 계속 표시 · Ctrl+Enter 폴더 열기", group_digits(total))
        }
        (_, total) => format!("{}개 · Ctrl+Enter 폴더 열기", group_digits(total)),
    };
    let mut right = TextStyle::new(9.0, false, palette.muted);
    right.align = Align::End;
    painter.text(summary_row.inset(4.0, 0.0), &summary, right);

    let scrolling = pane.content_height > viewport.h;
    let row_width = viewport.w - if scrolling { 16.0 } else { 0.0 };
    // Cells start after the icon in the name column, 8 px in elsewhere.
    const ICON_LEFT: f32 = 8.0;
    const NAME_INSET: f32 = 34.0;
    let columns = file_columns(viewport.x, row_width);

    // Column headers: click to sort, as in Explorer's details view.
    let header = R::new(viewport.x, viewport.y - COLUMN_HEADER, row_width, COLUMN_HEADER - 4.0);
    painter.fill(R::new(header.x, header.bottom() + 1.0, row_width, 1.0), 0.0, palette.stroke);
    for (column, &(x, w)) in columns.iter().enumerate() {
        if w <= 0.0 {
            continue;
        }
        let id = W_SORT + column as Wid;
        let cell = R::new(x, header.y, w, header.h);
        kit.hit(cell, id);
        if kit.hover == Some(id) {
            painter.fill(cell, kit::CONTROL_RADIUS, palette.surface_hover);
        }
        let inset = if column == 0 { NAME_INSET } else { 8.0 };
        let active = pane.sort.key == SORT_KEYS[column];
        let title = COLUMN_TITLES[column];
        let style = TextStyle::new(9.5, active, if active { palette.text } else { palette.muted });
        let title_width = painter.graphics.measure(title, 9.5, active, 400.0, false).0.ceil();
        let mut label = R::new(cell.x + inset, cell.y, (cell.w - inset - 4.0).max(1.0), cell.h);
        if column == 3 {
            // Sizes are right-aligned, so is their title.
            label = R::new(cell.right() - 8.0 - title_width - 14.0, cell.y, title_width + 14.0, cell.h);
        }
        painter.text(label, title, style);
        if active {
            let glyph = if pane.sort.descending { GLYPH_SORT_DOWN } else { GLYPH_SORT_UP };
            let arrow = R::new(label.x + title_width + 3.0, cell.y, 12.0, cell.h);
            painter.text(arrow, glyph, TextStyle::new(8.0, false, palette.accent_ink).icon());
        }
    }

    let row_rect =
        |row: usize| R::new(viewport.x, viewport.y + row as f32 * (FILE_ROW + FILE_ROW_GAP) - pane.scroll, row_width, FILE_ROW);
    let visible_part = |rect: R| {
        let y = rect.y.max(viewport.y);
        R::new(rect.x, y, rect.w, rect.bottom().min(viewport.bottom()) - y)
    };
    if let (Some(notice), true) = (&pane.notice, pane.files.is_empty()) {
        let rect = R::new(viewport.x, viewport.y, row_width, 44.0);
        kit.focusables.push(W_FILE_NOTICE);
        if rect.overlaps(viewport) {
            kit.hit(visible_part(rect), W_FILE_NOTICE);
            let hovered = notice.clickable && kit.hover == Some(W_FILE_NOTICE);
            let focused = kit.focus == Some(W_FILE_NOTICE);
            painter.clip(viewport, |painter| {
                let fill = if notice.clickable {
                    if hovered { palette.warning_soft_hover } else { palette.warning_soft }
                } else {
                    palette.surface_alt
                };
                painter.fill(rect, kit::CONTROL_RADIUS, fill);
                painter.stroke(rect, kit::CONTROL_RADIUS, if focused { 2.0 } else { 1.0 }, if focused { palette.focus } else { palette.stroke });
                let color = if notice.clickable { palette.warning } else { palette.muted };
                painter.text(rect.inset(14.0, 0.0), &notice.text, TextStyle::new(10.0, notice.clickable, color));
            });
        }
    }
    let pitch = FILE_ROW + FILE_ROW_GAP;
    for row in 0..pane.files.len() {
        kit.focusables.push(W_FILE + row as Wid);
    }
    let first = (pane.scroll / pitch).floor().max(0.0) as usize;
    let last = (((pane.scroll + viewport.h) / pitch).ceil() as usize + 1).min(pane.files.len());
    for row in first..last {
        let hit = &pane.files[row];
        let id = W_FILE + row as Wid;
        let rect = row_rect(row);
        if !rect.overlaps(viewport) {
            continue;
        }
        kit.hit(visible_part(rect), id);
        let hovered = kit.hover == Some(id);
        let focused = kit.focus == Some(id);
        let [(name_x, name_w), (folder_x, folder_w), (date_x, date_w), (size_x, size_w)] = columns;
        let folder = hit
            .path
            .rsplit_once('\\')
            .map(|(parent, _)| if parent.ends_with(':') { format!("{parent}\\") } else { parent.to_string() })
            .unwrap_or_default();
        let folder = if folder_w > 0.0 {
            painter.graphics.ellipsize_middle(&folder, folder_w - 12.0, 9.5, false)
        } else {
            String::new()
        };
        let key = icon_key(&hit.path, if hit.is_dir { ItemType::Folder } else { ItemType::File });
        let icon = data.icons.get(&key).cloned();
        let name_rect = R::new(name_x + NAME_INSET, rect.y, (name_w - NAME_INSET - 4.0).max(1.0), rect.h);
        let marks = match_marks(painter, &hit.name, &pane.terms, 10.5, name_rect.w);
        let modified = hit.modified.map(format_modified).unwrap_or_default();
        let size = if hit.is_dir { String::new() } else { hit.size.map(format_size).unwrap_or_default() };
        let icon_rect = R::new(name_x + ICON_LEFT, rect.y + (rect.h - 18.0) / 2.0, 18.0, 18.0);
        painter.clip(viewport, |painter| {
            if focused {
                painter.fill(rect, kit::CONTROL_RADIUS, palette.select);
                kit::select_bar(painter, palette, rect);
            } else if hovered {
                painter.fill(rect, kit::CONTROL_RADIUS, palette.surface_hover);
            }
            for (start, width) in &marks {
                painter.fill(R::new(name_rect.x + start - 1.0, rect.y + 6.0, width + 2.0, rect.h - 12.0), 2.0, palette.highlight);
            }
            if icon.is_none() {
                let glyph = if hit.is_dir { GLYPH_FOLDER } else { GLYPH_FILE };
                painter.text(icon_rect, glyph, TextStyle::new(13.0, false, palette.muted).icon());
            }
            painter.text(name_rect, &hit.name, TextStyle::new(10.5, false, palette.text));
            let small = TextStyle::new(9.5, false, palette.muted);
            if folder_w > 0.0 {
                painter.text(R::new(folder_x + 8.0, rect.y, folder_w - 10.0, rect.h), &folder, small);
            }
            if date_w > 0.0 {
                painter.text(R::new(date_x + 8.0, rect.y, date_w - 10.0, rect.h), &modified, small);
            }
            if size_w > 0.0 {
                let mut right = small;
                right.align = Align::End;
                painter.text(R::new(size_x, rect.y, size_w - 8.0, rect.h), &size, right);
            }
        });
        if let Some(image) = &icon {
            if viewport.encloses(icon_rect) {
                painter.image(&key, image, icon_rect);
            }
        }
    }
    if scrolling {
        let track = R::new(viewport.right() - 12.0, viewport.y, 12.0, viewport.h);
        scrollbar(painter, kit, palette, W_FILE_SCROLL, track, pane.scroll, pane.content_height);
    }
    field
}

fn paint_header(painter: &mut Painter<'_>, kit: &mut Kit, data: &ViewData<'_>, frame: &FrameState, width: f32) -> R {
    let palette = data.palette;
    let top = PADDING as f32;
    let header_height = HEADER_HEIGHT as f32;
    let left = PADDING as f32;
    let right = width - PADDING as f32;
    let settings_size = if frame.compact { 28.0 } else { 32.0 };
    let settings = R::new(right - settings_size, top + (header_height - settings_size) / 2.0, settings_size, settings_size);

    let mut field_left = left;
    let mut field_right = settings.x - 6.0;
    kit.focusables.push(W_SEARCH);
    // The magnifier opens the PC file pane; it is absent when that is off.
    let toggle = data.files.enabled.then(|| {
        let toggle = R::new(settings.x - 4.0 - settings_size, settings.y, settings_size, settings_size);
        field_right = toggle.x - 6.0;
        toggle
    });
    if !frame.compact {
        let brand = painter.graphics.brand();
        painter.image("\0brand", &brand, R::new(left, top + 6.0, 30.0, 30.0));
        let name_width = painter.graphics.measure("DockFind", 14.0, true, 400.0, false).0.ceil();
        let count = format!("{}개", frame.results.len());
        let count_width = painter.graphics.measure(&count, 10.0, false, 100.0, false).0.ceil() + 4.0;
        let badge = R::new(field_right - count_width, top, count_width, header_height);
        field_right = badge.x - 8.0;
        painter.text(badge, &count, TextStyle::new(10.0, false, palette.muted).centered());
        let after_mark = left + 30.0 + 9.0;
        let badge_width = kit::DAKSLE_BADGE_WIDTH;
        // Keep a usable search field on the narrowest two-column panel: the
        // DAKSLE mark goes first, then the product name when it still fits.
        if field_right - (after_mark + badge_width + 8.0) >= 110.0 {
            kit::daksle_badge(painter, R::new(after_mark, top + 12.0, badge_width, 18.0));
            field_left = after_mark + badge_width + 8.0;
            if field_right - (field_left + name_width + 10.0) >= 110.0 {
                painter.text(
                    R::new(field_left, top, name_width + 2.0, header_height),
                    "DockFind",
                    TextStyle::new(14.0, true, palette.text),
                );
                field_left += name_width + 10.0;
            }
        } else {
            field_left = after_mark;
        }
    }
    let field = R::new(field_left, top + 5.0, (field_right - field_left).max(40.0), 32.0);
    let field = search_field(painter, palette, field, kit.focus == Some(W_SEARCH));

    let icon_size = if frame.compact { 14.0 } else { 15.0 };
    if let Some(toggle) = toggle {
        let style = if frame.pane.is_some() {
            ButtonStyle::soft(palette)
        } else {
            ButtonStyle::ghost(palette)
        };
        button(painter, kit, palette, W_FILE_TOGGLE, toggle, GLYPH_SEARCH, style.sized(icon_size).icon(), true);
    }
    button(
        painter,
        kit,
        palette,
        W_SETTINGS,
        settings,
        GLYPH_SETTINGS,
        ButtonStyle::ghost(palette).sized(icon_size).icon(),
        true,
    );
    field
}

fn paint_card(
    painter: &mut Painter<'_>,
    kit: &Kit,
    data: &ViewData<'_>,
    card: R,
    viewport: R,
    item: &LauncherItem,
    id: Wid,
) {
    let palette = data.palette;
    let status = data.statuses.get(&item.id).copied();
    let broken = status.is_some_and(PathStatus::is_broken);
    let timed_out = status == Some(PathStatus::Timeout);
    let (border, status_color) = if timed_out {
        (palette.warning, palette.warning)
    } else if broken {
        (palette.danger, palette.danger)
    } else {
        (palette.border, palette.muted)
    };
    let hovered = kit.hover == Some(id);
    let focused = kit.focus == Some(id);
    let key = icon_key(&item.path, item.item_type);
    let icon = data.icons.get(&key).cloned();
    let _ = border;

    // The clip keeps partially scrolled cards out of the header.
    let tile = R::new(card.x + 10.0, card.y + (card.h - 30.0) / 2.0, 30.0, 30.0);
    let needs_clip = !viewport.encloses(card);
    let body = |painter: &Painter<'_>| {
        let fill = if focused {
            palette.select
        } else if hovered {
            palette.layer_hover
        } else {
            palette.layer
        };
        if focused {
            painter.fill(card, CARD_RADIUS, fill);
            kit::select_bar(painter, palette, card);
        } else {
            kit::card(painter, palette, card, CARD_RADIUS, fill);
        }
        let name = R::new(card.x + 48.0, card.y + 11.0, card.w - 54.0, 24.0);
        painter.text(name, &item.name, TextStyle::new(11.0, true, palette.text).valign(Align::End));
        let detail = R::new(card.x + 48.0, card.y + 36.0, card.w - 52.0, 20.0);
        painter.text(
            detail,
            status_text(item, status),
            // Warning texts are longer than the type labels and must still fit.
            TextStyle::new(if broken || timed_out { 9.0 } else { 10.0 }, false, status_color).valign(Align::Start),
        );
        if icon.is_none() {
            let glyph = match item.item_type {
                ItemType::Url => GLYPH_LINK,
                ItemType::Folder => GLYPH_FOLDER,
                ItemType::File => GLYPH_FILE,
            };
            painter.text(tile, glyph, TextStyle::new(18.0, false, palette.muted).icon());
        }
    };
    if needs_clip {
        painter.clip(viewport, body);
    } else {
        body(painter);
    }
    if let Some(image) = &icon {
        if viewport.encloses(tile) {
            painter.image(&key, image, tile);
        }
    }
    // A missing or slow target keeps its card and gets a small status dot.
    if (broken || timed_out) && viewport.encloses(tile.inset(-4.0, -4.0)) {
        let dot = R::new(tile.right() - 9.0, tile.bottom() - 9.0, 13.0, 13.0);
        painter.fill(dot.inset(-1.5, -1.5), 8.0, if focused { palette.select } else { palette.layer });
        painter.fill(dot, 6.5, status_color);
        let mark = if palette.dark { palette.bg } else { palette.white };
        painter.text(dot, "!", TextStyle::new(8.0, true, mark).centered());
    }
}

/// The frame of a search box. The magnifier button beside it opens the PC
/// file pane, so the field itself carries no glyph.
fn search_field(painter: &Painter<'_>, palette: &Palette, field: R, focused: bool) -> R {
    kit::text_field(painter, palette, field, focused);
    field
}

/// Horizontal spans (offset, width) of each query word found in `name`.
fn match_marks(painter: &Painter<'_>, name: &str, terms: &[String], size: f32, max_width: f32) -> Vec<(f32, f32)> {
    let lower = name.to_lowercase();
    // Only highlight when lowercasing kept the character boundaries aligned.
    if lower.chars().count() != name.chars().count() {
        return Vec::new();
    }
    let mut marks = Vec::new();
    for term in terms {
        let Some(byte) = lower.find(term.as_str()) else {
            continue;
        };
        let start_chars = lower[..byte].chars().count();
        let length = term.chars().count();
        let prefix: String = name.chars().take(start_chars).collect();
        let matched: String = name.chars().skip(start_chars).take(length).collect();
        let measure = |text: &str| {
            if text.is_empty() {
                0.0
            } else {
                painter.graphics.measure(text, size, true, 2000.0, false).0
            }
        };
        let start = measure(&prefix);
        if start >= max_width {
            continue;
        }
        let width = measure(&format!("{prefix}{matched}")) - start;
        marks.push((start, width.min(max_width - start)));
    }
    marks
}

fn popup_message(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY (for the DefWindowProcW calls): forwarding unmodified parameters
    // received for this window.
    match message {
        WM_CTLCOLOREDIT => edit_colors(wparam),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => run_paint(hwnd, || {
            with_app(|app| app.paint_popup());
        }),
        WM_MOUSEMOVE => {
            dispatch(|app| {
                app.popup.mouse_move(lparam);
                app.popup.take_drag(&app.config, &app.statuses)
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| app.popup.mouse_leave());
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            with_app(|app| app.popup.mouse_down(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            dispatch(|app| app.popup.mouse_up(lparam, &app.config, &app.statuses));
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            dispatch(|app| app.popup.context_menu(lparam, &app.config));
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            with_app(|app| app.popup.wheel(wheel_delta(wparam)));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            dispatch(|app| app.popup.key_down(wparam.0 as u16, &app.config, &app.statuses));
            LRESULT(0)
        }
        WM_COMMAND => {
            if (wparam.0 >> 16) as u32 & 0xFFFF == EN_SETFOCUS {
                let id = if wparam.0 & 0xFFFF == 2 { W_FILE_SEARCH } else { W_SEARCH };
                with_app(|app| app.popup.mark_focus(id));
            } else if (wparam.0 >> 16) as u32 & 0xFFFF == EN_CHANGE {
                if wparam.0 & 0xFFFF == 2 {
                    with_app(App::on_file_query_changed);
                } else {
                    with_app(|app| app.popup.on_search_changed());
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hand = (lparam.0 & 0xFFFF) as u32 == HTCLIENT
                && with_app(|app| app.popup.wants_hand_cursor()).unwrap_or(false);
            if hand {
                // SAFETY: loading and applying a stock system cursor.
                unsafe {
                    SetCursor(LoadCursorW(None, IDC_HAND).ok());
                }
                return LRESULT(1);
            }
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                with_app(App::on_popup_deactivated);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        // Placement is explicit; the suggested rectangle must not override it.
        WM_DPICHANGED => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_panic(LRESULT(0), || popup_message(hwnd, message, wparam, lparam))
}

unsafe extern "system" fn search_edit_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    guard_panic(LRESULT(0), || {
        // SAFETY: forwarding unmodified parameters to the next subclass proc.
        let forward = || unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        match message {
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                // SAFETY: GetKeyState only reads this thread's input state.
                let control = unsafe { GetKeyState(VK_CONTROL.0.into()) < 0 };
                if control && vk == VK_F.0 {
                    return LRESULT(0);
                }
                let consumed = std::cell::Cell::new(false);
                dispatch(|app| {
                    let (handled, actions) = app.popup.search_key(vk, &app.config, &app.statuses);
                    consumed.set(handled);
                    actions
                });
                if consumed.get() {
                    LRESULT(0)
                } else {
                    forward()
                }
            }
            // The matching WM_CHAR would otherwise beep in a single-line edit.
            WM_CHAR if matches!(wparam.0, 0x0D | 0x1B | 0x09) => LRESULT(0),
            WM_MOUSEWHEEL => {
                with_app(|app| app.popup.wheel(wheel_delta(wparam)));
                LRESULT(0)
            }
            WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION => {
                let result = forward();
                with_app(|app| app.popup.on_search_changed());
                result
            }
            _ => forward(),
        }
    })
}

unsafe extern "system" fn file_edit_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    guard_panic(LRESULT(0), || {
        // SAFETY: forwarding unmodified parameters to the next subclass proc.
        let forward = || unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        match message {
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                let consumed = std::cell::Cell::new(false);
                dispatch(|app| {
                    let (handled, actions) = app.popup.file_key(vk);
                    consumed.set(handled);
                    actions
                });
                if consumed.get() {
                    LRESULT(0)
                } else {
                    forward()
                }
            }
            WM_CHAR if matches!(wparam.0, 0x0D | 0x1B | 0x09) => LRESULT(0),
            WM_MOUSEWHEEL => {
                with_app(|app| app.popup.wheel(wheel_delta(wparam)));
                LRESULT(0)
            }
            WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION => {
                let result = forward();
                with_app(App::on_file_query_changed);
                result
            }
            _ => forward(),
        }
    })
}

/// What the right-click menu on a card or file row chose.
pub enum MenuChoice {
    CopyPath,
    CopyFile,
}

/// Show the right-click menu at the cursor: copy the file itself (to paste
/// as an attachment) when it is a file or folder, and copy its path.
pub fn run_copy_path_menu(owner: HWND, name: &str, file: bool) -> Option<MenuChoice> {
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, TrackPopupMenu, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    };
    let copy_file = wide("파일 복사 (Ctrl+V로 첨부)");
    let label = wide(&format!("'{}' 경로 복사", crate::pyish::ellipsize(name, 18)));
    let cursor = crate::platform::cursor_position()?;
    // SAFETY: the labels outlive the calls and the menu is destroyed below.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        if file {
            let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(copy_file.as_ptr()));
        }
        let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(label.as_ptr()));
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, cursor.x, cursor.y, None, owner, None);
        let _ = DestroyMenu(menu);
        match command.0 {
            1 => Some(MenuChoice::CopyPath),
            2 => Some(MenuChoice::CopyFile),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_each_status() {
        let item = LauncherItem::new("", "x", r"C:\x", ItemType::File, 0).unwrap();
        let url = LauncherItem::new("", "x", "https://x.y", ItemType::Url, 0).unwrap();
        let folder = LauncherItem::new("", "x", r"C:\x", ItemType::Folder, 0).unwrap();
        assert_eq!(status_text(&item, Some(PathStatus::Missing)), "경로 없음 · 재지정");
        assert_eq!(status_text(&item, Some(PathStatus::Timeout)), "응답 지연 · 열기 시도");
        assert_eq!(status_text(&item, Some(PathStatus::Error)), "확인 실패 · 재지정");
        assert_eq!(status_text(&item, Some(PathStatus::Valid)), "파일");
        assert_eq!(status_text(&url, None), "웹 링크");
        assert_eq!(status_text(&folder, None), "폴더");
    }
}
