use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{
    PremultipliedRgbaColor, RepaintBufferType, SoftwareRenderer, TargetPixel,
};
use slint::platform::{
    Clipboard, EventLoopProxy, Key, Platform, PointerEventButton, Renderer, WindowAdapter,
    WindowEvent, WindowProperties,
};
use slint::{
    EventLoopError, LogicalPosition, LogicalSize, PhysicalSize, PlatformError, SharedString,
    Window, WindowSize,
};
use windows::core::{w, Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISwapChain1, IDXGISwapChain2, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F12, VK_HOME, VK_LEFT, VK_LWIN,
    VK_MENU, VK_NEXT, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT,
    VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, LoadCursorW,
    MsgWaitForMultipleObjectsEx, PeekMessageW, PostMessageW, RegisterClassW, SetCursor,
    SetWindowPos, ShowWindow, TranslateMessage, CS_DBLCLKS, HTCLIENT, IDC_ARROW, MSG, MWMO_INPUTAVAILABLE,
    PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_ACTIVATE,
    WM_APP, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SIZE, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW,
    WS_CLIPCHILDREN, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WINDOW_CLASS: PCWSTR = w!("SparkClipDCompWindow");
const WM_APP_INVOKE: u32 = WM_APP + 101;
const WM_APP_QUIT: u32 = WM_APP + 102;
const DEFAULT_LOGICAL_W: f32 = 440.0;
const DEFAULT_LOGICAL_H: f32 = 580.0;

static ACTIVE_HWND: AtomicIsize = AtomicIsize::new(0);
static START_TIME: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

pub fn current_hwnd() -> isize {
    ACTIVE_HWND.load(Ordering::Acquire)
}

#[repr(transparent)]
#[derive(Copy, Clone, Default, Eq, PartialEq)]
struct PremultipliedBgraPixel(pub u32);

impl From<PremultipliedBgraPixel> for PremultipliedRgbaColor {
    #[inline]
    fn from(pixel: PremultipliedBgraPixel) -> Self {
        let v = pixel.0;
        PremultipliedRgbaColor {
            alpha: (v >> 24) as u8,
            red: (v >> 16) as u8,
            green: (v >> 8) as u8,
            blue: v as u8,
        }
    }
}

impl From<PremultipliedRgbaColor> for PremultipliedBgraPixel {
    #[inline]
    fn from(pixel: PremultipliedRgbaColor) -> Self {
        Self(
            ((pixel.alpha as u32) << 24)
                | ((pixel.red as u32) << 16)
                | ((pixel.green as u32) << 8)
                | (pixel.blue as u32),
        )
    }
}

impl TargetPixel for PremultipliedBgraPixel {
    #[inline(always)]
    fn blend(&mut self, color: PremultipliedRgbaColor) {
        if color.alpha == 0 {
            return;
        }
        if color.alpha == 255 {
            *self = Self::from(color);
            return;
        }
        let inv_a = 255u32 - color.alpha as u32;
        let dst = self.0;
        let da = (dst >> 24) & 0xFF;
        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;

        let mul255 = |c: u32| -> u32 {
            let t = c * inv_a + 128;
            (t + (t >> 8)) >> 8
        };

        let a = (color.alpha as u32 + mul255(da)).min(255);
        let r = (color.red as u32 + mul255(dr)).min(255);
        let g = (color.green as u32 + mul255(dg)).min(255);
        let b = (color.blue as u32 + mul255(db)).min(255);
        self.0 = (a << 24) | (r << 16) | (g << 8) | b;
    }

    #[inline(always)]
    fn blend_slice(slice: &mut [Self], color: PremultipliedRgbaColor) {
        if color.alpha == 0 {
            return;
        }
        if color.alpha == 255 {
            slice.fill(Self::from(color));
            return;
        }
        let inv_a = 255u32 - color.alpha as u32;
        let sa = color.alpha as u32;
        let sr = color.red as u32;
        let sg = color.green as u32;
        let sb = color.blue as u32;
        for px in slice.iter_mut() {
            let dst = px.0;
            let da = (dst >> 24) & 0xFF;
            let dr = (dst >> 16) & 0xFF;
            let dg = (dst >> 8) & 0xFF;
            let db = dst & 0xFF;

            let ta = da * inv_a + 128;
            let tr = dr * inv_a + 128;
            let tg = dg * inv_a + 128;
            let tb = db * inv_a + 128;

            let a = (sa + ((ta + (ta >> 8)) >> 8)).min(255);
            let r = (sr + ((tr + (tr >> 8)) >> 8)).min(255);
            let g = (sg + ((tg + (tg >> 8)) >> 8)).min(255);
            let b = (sb + ((tb + (tb >> 8)) >> 8)).min(255);
            px.0 = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }

    #[inline(always)]
    fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    #[inline(always)]
    fn background() -> Self {
        Self(0)
    }
}

struct DCompPresenter {
    _device: ID3D11Device,
    dxgi_device3: Option<IDXGIDevice3>,
    context: ID3D11DeviceContext,
    composition: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    swap_chain: IDXGISwapChain1,
    frame_waitable: HANDLE,
    width: u32,
    height: u32,
    frame_slot_ready: bool,
}

impl DCompPresenter {
    unsafe fn create(hwnd: HWND, width: u32, height: u32) -> windows::core::Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        let mut device = None;
        let mut context = None;
        let mut feature_level = D3D_FEATURE_LEVEL::default();

        if D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut feature_level),
            Some(&mut context),
        )
        .is_err()
        {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut feature_level),
                Some(&mut context),
            )?;
        }

        let device = device.expect("D3D11CreateDevice succeeded without device");
        let context = context.expect("D3D11CreateDevice succeeded without context");

        let dxgi_device: IDXGIDevice = device.cast()?;
        let dxgi_device3: Option<IDXGIDevice3> = dxgi_device.cast().ok();
        let adapter = dxgi_device.GetAdapter()?;
        let factory: IDXGIFactory2 = adapter.GetParent()?;

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: BOOL(0),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
        };
        let swap_chain = factory.CreateSwapChainForComposition(&device, &desc, None)?;
        let swap_chain2: IDXGISwapChain2 = swap_chain.cast()?;
        swap_chain2.SetMaximumFrameLatency(1)?;

        let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
        let target = composition.CreateTargetForHwnd(hwnd, true)?;
        let visual = composition.CreateVisual()?;
        visual.SetContent(&swap_chain)?;
        target.SetRoot(&visual)?;
        composition.Commit()?;

        // Acquire waitable handle AFTER all fallible calls so partial init can never leak it
        let frame_waitable = swap_chain2.GetFrameLatencyWaitableObject();

        Ok(Self {
            _device: device,
            dxgi_device3,
            context,
            composition,
            _target: target,
            _visual: visual,
            swap_chain,
            frame_waitable,
            width: w,
            height: h,
            // GetFrameLatencyWaitableObject with latency=1 starts signaled;
            // keep frame_slot_ready false so frame 1 consumes it via is_slot_ready().
            frame_slot_ready: false,
        })
    }

    unsafe fn resize_if_needed(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return Ok(());
        }
        self.swap_chain.ResizeBuffers(
            0,
            w,
            h,
            DXGI_FORMAT_UNKNOWN,
            DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
        )?;
        self.width = w;
        self.height = h;
        self.frame_slot_ready = true;
        Ok(())
    }

    unsafe fn is_slot_ready(&mut self) -> bool {
        if self.frame_slot_ready {
            return true;
        }
        if self.frame_waitable.is_invalid() {
            return true;
        }
        if WaitForSingleObject(self.frame_waitable, 0) == WAIT_OBJECT_0 {
            self.frame_slot_ready = true;
            true
        } else {
            false
        }
    }

    unsafe fn present(&mut self, pixels: &[PremultipliedBgraPixel], width: u32) -> windows::core::Result<()> {
        let back_buffer: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
        self.context.UpdateSubresource(
            &back_buffer,
            0,
            None,
            pixels.as_ptr().cast::<c_void>(),
            width.saturating_mul(4),
            0,
        );
        drop(back_buffer);
        self.swap_chain.Present(1, DXGI_PRESENT(0)).ok()?;
        self.composition.Commit()?;
        self.frame_slot_ready = false;
        Ok(())
    }

    unsafe fn trim(&self) {
        if let Some(ref d3) = self.dxgi_device3 {
            d3.Trim();
        }
    }
}

