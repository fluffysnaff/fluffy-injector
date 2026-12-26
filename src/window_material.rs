//! True Windows 11 live host-backdrop glass + premultiplied DirectComposition presenter.
//!
//! Composes two GPU visuals inside one WinRT `Compositor` tree bound to the `HWND`:
//! - Layer 0 (`backdrop_visual`): `HostBackdropBrush` -> D2D1 `GaussianBlur` (live adjustable
//!   `StandardDeviation`, 0..=36 px) -> D2D1 `Saturation (1.65)` -> D2D1 `Blend (Darken ceiling)`.
//! - Layer 1 (`ui_visual`): DXGI `CreateSwapChainForComposition` (`B8G8R8A8_UNORM`,
//!   `ALPHA_MODE_PREMULTIPLIED`, `FLIP_SEQUENTIAL`) updated directly from `taut::Surface`.

use fluffy_ui::GlassMaterial;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use windows::core::{implement, Result as WinResult, GUID, HSTRING, Interface, PCWSTR};
use windows::Foundation::{IPropertyValue, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl,
};
use windows::System::{DispatcherQueue, DispatcherQueueController};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionEffectBrush, CompositionEffectSourceParameter,
    CompositionStretch, Compositor, ContainerVisual, SpriteVisual,
};
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::{E_INVALIDARG, HWND};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1Blend, CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_BORDER_COLOR,
    DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::WinRT::Composition::{
    ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
    GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};
use windows_numerics::Vector2;

