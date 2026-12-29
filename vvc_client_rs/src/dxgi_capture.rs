use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIOutput, IDXGIOutput1, IDXGIOutputDuplication,
    IDXGIResource, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO,
};

pub enum DxgiCaptureStatus {
    /// New frame copied into `dst_bgra` (top-down tight BGRA, `width * height * 4` bytes).
    Frame { width: usize, height: usize },
    /// No GPU desktop update since last frame (0% CPU idle path).
    Timeout,
    /// Desktop access was lost (UAC/lock/mode switch) or DXGI is unavailable; caller should reinit or fall back to GDI.
    Unavailable,
}

/// GPU-accelerated DXGI Desktop Duplication capturer (AnyDesk / RustDesk style).
/// Uses Direct3D 11 + IDXGIOutputDuplication to capture frames directly from the GPU
/// with zero CPU polling when the desktop is idle.
pub struct DxgiCapturer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    width: u32,
    height: u32,
}

unsafe impl Send for DxgiCapturer {}

impl DxgiCapturer {
    pub fn try_new() -> Option<Self> {
        unsafe {
            let levels = [
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;

            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .ok()?;

            let device = device?;
            let context = context?;

            let dxgi_device: IDXGIDevice = device.cast().ok()?;
            let adapter: IDXGIAdapter = dxgi_device.GetAdapter().ok()?;
            let output: IDXGIOutput = adapter.EnumOutputs(0).ok()?;
            let output1: IDXGIOutput1 = output.cast().ok()?;
            let duplication: IDXGIOutputDuplication = output1.DuplicateOutput(&device).ok()?;

            let desc = duplication.GetDesc();
            let width = desc.ModeDesc.Width;
            let height = desc.ModeDesc.Height;
            if width == 0 || height == 0 {
                return None;
            }

            Some(Self {
                device,
                context,
                duplication,
                staging: None,
                width,
                height,
            })
        }
    }

    fn ensure_staging(&mut self, tex: &ID3D11Texture2D) -> Option<ID3D11Texture2D> {
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut desc);
            if let Some(ref st) = self.staging {
                if self.width == desc.Width && self.height == desc.Height {
                    return Some(st.clone());
                }
            }

            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            desc.MipLevels = 1;
            desc.ArraySize = 1;

            let mut staging: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))
                .ok()?;
            let staging = staging?;
            self.width = desc.Width;
            self.height = desc.Height;
            self.staging = Some(staging.clone());
            Some(staging)
        }
    }

    /// Acquires the next GPU frame within `timeout_ms`.
    /// Copies tight BGRA pixels into `dst_bgra` (resizing it if needed).
    pub fn acquire_frame(&mut self, timeout_ms: u32, dst_bgra: &mut Vec<u8>) -> DxgiCaptureStatus {
        unsafe {
            let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;

            let hr = self
                .duplication
                .AcquireNextFrame(timeout_ms, &mut frame_info, &mut resource);

            if let Err(err) = hr {
                let code = err.code();
                if code == DXGI_ERROR_WAIT_TIMEOUT {
                    return DxgiCaptureStatus::Timeout;
                }
                if code == DXGI_ERROR_ACCESS_LOST {
                    return DxgiCaptureStatus::Unavailable;
                }
                return DxgiCaptureStatus::Unavailable;
            }

            let res = match resource {
                Some(r) => r,
                None => {
                    let _ = self.duplication.ReleaseFrame();
                    return DxgiCaptureStatus::Timeout;
                }
            };

            let tex: ID3D11Texture2D = match res.cast() {
                Ok(t) => t,
                Err(_) => {
                    let _ = self.duplication.ReleaseFrame();
                    return DxgiCaptureStatus::Unavailable;
                }
            };

            let staging = match self.ensure_staging(&tex) {
                Some(s) => s,
                None => {
                    let _ = self.duplication.ReleaseFrame();
                    return DxgiCaptureStatus::Unavailable;
                }
            };

            self.context.CopyResource(&staging, &tex);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .is_err()
            {
                let _ = self.duplication.ReleaseFrame();
                return DxgiCaptureStatus::Unavailable;
            }

            let w = self.width as usize;
            let h = self.height as usize;
            let row_bytes = w * 4;
            let total = row_bytes * h;
            if dst_bgra.len() != total {
                dst_bgra.resize(total, 0);
            }

            let pitch = mapped.RowPitch as usize;
            let src_ptr = mapped.pData as *const u8;
            if !src_ptr.is_null() {
                for y in 0..h {
                    let src = std::slice::from_raw_parts(src_ptr.add(y * pitch), row_bytes);
                    let dst = &mut dst_bgra[y * row_bytes..(y + 1) * row_bytes];
                    dst.copy_from_slice(src);
                }
            }

            self.context.Unmap(&staging, 0);
            let _ = self.duplication.ReleaseFrame();

            DxgiCaptureStatus::Frame { width: w, height: h }
        }
    }
}