impl Drop for DCompPresenter {
    fn drop(&mut self) {
        if !self.frame_waitable.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.frame_waitable);
            }
        }
    }
}

struct WindowUserData {
    adapter: Weak<DCompWindowAdapter>,
}

struct DCompWindowAdapter {
    window: Window,
    renderer: SoftwareRenderer,
    hwnd: HWND,
    size: Cell<PhysicalSize>,
    scale: Cell<f32>,
    visible: Cell<bool>,
    needs_redraw: Cell<bool>,
    mouse_tracked: Cell<bool>,
    high_surrogate: Cell<Option<u16>>,
    pixel_buf: RefCell<Vec<PremultipliedBgraPixel>>,
    presenter: RefCell<Option<DCompPresenter>>,
}

impl DCompWindowAdapter {
    fn new() -> Result<Rc<Self>, PlatformError> {
        let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        register_window_class(hinstance);

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                WINDOW_CLASS,
                w!("SparkClip"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                DEFAULT_LOGICAL_W as i32,
                DEFAULT_LOGICAL_H as i32,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
        }
        .map_err(|e| PlatformError::Other(format!("CreateWindowExW failed: {e}")))?;

        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let phys_w = (DEFAULT_LOGICAL_W * scale).round().max(1.0) as u32;
        let phys_h = (DEFAULT_LOGICAL_H * scale).round().max(1.0) as u32;

        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                phys_w as i32,
                phys_h as i32,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }

