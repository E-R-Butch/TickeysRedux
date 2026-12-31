//! Process-specific WASAPI loopback for opt-in interactive tests.
use std::{
    mem::ManuallyDrop,
    sync::mpsc::{SyncSender, sync_channel},
    time::Duration,
};
use windows::{
    Win32::{
        Media::Audio::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{HRESULT, Interface, PROPVARIANT, implement},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn qpc_100ns() -> u64 {
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };
    let (mut ticks, mut hz) = (0, 0);
    unsafe {
        assert_ne!(QueryPerformanceFrequency(&mut hz), 0);
        assert_ne!(QueryPerformanceCounter(&mut ticks), 0);
    }
    (ticks as u128 * 10_000_000 / hz as u128) as u64
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Completion(SyncSender<()>);
#[allow(non_snake_case)]
impl IActivateAudioInterfaceCompletionHandler_Impl for Completion {
    fn ActivateCompleted(
        &self,
        _: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub struct Loopback {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    _com: Com,
}

impl Loopback {
    pub fn open() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let com = Com;
            let (send, recv) = sync_channel(1);
            let completion: IActivateAudioInterfaceCompletionHandler = Completion(send).into();
            let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: std::process::id(),
                        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                    },
                },
            };
            // The BLOB borrows stack memory through completion. PropVariantClear
            // would try to free it, hence ManuallyDrop on this one borrowed variant.
            let mut raw = *PROPVARIANT::new().as_raw();
            let v = &mut raw.Anonymous.Anonymous;
            v.vt = 65; // VT_BLOB
            v.Anonymous.blob.cbSize = size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32;
            v.Anonymous.blob.pBlobData = (&raw mut params).cast();
            let variant = ManuallyDrop::new(PROPVARIANT::from_raw(raw));
            let op = ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&*variant),
                &completion,
            )?;
            recv.recv_timeout(Duration::from_secs(5))?;
            let mut result = HRESULT::default();
            let mut activated = None;
            op.GetActivateResult(&mut result, &mut activated)?;
            result.ok()?;
            let client: IAudioClient = activated.ok_or("No process loopback client")?.cast()?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 2,
                nSamplesPerSec: 44100,
                nAvgBytesPerSec: 44100 * 4,
                nBlockAlign: 4,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                0,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            println!(
                "Process loopback buffer: {} frames",
                client.GetBufferSize()?
            );
            client.Start()?;
            Ok(Self {
                capture,
                client,
                _com: com,
            })
        }
    }

    pub fn peak(&self) -> Result<(u16, Option<u64>)> {
        let mut peak = 0;
        let mut first = None;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                let mut timestamp = 0;
                self.capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut timestamp),
                )?;
                if !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    // The capture format above specifies two PCM16 channels.
                    for (index, sample) in
                        std::slice::from_raw_parts(data.cast::<i16>(), frames as usize * 2)
                            .iter()
                            .enumerate()
                    {
                        peak = peak.max(sample.unsigned_abs());
                        if peak > 8
                            && first.is_none()
                            && timestamp > 0
                            && flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0
                        {
                            first = Some(timestamp + index as u64 / 2 * 10_000_000 / 44100);
                        }
                    }
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok((peak, first))
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}
