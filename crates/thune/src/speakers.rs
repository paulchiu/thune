//! The default output device, through Core Audio.

use std::sync::{
    Arc,
    mpsc::{self, Receiver, Sender},
};

use cpal::{
    BufferSize, ErrorKind, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use thune_engine::Mixer;

use crate::player::{Format, Speakers, Stream};

/// Buffer sizes to ask for, best first. 128 frames is 2.7 ms at 48 kHz.
const BUFFER_FRAMES: [u32; 2] = [128, 256];

pub struct DefaultOutput;

struct OpenStream {
    stream: cpal::Stream,
    returned: Receiver<Box<Mixer>>,
}

/// Lends the mixer to the audio callback and sends it back when the callback is dropped.
struct Loan {
    mixer: Option<Box<Mixer>>,
    returns: Sender<Box<Mixer>>,
}

impl Drop for Loan {
    fn drop(&mut self) {
        if let Some(mixer) = self.mixer.take() {
            let _ = self.returns.send(mixer);
        }
    }
}

impl Speakers for DefaultOutput {
    fn format(&mut self) -> Option<Format> {
        let device = cpal::default_host().default_output_device()?;
        let config = device.default_output_config().ok()?;
        Some(Format {
            device: device.description().ok()?.name().to_owned(),
            sample_rate: config.sample_rate(),
            channels: config.channels(),
        })
    }

    fn open(
        &mut self,
        format: &Format,
        mixer: Box<Mixer>,
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Box<dyn Stream>, Box<Mixer>> {
        let Some(device) = cpal::default_host().default_output_device() else {
            return Err(mixer);
        };
        first_accepted(&BUFFER_FRAMES, mixer, |frames, mixer| {
            let config = StreamConfig {
                channels: format.channels,
                sample_rate: format.sample_rate,
                buffer_size: BufferSize::Fixed(frames),
            };
            let (returns, returned) = mpsc::channel();
            let mut loan = Loan {
                mixer: Some(mixer),
                returns,
            };
            let channels = usize::from(format.channels);
            let on_change = Arc::clone(&on_change);
            let opened = device.build_output_stream(
                config,
                move |out: &mut [f32], _| {
                    if let Some(mixer) = &mut loan.mixer {
                        mixer.mix(out, channels);
                    }
                },
                move |error| {
                    if needs_reopening(error.kind()) {
                        on_change();
                    }
                },
                None,
            );
            match opened {
                Ok(stream) => Ok(Box::new(OpenStream { stream, returned }) as Box<dyn Stream>),
                Err(_) => Err(take_back(&returned)),
            }
        })
    }
}

/// Tries each size in turn, passing on whatever a refused attempt gives back.
fn first_accepted<M, T>(
    sizes: &[u32],
    mut mixer: M,
    mut open: impl FnMut(u32, M) -> Result<T, M>,
) -> Result<T, M> {
    for &frames in sizes {
        match open(frames, mixer) {
            Ok(opened) => return Ok(opened),
            Err(returned) => mixer = returned,
        }
    }
    Err(mixer)
}

/// Overloads need nothing done, and may be reported on the audio thread.
fn needs_reopening(error: ErrorKind) -> bool {
    matches!(
        error,
        ErrorKind::DeviceChanged | ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
    )
}

fn take_back(returned: &Receiver<Box<Mixer>>) -> Box<Mixer> {
    returned
        .recv()
        .expect("a dropped callback returns its mixer")
}

impl Stream for OpenStream {
    fn buffer_frames(&self) -> Option<u32> {
        self.stream.buffer_size().ok()
    }

    fn play(&self) -> bool {
        self.stream.play().is_ok()
    }

    fn pause(&self) {
        let _ = self.stream.pause();
    }

    fn close(self: Box<Self>) -> Box<Mixer> {
        let Self { stream, returned } = *self;
        drop(stream);
        take_back(&returned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens with a device that refuses anything smaller than `smallest`.
    fn open(smallest: u32) -> (Result<u32, &'static str>, Vec<u32>) {
        let mut asked = vec![];
        let opened = first_accepted(&BUFFER_FRAMES, "mixer", |frames, mixer| {
            asked.push(frames);
            if frames >= smallest {
                Ok(frames)
            } else {
                Err(mixer)
            }
        });
        (opened, asked)
    }

    #[test]
    fn asks_for_128_frames_and_falls_back_to_256() {
        assert_eq!(open(15), (Ok(128), vec![128]));
        assert_eq!(open(200), (Ok(256), vec![128, 256]));
        assert_eq!(open(512), (Err("mixer"), vec![128, 256]));
    }

    #[test]
    fn device_changes_reopen_the_stream_and_overloads_do_not() {
        assert!(needs_reopening(ErrorKind::DeviceChanged));
        assert!(needs_reopening(ErrorKind::DeviceNotAvailable));
        assert!(needs_reopening(ErrorKind::StreamInvalidated));
        assert!(!needs_reopening(ErrorKind::Xrun));
    }
}