        let adapter = Rc::new_cyclic(|weak: &Weak<Self>| Self {
            window: Window::new(weak.clone()),
            renderer: SoftwareRenderer::new_with_repaint_buffer_type(
                RepaintBufferType::ReusedBuffer,
            ),
            hwnd,
            size: Cell::new(PhysicalSize::new(phys_w, phys_h)),
            scale: Cell::new(scale),
            visible: Cell::new(false),
            needs_redraw: Cell::new(true),
            mouse_tracked: Cell::new(false),
            high_surrogate: Cell::new(None),
            pixel_buf: RefCell::new(Vec::new()),
            presenter: RefCell::new(None),
        });

        let ud = Box::into_raw(Box::new(WindowUserData {
            adapter: Rc::downgrade(&adapter),
        }));
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                ud as isize,
            );
        }

        ACTIVE_HWND.store(hwnd.0 as isize, Ordering::Release);
        ACTIVE_ADAPTER.with(|slot| {
            *slot.borrow_mut() = Some(Rc::downgrade(&adapter));
        });

        adapter
            .window
            .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
        adapter.window.dispatch_event(WindowEvent::Resized {
            size: LogicalSize::new(DEFAULT_LOGICAL_W, DEFAULT_LOGICAL_H),
        });

        Ok(adapter)
    }

    fn trim_gpu(&self) {
        if let Ok(mut buf) = self.pixel_buf.try_borrow_mut() {
            buf.clear();
            buf.shrink_to_fit();
        }
        self.renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
        if let Some(ref p) = *self.presenter.borrow() {
            unsafe { p.trim(); }
        }
    }

    fn wants_frame(&self) -> bool {
        self.visible.get() && (self.needs_redraw.get() || self.window.has_active_animations())
    }

    fn has_active_presenter(&self) -> bool {
        self.presenter.borrow().is_some()
    }

    fn is_frame_slot_ready(&self) -> bool {
        if let Some(ref mut p) = *self.presenter.borrow_mut() {
            unsafe { p.is_slot_ready() }
        } else {
            true
        }
    }

    fn waitable_handle(&self) -> Option<HANDLE> {
        self.presenter
            .borrow()
            .as_ref()
            .map(|p| p.frame_waitable)
            .filter(|h| !h.is_invalid())
    }

    fn mark_frame_slot_ready(&self) {
        if let Some(ref mut p) = *self.presenter.borrow_mut() {
            p.frame_slot_ready = true;
        }
    }

    fn render_and_present(&self) {
        let mut rect = RECT::default();
        let (w, h) = if unsafe { GetClientRect(self.hwnd, &mut rect) }.is_ok() {
            let cw = (rect.right - rect.left).max(1) as u32;
            let ch = (rect.bottom - rect.top).max(1) as u32;
            (cw, ch)
        } else {
            let sz = self.size.get();
            (sz.width.max(1), sz.height.max(1))
        };

        let mut presenter_ref = self.presenter.borrow_mut();
        if presenter_ref.is_none() {
            if let Ok(p) = unsafe { DCompPresenter::create(self.hwnd, w, h) } {
                *presenter_ref = Some(p);
            } else {
                self.needs_redraw.set(false);
                return;
            }
        }
        let Some(ref mut presenter) = *presenter_ref else {
            return;
        };

        if unsafe { !presenter.is_slot_ready() } {
            return;
        }

        if unsafe { presenter.resize_if_needed(w, h) }.is_err() {
            // Drop old DirectComposition target BEFORE creating a new one for the same HWND
            *presenter_ref = None;
            *presenter_ref = unsafe { DCompPresenter::create(self.hwnd, w, h) }.ok();
            self.renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
            return;
        }

        slint::platform::update_timers_and_animations();

        let needed = (w as usize) * (h as usize);
        let mut buf = self.pixel_buf.borrow_mut();
        if buf.len() != needed {
            buf.resize(needed, PremultipliedBgraPixel::background());
            buf.fill(PremultipliedBgraPixel::background());
            self.renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
        } else {
            self.renderer
                .set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
        }

        let region = self.renderer.render(&mut buf, w as usize);
        let bb = region.bounding_box_size();
        self.needs_redraw.set(false);

        if bb.width > 0
            && bb.height > 0
            && unsafe { presenter.present(&buf, w) }.is_err()
        {
            *presenter_ref = None;
            *presenter_ref = unsafe { DCompPresenter::create(self.hwnd, w, h) }.ok();
            self.renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
            self.needs_redraw.set(true);
        }
        unsafe {
            let _ = ValidateRect(Some(self.hwnd), None);
        }
    }

    fn logical_pos(&self, phys_x: i32, phys_y: i32) -> LogicalPosition {
        let s = self.scale.get().max(0.25);
        LogicalPosition::new(phys_x as f32 / s, phys_y as f32 / s)
    }
}

