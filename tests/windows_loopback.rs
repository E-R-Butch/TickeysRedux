//! Opt-in audible test on Windows 11. Only the test process is looped back.
//! No recording, endpoint change or simulated system keystroke is needed.
#![cfg(windows)]

#[path = "support/loopback.rs"]
mod loopback;
use loopback::{Loopback, Result, qpc_100ns};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use tickeys_lib::{AudioScheme, OutputStatus, SchemeStatus, Tickeys, spawn_audio_worker};

impl Loopback {
    fn play(&self, engine: &Tickeys, key: u8, label: &str) -> Result<Duration> {
        // Require quiet between probes so a previous sound cannot pass the next one.
        let mut quiet = Instant::now();
        let deadline = quiet + Duration::from_secs(4);
        while quiet.elapsed() < Duration::from_millis(120) {
            if self.peak()?.0 > 8 {
                quiet = Instant::now();
            }
            if Instant::now() >= deadline {
                return Err("Output did not settle".into());
            }
            sleep(Duration::from_millis(2));
        }
        let before = engine.audio_status().submitted_plays;
        let start = Instant::now();
        let start_qpc = qpc_100ns();
        engine.handle_keydown(key);
        let mut first = None;
        let mut measured = None;
        let mut peak = 0;
        while start.elapsed() < Duration::from_secs(2) {
            let (level, ts) = self.peak()?;
            peak = peak.max(level);
            if peak > 8 {
                if first.is_none() {
                    measured = ts.map(|t| (t as i64 - start_qpc as i64) as f64 / 10_000.);
                }
                first.get_or_insert_with(|| start.elapsed());
            }
            if first.is_some() && start.elapsed() >= Duration::from_millis(200) {
                break;
            }
            sleep(Duration::from_millis(1));
        }
        let latency = first.ok_or_else(|| format!("Missing process output: {label}"))?;
        assert_eq!(engine.audio_status().submitted_plays, before + 1);
        println!(
            "{label}: observed after {latency:.2?}, packet QPC offset in ms {measured:.2?}, PCM16 peak {peak}"
        );
        Ok(latency)
    }
}

fn ready(engine: &Tickeys) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let s = engine.audio_status();
        if s.output == OutputStatus::Ready && s.scheme == SchemeStatus::Ready {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("Engine timed out: {s:?}").into());
        }
        sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "Plays short sounds and requires Windows process loopback and a real output"]
fn bundled_output_and_recovery() -> Result<()> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let probe = Loopback::open()?;
    let dev = rodio::cpal::default_host()
        .default_output_device()
        .ok_or("No playback device")?;
    println!(
        "Default output: {:?}, {:?}",
        dev.name(),
        dev.default_output_config()
    );
    let list: Vec<AudioScheme> = serde_json::from_str(include_str!("../assets/data/schemes.json"))?;
    let (audio, worker) = spawn_audio_worker()?;
    let mut engine = Tickeys::new(list.clone(), audio);
    engine.set_volume(0.15);
    for scheme in &list {
        engine.load_bundled_scheme(&scheme.name)?;
        ready(&engine)?;
        probe.play(&engine, 0, &scheme.name)?;
    }
    for _ in 0..10 {
        for s in &list {
            engine.load_bundled_scheme(&s.name)?;
        }
    }
    engine.load_bundled_scheme("typewriter")?;
    ready(&engine)?;
    probe.play(&engine, 36, "Return after rapid switching")?;
    for key in [49, 51, 0] {
        engine.reconnect_output();
        ready(&engine)?;
        probe.play(&engine, key, "First sound after stream reopen")?;
    }
    drop(engine);
    worker.join().map_err(|_| "Audio thread panicked")?;
    Ok(())
}
