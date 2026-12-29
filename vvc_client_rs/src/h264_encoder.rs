use std::sync::OnceLock;
use windows::core::{GUID, Interface};
use windows::Win32::Media::MediaFoundation::{
    IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFSampleExtension_CleanPoint,
    MFStartup, MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
    MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
    MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFSTARTUP_FULL, MF_MT_AVG_BITRATE,
    MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_VERSION,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

// Microsoft H.264 Encoder MFT (built into Windows 10 & Windows 11, zero external DLLs)
const CLSID_MS_H264_ENCODER_MFT: GUID = GUID::from_u128(0x6ca50344_051a_4ded_9779_a43305165e35);
// ICodecAPI profile / low-latency values
const E_AVENC_H264_PROFILE_BASE: u32 = 66;

static MF_INIT: OnceLock<bool> = OnceLock::new();

fn ensure_mf_started() -> bool {
    *MF_INIT.get_or_init(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok()
    })
}

#[inline]
fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

/// Fast integer BT.601 BGRA -> NV12 converter (reuses `nv12` buffer across frames).
fn bgra_to_nv12(bgra: &[u8], src_w: usize, _src_h: usize, w: usize, h: usize, nv12: &mut Vec<u8>) {
    let y_size = w * h;
    let total = y_size + y_size / 2;
    if nv12.len() != total {
        nv12.resize(total, 0);
    }

    let (y_plane, uv_plane) = nv12.split_at_mut(y_size);

    for y in 0..h {
        let src_row = &bgra[y * src_w * 4..y * src_w * 4 + w * 4];
        let y_row = &mut y_plane[y * w..(y + 1) * w];
        for x in 0..w {
            let i = x * 4;
            let b = src_row[i] as i32;
            let g = src_row[i + 1] as i32;
            let r = src_row[i + 2] as i32;
            let yv = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            y_row[x] = yv.clamp(0, 255) as u8;
        }
    }

    let uv_h = h / 2;
    let uv_w = w / 2;
    for uy in 0..uv_h {
        let sy = uy * 2;
        let row0 = &bgra[sy * src_w * 4..sy * src_w * 4 + w * 4];
        let row1 = &bgra[(sy + 1) * src_w * 4..(sy + 1) * src_w * 4 + w * 4];
        let uv_row = &mut uv_plane[uy * w..(uy + 1) * w];

        for ux in 0..uv_w {
            let sx = ux * 8; // 2 pixels * 4 bytes
            let b = (row0[sx] as i32
                + row0[sx + 4] as i32
                + row1[sx] as i32
                + row1[sx + 4] as i32)
                >> 2;
            let g = (row0[sx + 1] as i32
                + row0[sx + 5] as i32
                + row1[sx + 1] as i32
                + row1[sx + 5] as i32)
                >> 2;
            let r = (row0[sx + 2] as i32
                + row0[sx + 6] as i32
                + row1[sx + 2] as i32
                + row1[sx + 6] as i32)
                >> 2;

            let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
            let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
            uv_row[ux * 2] = u.clamp(0, 255) as u8;
            uv_row[ux * 2 + 1] = v.clamp(0, 255) as u8;
        }
    }
}

/// Checks if an Annex-B H.264 bitstream contains an IDR (5) or SPS (7) NAL unit.
fn contains_keyframe(data: &[u8]) -> bool {
    let len = data.len();
    let mut i = 0;
    while i + 4 < len {
        if data[i] == 0 && data[i + 1] == 0 {
            let nal_idx = if data[i + 2] == 1 {
                Some(i + 3)
            } else if data[i + 2] == 0 && data[i + 3] == 1 && i + 4 < len {
                Some(i + 4)
            } else {
                None
            };
            if let Some(idx) = nal_idx {
                let nal_type = data[idx] & 0x1F;
                if nal_type == 5 || nal_type == 7 {
                    return true;
                }
                i = idx + 1;
                continue;
            }
        }
        i += 1;
    }
    false
}

pub struct H264Encoder {
    mft: IMFTransform,
    width: usize,
    height: usize,
    fps: u32,
    frame_idx: u64,
    provides_samples: bool,
    out_buf_size: u32,
    nv12: Vec<u8>,
}

unsafe impl Send for H264Encoder {}