impl WindowAdapter for DCompWindowAdapter {
    fn window(&self) -> &Window {
        &self.window
    }

    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }

    fn size(&self) -> PhysicalSize {
        self.size.get()
    }

    fn set_size(&self, size: WindowSize) {
        let s = self.scale.get();
        let phys = size.to_physical(s);
        let logical = size.to_logical(s);
        self.size.set(phys);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                phys.width.max(1) as i32,
                phys.height.max(1) as i32,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.window.dispatch_event(WindowEvent::Resized { size: logical });
        self.needs_redraw.set(true);
    }

    fn set_visible(&self, visible: bool) -> Result<(), PlatformError> {
        self.visible.set(visible);
        if visible {
            self.needs_redraw.set(true);
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
        } else {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        Ok(())
    }

    fn request_redraw(&self) {
        self.needs_redraw.set(true);
    }

    fn update_window_properties(&self, properties: WindowProperties<'_>) {
        if properties.is_fullscreen() {
            return;
        }
        let constraints = properties.layout_constraints();
        let pref = constraints.preferred;
        if pref.width > 10.0 && pref.height > 10.0 {
            let s = self.scale.get();
            let target = PhysicalSize::new(
                (pref.width * s).round() as u32,
                (pref.height * s).round() as u32,
            );
            if target != self.size.get() {
                self.set_size(target.into());
            }
        }
    }
}

type UiQueue = Arc<Mutex<VecDeque<Box<dyn FnOnce() + Send>>>>;