const ANIMATABLE_BLUR_PROP: &str = "Blur.StandardDeviation";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlassSpec {
    pub material: GlassMaterial,
    pub dark: bool,
    pub blur_sd: f32,
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct CompositionEffect {
    name: RefCell<HSTRING>,
    id: GUID,
    properties: Vec<(&'static str, IPropertyValue, GRAPHICS_EFFECT_PROPERTY_MAPPING)>,
    sources: Vec<IGraphicsEffectSource>,
}

impl CompositionEffect {
    fn source(
        name: &str,
        id: GUID,
        properties: Vec<(&'static str, IPropertyValue, GRAPHICS_EFFECT_PROPERTY_MAPPING)>,
        sources: Vec<IGraphicsEffectSource>,
    ) -> IGraphicsEffectSource {
        Self {
            name: RefCell::new(name.into()),
            id,
            properties,
            sources,
        }
        .into()
    }
}

impl IGraphicsEffectSource_Impl for CompositionEffect_Impl {}

impl IGraphicsEffect_Impl for CompositionEffect_Impl {
    fn Name(&self) -> WinResult<HSTRING> {
        Ok(self.name.borrow().clone())
    }

    fn SetName(&self, name: &HSTRING) -> WinResult<()> {
        *self.name.borrow_mut() = name.clone();
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for CompositionEffect_Impl {
    fn GetEffectId(&self) -> WinResult<GUID> {
        Ok(self.id)
    }

    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> WinResult<()> {
        if index.is_null() || mapping.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let name = unsafe { name.to_string() }?;
        let (idx, prop) = self
            .properties
            .iter()
            .enumerate()
            .find(|(_, p)| p.0 == name)
            .ok_or(E_INVALIDARG)?;
        unsafe {
            index.write(idx as u32);
            mapping.write(prop.2);
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> WinResult<u32> {
        Ok(self.properties.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> WinResult<IPropertyValue> {
        self.properties
            .get(index as usize)
            .map(|p| p.1.clone())
            .ok_or_else(|| E_INVALIDARG.into())
    }

    fn GetSourceCount(&self) -> WinResult<u32> {
        Ok(self.sources.len() as u32)
    }

    fn GetSource(&self, index: u32) -> WinResult<IGraphicsEffectSource> {
        self.sources
            .get(index as usize)
            .cloned()
            .ok_or_else(|| E_INVALIDARG.into())
    }
}

fn ensure_dispatcher_queue() -> WinResult<()> {
    if DispatcherQueue::GetForCurrentThread().is_ok() {
        return Ok(());
    }
    let options = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_NONE,
    };
    let controller: DispatcherQueueController =
        unsafe { CreateDispatcherQueueController(options)? };
    std::mem::forget(controller);
    Ok(())
}

pub(crate) fn system_transparency_allowed() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let high_contrast = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&mut hc as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
    };
    if high_contrast {
        return false;
    }
    UISettings::new()
        .and_then(|s| s.AdvancedEffectsEnabled())
        .unwrap_or(true)
}

fn create_vivid_host_brush(
    compositor: &Compositor,
    blur_sd: f32,
) -> WinResult<(CompositionEffectBrush, CompositionColorBrush, bool)> {
    let clamped_sd = blur_sd.clamp(0.0, 36.0);
    let desktop_src: IGraphicsEffectSource =
        CompositionEffectSourceParameter::Create(&HSTRING::from("desktop"))?.cast()?;
    let blurred_src = if clamped_sd <= 0.01 {
        desktop_src
    } else {
        CompositionEffect::source(
            "Blur",
            CLSID_D2D1GaussianBlur,
            vec![
                (
                    "StandardDeviation",
                    PropertyValue::CreateSingle(clamped_sd)?.cast()?,
                    GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
                ),
                (
                    "Optimization",
                    PropertyValue::CreateUInt32(1)?.cast()?, // D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED
                    GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
                ),
                (
                    "BorderMode",
                    PropertyValue::CreateUInt32(1)?.cast()?, // D2D1_BORDER_MODE_HARD
                    GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
                ),
            ],
            vec![desktop_src],
        )
    };
    let saturation = CompositionEffect::source(
        "vivid",
        CLSID_D2D1Saturation,
        vec![(
            "Saturation",
            PropertyValue::CreateSingle(1.65)?.cast()?,
            GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
        )],
        vec![blurred_src],
    );
    let ceiling = CompositionEffectSourceParameter::Create(&HSTRING::from("ceiling"))?;
    let darken = CompositionEffect::source(
        "limit",
        CLSID_D2D1Blend,
        vec![(
            "Mode",
            PropertyValue::CreateUInt32(2)?.cast()?, // Darken
            GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
        )],
        vec![saturation, ceiling.cast()?],
    );
    let effect = darken.cast::<IGraphicsEffect>()?;
    let anim_props = vec![HSTRING::from(ANIMATABLE_BLUR_PROP)];
    let anim_iterable = anim_props.into();
    let (factory, animatable_blur) = if clamped_sd <= 0.01 {
        (compositor.CreateEffectFactory(&effect)?, false)
    } else {
        match compositor.CreateEffectFactoryWithProperties(&effect, Some(&anim_iterable)) {
            Ok(f) => (f, true),
            Err(_) => (compositor.CreateEffectFactory(&effect)?, false),
        }
    };
    let brush = factory.CreateBrush()?;
    brush.SetSourceParameter(
        &HSTRING::from("desktop"),
        &compositor.CreateHostBackdropBrush()?,
    )?;
    let ceiling_brush = compositor.CreateColorBrush()?;
    brush.SetSourceParameter(&HSTRING::from("ceiling"), &ceiling_brush)?;
    if animatable_blur {
        if let Ok(props) = brush.Properties() {
            let _ = props.InsertScalar(&HSTRING::from(ANIMATABLE_BLUR_PROP), clamped_sd);
        }
    }
    Ok((brush, ceiling_brush, animatable_blur))
}

fn create_d3d11_device() -> WinResult<(ID3D11Device, ID3D11DeviceContext)> {
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let mut device = None;
        let mut context = None;
        let hr = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                Default::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        if hr.is_ok() {
            if let (Some(d), Some(c)) = (device, context) {
                return Ok((d, c));
            }
        }
    }
    Err(E_INVALIDARG.into())
}

fn create_swap_chain(device: &ID3D11Device, width: u32, height: u32) -> WinResult<IDXGISwapChain1> {
    let dxgi_device: IDXGIDevice = device.cast()?;
    let adapter = unsafe { dxgi_device.GetAdapter()? };
    let factory: IDXGIFactory2 = unsafe { adapter.GetParent()? };
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width.max(1),
        Height: height.max(1),
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: windows::Win32::Graphics::Dxgi::DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    unsafe { factory.CreateSwapChainForComposition(device, &desc, None) }
}

pub(crate) fn configure_dwm_frame(hwnd: HWND, dark: bool, enable_host_backdrop: bool) {
    let round = DWMWCP_ROUND.0;
    let dark_val: i32 = i32::from(dark);
    let host_val: i32 = i32::from(enable_host_backdrop);
    let border_color: u32 = if dark { 0x0047_323B } else { 0x00E4_D4D8 };
    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&round as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border_color as *const u32).cast(),
            size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&host_val as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// GPU 2-layer DirectComposition surface: real WinRT `HostBackdropBrush` blur beneath a
/// premultiplied D3D11 DXGI swap chain driven by `taut::Surface`.
pub(crate) struct GlassCompositor {
    hwnd: HWND,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    _root: ContainerVisual,
    backdrop_visual: SpriteVisual,
    effect_brush: Option<CompositionEffectBrush>,
    animatable_blur: bool,
    ceiling: Option<CompositionColorBrush>,
    host_glass_supported: bool,
    dark: Option<bool>,
    blur_sd: f32,
    last_spec: Option<GlassSpec>,
    _d3d_device: ID3D11Device,
    d3d_context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    swap_size: (u32, u32),
}

impl GlassCompositor {
    pub(crate) fn new(hwnd: HWND, width: u32, height: u32, initial: GlassSpec) -> WinResult<Self> {
        ensure_dispatcher_queue()?;
        configure_dwm_frame(hwnd, initial.dark, true);

        let compositor = Compositor::new()?;
        let desktop_interop: ICompositorDesktopInterop = compositor.cast()?;
        let target = unsafe { desktop_interop.CreateDesktopWindowTarget(hwnd, false)? };

        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;

        // Layer 0: live desktop HostBackdropBrush routed through D2D1 GaussianBlur + Saturation + Darken
        let backdrop_visual = compositor.CreateSpriteVisual()?;
        backdrop_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        backdrop_visual.SetOpacity(1.0)?;

        let init_blur = initial.blur_sd.clamp(0.0, 36.0);
        let (effect_brush, ceiling, animatable_blur, host_glass_supported) =
            match create_vivid_host_brush(&compositor, init_blur.max(1.0))
                .or_else(|_| create_vivid_host_brush(&compositor, 0.0))
            {
                Ok((brush, ceiling_brush, animatable)) => {
                    backdrop_visual.SetBrush(&brush)?;
                    (Some(brush), Some(ceiling_brush), animatable, true)
                }
                Err(_) => match compositor.CreateHostBackdropBrush() {
                    Ok(raw) => {
                        backdrop_visual.SetBrush(&raw)?;
                        (None, None, false, true)
                    }
                    Err(_) => (None, None, false, false),
                },
            };

        // Layer 1: Premultiplied DXGI swap chain for taut::Surface
        let (d3d_device, d3d_context) = create_d3d11_device()?;
        let swap_w = width.max(1);
        let swap_h = height.max(1);
        let swap_chain = create_swap_chain(&d3d_device, swap_w, swap_h)?;
        let comp_interop: ICompositorInterop = compositor.cast()?;
        let comp_surface = unsafe { comp_interop.CreateCompositionSurfaceForSwapChain(&swap_chain)? };
        let surface_brush = compositor.CreateSurfaceBrushWithSurface(&comp_surface)?;
        surface_brush.SetStretch(CompositionStretch::Fill)?;

        let ui_visual = compositor.CreateSpriteVisual()?;
        ui_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        ui_visual.SetBrush(&surface_brush)?;

        let children = root.Children()?;
        children.InsertAtBottom(&backdrop_visual)?;
        children.InsertAtTop(&ui_visual)?;
        target.SetRoot(&root)?;

        let mut this = Self {
            hwnd,
            compositor,
            _target: target,
            _root: root,
            backdrop_visual,
            effect_brush,
            animatable_blur,
            ceiling,
            host_glass_supported,
            dark: None,
            blur_sd: init_blur.max(1.0),
            last_spec: None,
            _d3d_device: d3d_device,
            d3d_context,
            swap_chain,
            swap_size: (swap_w, swap_h),
        };
        this.apply(initial);
        Ok(this)
    }

    pub(crate) fn live_glass_active(&self, material: GlassMaterial) -> bool {
        self.host_glass_supported
            && material != GlassMaterial::Solid
            && system_transparency_allowed()
    }

    pub(crate) fn apply(&mut self, spec: GlassSpec) {
        if self.last_spec == Some(spec) {
            return;
        }
        self.last_spec = Some(spec);

        let want_glass = self.live_glass_active(spec.material);
        configure_dwm_frame(self.hwnd, spec.dark, want_glass);
        let _ = self.backdrop_visual.SetIsVisible(want_glass);
        if want_glass {
            self.set_theme(spec.dark);
            self.set_blur(spec.blur_sd);
        }
    }

    pub(crate) fn refresh_system_policy(&mut self) {
        if let Some(spec) = self.last_spec.take() {
            self.apply(spec);
        }
    }

    fn set_blur(&mut self, target_blur_sd: f32) {
        let clamped = target_blur_sd.clamp(0.0, 36.0);
        if (clamped - self.blur_sd).abs() < 0.05 {
            return;
        }
        // Fast path: update Blur.StandardDeviation directly on CompositionPropertySet (zero alloc).
        if self.animatable_blur {
            if let Some(ref brush) = self.effect_brush {
                if let Ok(props) = brush.Properties() {
                    if props
                        .InsertScalar(&HSTRING::from(ANIMATABLE_BLUR_PROP), clamped)
                        .is_ok()
                    {
                        self.blur_sd = clamped;
                        return;
                    }
                }
            }
        }
        if (clamped - self.blur_sd).abs() < 0.5 {
            return;
        }
        if let Ok((brush, ceiling_brush, animatable)) =
            create_vivid_host_brush(&self.compositor, clamped)
        {
            if let Some(dark) = self.dark {
                let color = ceiling_color(dark);
                let _ = ceiling_brush.SetColor(color);
            }
            if self.backdrop_visual.SetBrush(&brush).is_ok() {
                self.effect_brush = Some(brush);
                self.animatable_blur = animatable;
                self.ceiling = Some(ceiling_brush);
                self.blur_sd = clamped;
            }
        }
    }

    fn set_theme(&mut self, dark: bool) {
        if self.dark == Some(dark) {
            return;
        }
        if let Some(ref ceiling) = self.ceiling {
            let color = ceiling_color(dark);
            if self.dark.is_none() {
                let _ = ceiling.SetColor(color);
            } else if let Ok(anim) = self.compositor.CreateColorKeyFrameAnimation() {
                let _ = anim.InsertKeyFrame(1.0, color);
                let _ = anim.SetDuration(TimeSpan {
                    Duration: 220 * 10_000,
                });
                let _ = ceiling.StartAnimation(&HSTRING::from("Color"), &anim);
            } else {
                let _ = ceiling.SetColor(color);
            }
        }
        self.dark = Some(dark);
    }

    pub(crate) fn present(&mut self, width: usize, height: usize, pixels: &[u32]) {
        let (w, h) = (width as u32, height as u32);
        if w == 0 || h == 0 || pixels.len() < width * height {
            return;
        }
        if self.swap_size != (w, h) {
            unsafe {
                self.d3d_context.ClearState();
                self.d3d_context.Flush();
            }
            if unsafe {
                self.swap_chain.ResizeBuffers(
                    2,
                    w,
                    h,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
            }
            .is_ok()
            {
                self.swap_size = (w, h);
            } else {
                return;
            }
        }
        let Ok(back_buffer) = (unsafe { self.swap_chain.GetBuffer::<ID3D11Texture2D>(0) }) else {
            return;
        };
        unsafe {
            self.d3d_context.UpdateSubresource(
                &back_buffer,
                0,
                None,
                pixels.as_ptr().cast::<c_void>(),
                w * 4,
                0,
            );
            let _ = self.swap_chain.Present(0, DXGI_PRESENT(0));
        }
    }
}

fn ceiling_color(dark: bool) -> Color {
    if dark {
        Color {
            A: 255,
            R: 0xDC,
            G: 0xDC,
            B: 0xE2,
        }
    } else {
        Color {
            A: 255,
            R: 0xFF,
            G: 0xFF,
            B: 0xFF,
        }
    }
}
