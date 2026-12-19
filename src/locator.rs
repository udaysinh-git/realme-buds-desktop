//! Air6 acknowledges the vendor ring command but may stay silent. Use only its
//! stereo endpoint, never the Windows default device or the hands-free profile.
use std::mem::size_of;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use windows::Win32::Media::Audio::*;

const RATE: u32 = 48000;
const SECONDS: u32 = 30;
const RAMP_SECONDS: f32 = 20.0;

fn matches_air6(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace(' ', "");
    name == "realmebudsair6" || name.ends_with("(realmebudsair6)")
}

fn is_air6(id: usize) -> bool {
    let mut caps = WAVEOUTCAPSW::default();
    if unsafe { waveOutGetDevCapsW(id, &mut caps, size_of::<WAVEOUTCAPSW>() as u32) } != 0 {
        return false;
    }
    let name = caps.szPname;
    caps.wChannels >= 2 && matches_air6(String::from_utf16_lossy(&name).trim_end_matches('\0'))
}

fn chirps() -> Vec<i16> {
    let mut out = Vec::with_capacity((2 * RATE * SECONDS) as usize);
    for i in 0..SECONDS * RATE {
        let time = i as f32 / RATE as f32;
        let t = time.fract();
        let local = t % 0.32;
        let sample = if t < 0.64 && local < 0.23 {
            let envelope = (local.min(0.23 - local) * 60.0).min(1.0);
            // Integrate the frequency ramp for continuous phase within each pulse.
            let (start, end) = if t < 0.32 {
                (2500.0, 4000.0)
            } else {
                (2200.0, 1600.0)
            };
            let phase = std::f32::consts::TAU * local * (start + (end - start) * local / 0.46);
            (phase.sin() * envelope * (time / RAMP_SECONDS).min(1.0) * 29000.0) as i16
        } else {
            0
        };
        out.extend([sample, sample]);
    }
    out
}

pub fn play(cancel: Receiver<()>) -> Result<(), &'static str> {
    let mut ids = (0..unsafe { waveOutGetNumDevs() }).filter(|&i| is_air6(i as usize));
    let id = ids
        .next()
        .ok_or("Connect Air6 headphones for media audio.")?;
    if ids.next().is_some() {
        return Err("Multiple Air6 outputs connected.");
    }
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut samples = chirps();
    let mut header = Box::new(WAVEHDR {
        lpData: windows::core::PSTR(samples.as_mut_ptr().cast()),
        dwBufferLength: (samples.len() * 2) as u32,
        ..Default::default()
    });
    let size = size_of::<WAVEHDR>() as u32;
    let mut handle = HWAVEOUT::default();
    // The driver owns the pinned allocations from write through unprepare.
    unsafe {
        if waveOutOpen(Some(&mut handle), id, &format, None, None, CALLBACK_NULL) != 0 {
            return Err("Air6 audio is busy. End any calls and retry.");
        }
        if !is_air6(handle.0 as usize) || waveOutPrepareHeader(handle, &mut *header, size) != 0 {
            waveOutClose(handle);
            return Err("Could not verify the Air6 stereo output.");
        }
        let mut result = Ok(());
        if matches!(cancel.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
            if waveOutWrite(handle, &mut *header, size) != 0 {
                result = Err("Could not play the locator sound.");
            } else {
                for _ in 0..(SECONDS + 2) * 50 {
                    if waveOutUnprepareHeader(handle, &mut *header, size) == 0 {
                        waveOutClose(handle);
                        return Ok(());
                    }
                    if !matches!(
                        cancel.recv_timeout(Duration::from_millis(20)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
                waveOutReset(handle);
            }
        }
        if waveOutUnprepareHeader(handle, &mut *header, size) != 0 {
            // Never release memory that a failed driver may still reference.
            std::mem::forget(header);
            std::mem::forget(samples);
            result = Err("Audio output disconnected.");
        }
        waveOutClose(handle);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternating_pitches() {
        let data = chirps();
        // Count positive zero crossings over 50 ms in the left channel.
        let hz = |ms: usize| {
            let start = ms * 48 * 2;
            data[start..start + 4800]
                .windows(3)
                .step_by(2)
                .filter(|p| p[0] <= 0 && p[2] > 0)
                .count()
                * 20
        };
        assert!((2700..2900).contains(&hz(20)));
        assert!((3600..3900).contains(&hz(165)));
        assert!((1800..2200).contains(&hz(370)));
    }

    #[test]
    fn air6_only() {
        assert!(matches_air6("Headphones (realme Buds Air6)"));
        assert!(!matches_air6("Speakers"));
        assert!(!matches_air6("Headphones (realme Buds Air6 Pro)"));
        assert!(!matches_air6("Headset (realme Buds Air6 Hands-Free)"));
        let data = chirps();
        assert_eq!(data.len(), (2 * RATE * SECONDS) as usize);
        assert!(data
            .chunks_exact(2)
            .all(|s| s[0] == s[1] && s[0].abs() <= 29000));
        let peaks: Vec<_> = data
            .chunks_exact(2 * RATE as usize)
            .map(|sec| sec.iter().copied().max().unwrap())
            .collect();
        assert!(peaks[0] < 1500);
        assert!(peaks[..21].windows(2).all(|p| p[0] < p[1]));
        assert!(peaks[20..].iter().all(|&p| p > 28500));
    }

    #[test]
    #[ignore = "requires the Air6 audio device, cancels before writing samples"]
    fn check_endpoint() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(()).unwrap();
        play(rx).unwrap();
    }
}
