//! Windows shared-mode renderer for short, overlapping effects. The decoder,
//! pitch conversion and mixer stay in rodio. A dedicated thread owns all COM
//! interfaces and can report device invalidation even without another key.
use super::{AudioData, AudioOutput, MAX_PLAY_AGE, PLAY_QUEUE_CAPACITY, SharedSamples};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use rodio::{Source, dynamic_mixer::mixer};
use std::{sync::Arc, thread, time::Instant};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_EVENT, WAIT_FAILED, WAIT_TIMEOUT},
        Media::{Audio::*, Multimedia::WAVE_FORMAT_IEEE_FLOAT},
        System::{
            Com::{
                CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
            },
            Threading::{
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
                INFINITE, SetEvent, WaitForMultipleObjects,
            },
        },
    },
    core::{Error, PCWSTR, w},
};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

struct Event(HANDLE);
impl Event {
    fn new() -> windows::core::Result<Self> {
        unsafe { CreateEventW(None, false, false, PCWSTR::null()).map(Self) }
    }
    fn signal(&self) -> windows::core::Result<()> {
        unsafe { SetEvent(self.0) }
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Sound {
    source: SharedSamples,
    volume: f32,
    pitch: f32,
    queued: Instant,
}

struct Signals {
    stop: Event,
    play: Event,
}

pub(super) struct Output {
    signals: Arc<Signals>,
    sounds: Sender<Sound>,
    failure: Receiver<String>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Output {
    pub(super) fn open() -> Result<Self, String> {
        let signals = Arc::new(Signals {
            stop: Event::new().map_err(|e| e.to_string())?,
            play: Event::new().map_err(|e| e.to_string())?,
        });
        let (sounds, rx) = bounded(PLAY_QUEUE_CAPACITY);
        let (ready, started) = bounded(1);
        let (failed, failure) = bounded(1);
        let events = Arc::clone(&signals);
        let thread = thread::Builder::new()
            .name("tickeys-wasapi".into())
            .spawn(move || {
                if let Err(e) = render(&events, rx, &ready) {
                    let _ = ready.try_send(Err(e.to_string()));
                    let _ = failed.try_send(e.to_string());
                }
            })
            .map_err(|e| e.to_string())?;
        let output = Self {
            signals,
            sounds,
            failure,
            thread: Some(thread),
        };
        started.recv().map_err(|e| e.to_string())??;
        Ok(output)
    }
}

impl AudioOutput for Output {
    fn play(
        &self,
        audio: &AudioData,
        volume: f32,
        speed: f32,
        queued: Instant,
    ) -> Result<bool, String> {
        let next = Sound {
            source: audio.source(),
            volume,
            pitch: speed,
            queued,
        };
        match self.sounds.try_send(next) {
            Ok(()) => self
                .signals
                .play
                .signal()
                .map(|()| true)
                .map_err(|e| e.to_string()),
            Err(TrySendError::Disconnected(_)) => Err("WASAPI renderer exited".into()),
            Err(TrySendError::Full(_)) => Ok(false),
        }
    }
    fn failures(&self) -> Receiver<String> {
        self.failure.clone()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.signals.stop.signal();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct AudioTask(HANDLE);
impl Drop for AudioTask {
    fn drop(&mut self) {
        unsafe {
            let _ = AvRevertMmThreadCharacteristics(self.0);
        }
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

fn client(
    device: &IMMDevice,
    options: AUDCLNT_STREAMOPTIONS,
    event: HANDLE,
) -> windows::core::Result<IAudioClient2> {
    // Shared mode never changes the system mix format. Let WASAPI convert
    // stereo float to the endpoint's actual layout and rate when necessary.
    let props = AudioClientProperties {
        cbSize: size_of::<AudioClientProperties>() as u32,
        bIsOffload: false.into(),
        eCategory: AudioCategory_SoundEffects,
        Options: options,
    };
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    unsafe {
        let client: IAudioClient2 = device.Activate(CLSCTX_ALL, None)?;
        client.SetClientProperties(&props)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            0,
            0,
            &format,
            None,
        )?;
        client.SetEventHandle(event)?;
        Ok(client)
    }
}

fn render(
    signals: &Signals,
    sounds: Receiver<Sound>,
    ready: &Sender<Result<(), String>>,
) -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    let _apartment = Apartment;
    let next_buffer = Event::new()?;
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
    let client = client(&device, AUDCLNT_STREAMOPTIONS_RAW, next_buffer.0)
        .or_else(|_| client(&device, AUDCLNT_STREAMOPTIONS_NONE, next_buffer.0))?;
    let render: IAudioRenderClient = unsafe { client.GetService()? };
    // Avoid queuing the entire endpoint buffer ahead of a new key. One
    // shared period plus a half-period guard keeps the driver fed without
    // changing the period for other applications.
    let capacity = unsafe { client.GetBufferSize()? };
    let mut period = 0;
    unsafe {
        client.GetDevicePeriod(Some(&mut period), None)?;
    }
    let target = (period as u64 * u64::from(RATE) * 3).div_ceil(20_000_000) as u32;
    let frames = if target > 0 {
        capacity.min(target)
    } else {
        capacity
    };
    let _task = unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut 0) }
        .ok()
        .map(AudioTask);
    let events = [signals.stop.0, signals.play.0, next_buffer.0];
    let (sources, mut mix) = mixer::<f32>(CHANNELS, RATE);
    let mut playing = false;
    let mut silent_frames = 0u32;
    let _ = ready.send(Ok(()));
    loop {
        // No periodic timer and no active audio stream while idle. A key
        // primes a fresh buffer before Start, avoiding queued leading silence.
        let wait = unsafe {
            if playing {
                WaitForMultipleObjects(&events, false, 2000)
            } else {
                WaitForMultipleObjects(&events[..2], false, INFINITE)
            }
        };
        match wait {
            WAIT_EVENT(0) => break,
            WAIT_EVENT(1) => {
                for sound in sounds.try_iter() {
                    if sound.queued.elapsed() <= MAX_PLAY_AGE {
                        sources.add(sound.source.amplify(sound.volume).speed(sound.pitch));
                    }
                }
            }
            WAIT_EVENT(2) => {}
            WAIT_TIMEOUT => return Err(Error::from(std::io::Error::from_raw_os_error(1460))),
            WAIT_FAILED => return Err(Error::from_win32()),
            _ => unreachable!(),
        }
        let count = frames.saturating_sub(unsafe { client.GetCurrentPadding()? });
        if count == 0 {
            continue;
        }
        let first = mix.next();
        if first.is_none() {
            if !playing {
                continue;
            }
            // Wait for a full buffer of silence plus 250 ms before stopping.
            // Stop/Reset must not cut off the last sample or replay a tail.
            if silent_frames >= frames.saturating_add(RATE / 4) {
                unsafe {
                    client.Stop()?;
                    client.Reset()?;
                }
                playing = false;
                silent_frames = 0;
                continue;
            }
            unsafe {
                render.GetBuffer(count)?;
                render.ReleaseBuffer(count, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            silent_frames = silent_frames.saturating_add(count);
            continue;
        }
        silent_frames = 0;
        unsafe {
            // WASAPI grants count interleaved stereo float frames until
            // ReleaseBuffer. There are no intervening fallible operations.
            let dst = render.GetBuffer(count)?;
            let samples = std::slice::from_raw_parts_mut(
                dst.cast::<f32>(),
                count as usize * CHANNELS as usize,
            );
            samples[0] = first.unwrap_or_default().clamp(-1., 1.);
            for sample in &mut samples[1..] {
                *sample = mix.next().unwrap_or_default().clamp(-1., 1.);
            }
            render.ReleaseBuffer(count, 0)?;
            if !playing {
                client.Start()?;
                playing = true;
            }
        }
    }
    if playing {
        unsafe {
            client.Stop()?;
        }
    }
    Ok(())
}