thread_local! {
    static ACTIVE_ADAPTER: RefCell<Option<Weak<DCompWindowAdapter>>> = const { RefCell::new(None) };
    static UI_QUEUE: RefCell<Option<UiQueue>> = const { RefCell::new(None) };
}

pub fn trim_gpu_if_hidden() {
    ACTIVE_ADAPTER.with(|slot| {
        if let Some(ref weak) = *slot.borrow()
            && let Some(adapter) = weak.upgrade()
                && !adapter.visible.get() {
                    adapter.trim_gpu();
                }
    });
}

pub fn mark_adapter_hidden() {
    ACTIVE_ADAPTER.with(|slot| {
        if let Some(ref weak) = *slot.borrow()
            && let Some(adapter) = weak.upgrade() {
                adapter.visible.set(false);
            }
    });
}

struct Win32EventLoopProxy {
    queue: UiQueue,
    quit_flag: Arc<AtomicBool>,
}

impl EventLoopProxy for Win32EventLoopProxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        self.quit_flag.store(true, Ordering::SeqCst);
        let h = current_hwnd();
        if h != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(h as *mut c_void)),
                    WM_APP_QUIT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        Ok(())
    }

    fn invoke_from_event_loop(
        &self,
        event: Box<dyn FnOnce() + Send>,
    ) -> Result<(), EventLoopError> {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(event);
        }
        let h = current_hwnd();
        if h != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(h as *mut c_void)),
                    WM_APP_INVOKE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        Ok(())
    }
}

struct Win32DCompPlatform {
    queue: UiQueue,
    quit_flag: Arc<AtomicBool>,
}

impl Win32DCompPlatform {
    fn new() -> Self {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        UI_QUEUE.with(|slot| {
            *slot.borrow_mut() = Some(Arc::clone(&queue));
        });
        Self {
            queue,
            quit_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    fn drain_invokes(&self) {
        loop {
            let task = self.queue.lock().ok().and_then(|mut q| q.pop_front());
            let Some(f) = task else { break };
            f();
        }
    }
}

impl Platform for Win32DCompPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(DCompWindowAdapter::new()?)
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Win32EventLoopProxy {
            queue: Arc::clone(&self.queue),
            quit_flag: Arc::clone(&self.quit_flag),
        }))
    }

    fn duration_since_start(&self) -> Duration {
        START_TIME.get_or_init(Instant::now).elapsed()
    }

    fn clipboard_text(&self, clipboard: Clipboard) -> Option<String> {
        match clipboard {
            Clipboard::DefaultClipboard => crate::win32::clipboard::read_text_simple(),
            Clipboard::SelectionClipboard => None,
            _ => None,
        }
    }

    fn set_clipboard_text(&self, text: &str, clipboard: Clipboard) {
        if clipboard == Clipboard::DefaultClipboard {
            let _ = crate::win32::clipboard::write_text(text);
        }
    }

    fn run_event_loop(&self) -> Result<(), PlatformError> {
        let mut msg = MSG::default();

        while !self.quit_flag.get_or_init_false() {
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                        self.quit_flag.store(true, Ordering::SeqCst);
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            self.drain_invokes();
            if self.quit_flag.load(Ordering::SeqCst) {
                break;
            }

            slint::platform::update_timers_and_animations();
            self.drain_invokes();
            if self.quit_flag.load(Ordering::SeqCst) {
                break;
            }

            let adapter_opt = ACTIVE_ADAPTER.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade));
            let mut wait_for_vblank: Option<HANDLE> = None;
            let mut subpixel_anim_wake = false;

            if let Some(ref adapter) = adapter_opt
                && adapter.wants_frame() {
                    if !adapter.has_active_presenter() || adapter.is_frame_slot_ready() {
                        adapter.render_and_present();
                        // Re-evaluate animations right after Present; if still animating, loop to wait on VBlank
                        slint::platform::update_timers_and_animations();
                    }
                    if adapter.wants_frame() {
                        if !adapter.is_frame_slot_ready() {
                            wait_for_vblank = adapter.waitable_handle();
                        } else {
                            subpixel_anim_wake = true;
                        }
                    }
                }

            if self.quit_flag.load(Ordering::SeqCst) {
                break;
            }

            let timeout_ms = if wait_for_vblank.is_some() {
                // While waiting on DXGI FrameLatencyWaitableObject, wake at timer deadline or VBlank (50ms safety cap)
                slint::platform::duration_until_next_timer_update()
                    .map(|d| (d.as_millis().max(1) as u32).min(50))
                    .unwrap_or(50)
            } else if subpixel_anim_wake {
                slint::platform::duration_until_next_timer_update()
                    .map(|d| (d.as_millis().max(1) as u32).min(8))
                    .unwrap_or(8)
            } else {
                slint::platform::duration_until_next_timer_update()
                    .map(|d| d.as_millis().max(1) as u32)
                    .unwrap_or(INFINITE)
            };

            unsafe {
                let handles_arr: [HANDLE; 1];
                let handles_opt = if let Some(h) = wait_for_vblank {
                    handles_arr = [h];
                    Some(handles_arr.as_slice())
                } else {
                    None
                };
                let res = MsgWaitForMultipleObjectsEx(
                    handles_opt,
                    timeout_ms,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                if wait_for_vblank.is_some() && res == WAIT_OBJECT_0
                    && let Some(ref adapter) = adapter_opt {
                        adapter.mark_frame_slot_ready();
                    }
            }
        }

        // Cleanup GWLP_USERDATA Box
        let h = current_hwnd();
        if h != 0 {
            unsafe {
                let ptr = windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    HWND(h as *mut c_void),
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    0,
                );
                if ptr != 0 {
                    drop(Box::from_raw(ptr as *mut WindowUserData));
                }
            }
        }
        Ok(())
    }
}