impl H264Encoder {
    pub fn try_new(raw_w: usize, raw_h: usize, fps: u32) -> Option<Self> {
        if !ensure_mf_started() {
            return None;
        }
        // H.264/NV12 requires even dimensions
        let width = raw_w & !1;
        let height = raw_h & !1;
        if width < 64 || height < 64 {
            return None;
        }
        let fps = fps.clamp(15, 60);
        let bitrate: u32 = if width * height >= 1920 * 1000 {
            3_000_000
        } else {
            1_800_000
        };

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mft: IMFTransform =
                CoCreateInstance(&CLSID_MS_H264_ENCODER_MFT, None, CLSCTX_INPROC_SERVER).ok()?;

            // Configure H.264 Output Media Type first (required by MS H.264 MFT)
            let out_type: IMFMediaType = MFCreateMediaType().ok()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).ok()?;
            out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).ok()?;
            out_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .ok()?;
            out_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width as u32, height as u32))
                .ok()?;
            out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1)).ok()?;
            out_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
                .ok()?;
            out_type
                .SetUINT32(&MF_MT_MPEG2_PROFILE, E_AVENC_H264_PROFILE_BASE)
                .ok()?;
            mft.SetOutputType(0, &out_type, 0).ok()?;

            // Configure NV12 Input Media Type
            let in_type: IMFMediaType = MFCreateMediaType().ok()?;
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).ok()?;
            in_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .ok()?;
            in_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width as u32, height as u32))
                .ok()?;
            in_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1)).ok()?;
            in_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
                .ok()?;
            mft.SetInputType(0, &in_type, 0).ok()?;

            let out_info = mft.GetOutputStreamInfo(0).ok()?;
            let provides_samples = (out_info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32) != 0;
            let out_buf_size = out_info.cbSize.max(512 * 1024);

            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);

            Some(Self {
                mft,
                width,
                height,
                fps,
                frame_idx: 0,
                provides_samples,
                out_buf_size,
                nv12: Vec::with_capacity(width * height * 3 / 2),
            })
        }
    }

    pub fn dims(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// Encodes a tight BGRA frame and returns a `[0x03]` WebSocket packet if the MFT produced output.
    pub fn encode_packet(&mut self, bgra: &[u8], src_w: usize, src_h: usize) -> Option<Vec<u8>> {
        if src_w < self.width || src_h < self.height {
            return None;
        }
        bgra_to_nv12(bgra, src_w, src_h, self.width, self.height, &mut self.nv12);

        let dur_100ns = (10_000_000u64) / (self.fps as u64);
        let ts_100ns = self.frame_idx * dur_100ns;
        let ts_us = ts_100ns / 10;
        self.frame_idx += 1;

        unsafe {
            // Build input IMFSample from NV12 bytes
            let in_len = self.nv12.len() as u32;
            let in_buf: IMFMediaBuffer = MFCreateMemoryBuffer(in_len).ok()?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            in_buf.Lock(&mut ptr, None, None).ok()?;
            std::ptr::copy_nonoverlapping(self.nv12.as_ptr(), ptr, self.nv12.len());
            let _ = in_buf.Unlock();
            in_buf.SetCurrentLength(in_len).ok()?;

            let in_sample: IMFSample = MFCreateSample().ok()?;
            in_sample.AddBuffer(&in_buf).ok()?;
            in_sample.SetSampleTime(ts_100ns as i64).ok()?;
            in_sample.SetSampleDuration(dur_100ns as i64).ok()?;

            if self.mft.ProcessInput(0, &in_sample, 0).is_err() {
                return None;
            }

            // Pull encoded H.264 output sample
            let mut out_sample_opt: Option<IMFSample> = None;
            if !self.provides_samples {
                let ob: IMFMediaBuffer = MFCreateMemoryBuffer(self.out_buf_size).ok()?;
                let os: IMFSample = MFCreateSample().ok()?;
                os.AddBuffer(&ob).ok()?;
                out_sample_opt = Some(os);
            }

            let mut out_data = MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: std::mem::ManuallyDrop::new(out_sample_opt),
                dwStatus: 0,
                pEvents: std::mem::ManuallyDrop::new(None),
            };
            let mut status = 0u32;
            let res = self
                .mft
                .ProcessOutput(0, std::slice::from_mut(&mut out_data), &mut status);

            // Take ownership back so COM releases cleanly
            let out_sample = std::mem::ManuallyDrop::take(&mut out_data.pSample);
            let _ = std::mem::ManuallyDrop::take(&mut out_data.pEvents);

            if res.is_err() {
                return None;
            }

            let sample = out_sample?;
            let clean_pt = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            let out_buf: IMFMediaBuffer = sample.ConvertToContiguousBuffer().ok()?;
            let mut o_ptr: *mut u8 = std::ptr::null_mut();
            let mut o_len = 0u32;
            out_buf.Lock(&mut o_ptr, None, Some(&mut o_len)).ok()?;
            if o_len == 0 || o_ptr.is_null() {
                let _ = out_buf.Unlock();
                return None;
            }
            let slice = std::slice::from_raw_parts(o_ptr, o_len as usize);
            let is_key = clean_pt || contains_keyframe(slice);

            // Packet format: [0x03][u8 is_key][u16 LE w][u16 LE h][u64 LE ts_us][Annex-B H.264 bytes]
            let mut pkt = Vec::with_capacity(14 + slice.len());
            pkt.push(0x03);
            pkt.push(if is_key { 1 } else { 0 });
            pkt.extend_from_slice(&(self.width as u16).to_le_bytes());
            pkt.extend_from_slice(&(self.height as u16).to_le_bytes());
            pkt.extend_from_slice(&ts_us.to_le_bytes());
            pkt.extend_from_slice(slice);

            let _ = out_buf.Unlock();
            Some(pkt)
        }
    }
}