trait AtomicBoolExt {
    fn get_or_init_false(&self) -> bool;
}
impl AtomicBoolExt for AtomicBool {
    fn get_or_init_false(&self) -> bool {
        self.load(Ordering::SeqCst)
    }
}

pub fn install() -> Result<(), PlatformError> {
    let _ = START_TIME.set(Instant::now());
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    slint::platform::set_platform(Box::new(Win32DCompPlatform::new()))
        .map_err(|e| PlatformError::Other(format!("Failed to install Win32 DComp platform: {e}")))
}

fn register_window_class(hinstance: HMODULE) {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    REGISTERED.call_once(|| unsafe {
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);
    });
}

#[inline]
fn signed_x(lparam: LPARAM) -> i32 {
    (lparam.0 as i16) as i32
}

#[inline]
fn signed_y(lparam: LPARAM) -> i32 {
    ((lparam.0 >> 16) as i16) as i32
}

fn map_virtual_key(vk: u16) -> Option<Key> {
    let k = match vk {
        x if x == VK_RETURN.0 => Key::Return,
        x if x == VK_ESCAPE.0 => Key::Escape,
        x if x == VK_BACK.0 => Key::Backspace,
        x if x == VK_TAB.0 => Key::Tab,
        x if x == VK_DELETE.0 => Key::Delete,
        x if x == VK_LEFT.0 => Key::LeftArrow,
        x if x == VK_RIGHT.0 => Key::RightArrow,
        x if x == VK_UP.0 => Key::UpArrow,
        x if x == VK_DOWN.0 => Key::DownArrow,
        x if x == VK_HOME.0 => Key::Home,
        x if x == VK_END.0 => Key::End,
        x if x == VK_PRIOR.0 => Key::PageUp,
        x if x == VK_NEXT.0 => Key::PageDown,
        x if x == VK_SHIFT.0 => Key::Shift,
        x if x == VK_CONTROL.0 => Key::Control,
        x if x == VK_MENU.0 => Key::Alt,
        x if x == VK_LWIN.0 || x == VK_RWIN.0 => Key::Meta,
        x if x == VK_F1.0 => Key::F1,
        x if x == VK_F1.0 + 1 => Key::F2,
        x if x == VK_F1.0 + 2 => Key::F3,
        x if x == VK_F1.0 + 3 => Key::F4,
        x if x == VK_F1.0 + 4 => Key::F5,
        x if x == VK_F1.0 + 5 => Key::F6,
        x if x == VK_F1.0 + 6 => Key::F7,
        x if x == VK_F1.0 + 7 => Key::F8,
        x if x == VK_F1.0 + 8 => Key::F9,
        x if x == VK_F1.0 + 9 => Key::F10,
        x if x == VK_F1.0 + 10 => Key::F11,
        x if x == VK_F12.0 => Key::F12,
        _ => return None,
    };
    Some(k)
}

fn map_shortcut_char(vk: u16) -> Option<char> {
    match vk {
        0x41..=0x5A => Some((vk as u8).to_ascii_lowercase() as char),
        0x30..=0x39 => Some(vk as u8 as char),
        x if x == VK_SPACE.0 => Some(' '),
        x if x == VK_OEM_COMMA.0 => Some(','),
        x if x == VK_OEM_PLUS.0 => Some('+'),
        x if x == VK_OEM_MINUS.0 => Some('-'),
        _ => None,
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }

    let ud_ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
    ) as *const WindowUserData;
    let adapter = if !ud_ptr.is_null() {
        (*ud_ptr).adapter.upgrade()
    } else {
        None
    };

    let Some(adapter) = adapter else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_SIZE => {
            let nw = (lparam.0 & 0xFFFF) as u32;
            let nh = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if nw > 0 && nh > 0 {
                adapter.size.set(PhysicalSize::new(nw, nh));
                let s = adapter.scale.get().max(0.25);
                adapter.window.dispatch_event(WindowEvent::Resized {
                    size: LogicalSize::new(nw as f32 / s, nh as f32 / s),
                });
                adapter.needs_redraw.set(true);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as f32;
            if dpi > 0.0 {
                let scale = dpi / 96.0;
                adapter.scale.set(scale);
                adapter
                    .window
                    .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
            }
            let rect_ptr = lparam.0 as *const RECT;
            if !rect_ptr.is_null() {
                let r = *rect_ptr;
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            adapter.needs_redraw.set(true);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) != 0;
            adapter
                .window
                .dispatch_event(WindowEvent::WindowActiveChanged(active));
            LRESULT(0)
        }
        WM_CLOSE => {
            adapter.window.dispatch_event(WindowEvent::CloseRequested);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                    let _ = SetCursor(Some(cur));
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !adapter.mouse_tracked.get() {
                adapter.mouse_tracked.set(true);
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            let position = adapter.logical_pos(signed_x(lparam), signed_y(lparam));
            adapter
                .window
                .dispatch_event(WindowEvent::PointerMoved { position });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            adapter.mouse_tracked.set(false);
            adapter.window.dispatch_event(WindowEvent::PointerExited);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            let button = match msg {
                WM_LBUTTONDOWN => PointerEventButton::Left,
                WM_RBUTTONDOWN => PointerEventButton::Right,
                _ => PointerEventButton::Middle,
            };
            let position = adapter.logical_pos(signed_x(lparam), signed_y(lparam));
            adapter
                .window
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let _ = ReleaseCapture();
            let button = match msg {
                WM_LBUTTONUP => PointerEventButton::Left,
                WM_RBUTTONUP => PointerEventButton::Right,
                _ => PointerEventButton::Middle,
            };
            let position = adapter.logical_pos(signed_x(lparam), signed_y(lparam));
            adapter
                .window
                .dispatch_event(WindowEvent::PointerReleased { position, button });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let mut pt = POINT {
                x: signed_x(lparam),
                y: signed_y(lparam),
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let position = adapter.logical_pos(pt.x, pt.y);
            let raw_delta = ((wparam.0 >> 16) as i16) as f32;
            let delta_y = (raw_delta / 120.0) * 60.0;
            adapter.window.dispatch_event(WindowEvent::PointerScrolled {
                position,
                delta_x: 0.0,
                delta_y,
            });
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = (wparam.0 & 0xFFFF) as u16;
            let repeat = (lparam.0 & (1 << 30)) != 0;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;

            let text_opt = if let Some(k) = map_virtual_key(vk) {
                Some(k.into())
            } else if ctrl ^ alt {
                map_shortcut_char(vk).map(|c| SharedString::from(c.to_string()))
            } else {
                None
            };

            if let Some(text) = text_opt {
                if repeat {
                    adapter
                        .window
                        .dispatch_event(WindowEvent::KeyPressRepeated { text });
                } else {
                    adapter.window.dispatch_event(WindowEvent::KeyPressed { text });
                }
            }
            if msg == WM_SYSKEYDOWN {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            } else {
                LRESULT(0)
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let vk = (wparam.0 & 0xFFFF) as u16;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            let text_opt = if let Some(k) = map_virtual_key(vk) {
                Some(k.into())
            } else if ctrl ^ alt {
                map_shortcut_char(vk).map(|c| SharedString::from(c.to_string()))
            } else {
                None
            };
            if let Some(text) = text_opt {
                adapter
                    .window
                    .dispatch_event(WindowEvent::KeyReleased { text });
            }
            if msg == WM_SYSKEYUP {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            } else {
                LRESULT(0)
            }
        }
        WM_CHAR => {
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            if ctrl && !alt {
                return LRESULT(0);
            }
            let code = (wparam.0 & 0xFFFF) as u16;
            let repeat = (lparam.0 & (1 << 30)) != 0;
            if (0xD800..=0xDBFF).contains(&code) {
                adapter.high_surrogate.set(Some(code));
                return LRESULT(0);
            }
            let ch_opt = if (0xDC00..=0xDFFF).contains(&code) {
                adapter.high_surrogate.take().and_then(|hi| {
                    let cp = 0x10000 + (((hi as u32 - 0xD800) << 10) | (code as u32 - 0xDC00));
                    char::from_u32(cp)
                })
            } else {
                adapter.high_surrogate.set(None);
                char::from_u32(code as u32)
            };

            if let Some(ch) = ch_opt
                && !ch.is_control() {
                    let text: SharedString = ch.to_string().into();
                    if repeat {
                        adapter
                            .window
                            .dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
                    } else {
                        adapter
                            .window
                            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                    }
                    adapter
                        .window
                        .dispatch_event(WindowEvent::KeyReleased { text });
                }
            LRESULT(0)
        }
        WM_APP_INVOKE | WM_APP_QUIT => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_bgra_blend_matches_slint_reference() {
        let dst_bg = PremultipliedBgraPixel(0xFF1E_2229);
        let samples = [
            PremultipliedRgbaColor { alpha: 0, red: 0, green: 0, blue: 0 },
            PremultipliedRgbaColor { alpha: 255, red: 250, green: 180, blue: 30 },
            PremultipliedRgbaColor { alpha: 128, red: 100, green: 60, blue: 20 },
            PremultipliedRgbaColor { alpha: 45, red: 40, green: 40, blue: 45 },
        ];

        for color in samples {
            let mut fast = dst_bg;
            fast.blend(color);

            let mut ref_px = PremultipliedRgbaColor::from(dst_bg);
            ref_px.blend(color);
            let expected = PremultipliedBgraPixel::from(ref_px);

            let diff = |a: u32, b: u32, shift: u32| -> i32 {
                (((a >> shift) & 0xFF) as i32 - ((b >> shift) & 0xFF) as i32).abs()
            };
            assert!(diff(fast.0, expected.0, 24) <= 1);
            assert!(diff(fast.0, expected.0, 16) <= 1);
            assert!(diff(fast.0, expected.0, 8) <= 1);
            assert!(diff(fast.0, expected.0, 0) <= 1);
        }

        let mut slice = [dst_bg; 8];
        let overlay = PremultipliedRgbaColor { alpha: 160, red: 80, green: 110, blue: 140 };
        PremultipliedBgraPixel::blend_slice(&mut slice, overlay);
        let mut single = dst_bg;
        single.blend(overlay);
        assert!(slice.iter().all(|&p| p == single));
    }
}
