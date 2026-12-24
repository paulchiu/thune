//! The default output device, through Core Audio.

use std::sync::mpsc::{self, Receiver, Sender};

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
        mut mixer: Box<Mixer>,
        on_change: Box<dyn Fn() + Send>,
    ) -> Result<Box<dyn Stream>, Box<Mixer>> {
        let Some(device) = cpal::default_host().default_output_device() else {
            return Err(mixer);
        };
        let on_change = std::sync::Arc::new(std::sync::Mutex::new(on_change));
        for frames in BUFFER_FRAMES {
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
            let on_change = on_change.clone();
            let opened = device.build_output_stream(
                config,
                move |out: &mut [f32], _| {
                    if let Some(mixer) = &mut loan.mixer {
                        mixer.mix(out, channels);
                    }
                },
                move |error| {
                    // Overloads are reported on the audio thread and need nothing done.
                    if matches!(
                        error.kind(),
                        ErrorKind::DeviceChanged
                            | ErrorKind::DeviceNotAvailable
                            | ErrorKind::StreamInvalidated
                    ) && let Ok(on_change) = on_change.lock()
                    {
                        on_change();
                    }
                },
                None,
            );
            match opened {
                Ok(stream) => return Ok(Box::new(OpenStream { stream, returned })),
                Err(_) => {
                    mixer = returned
                        .recv()
                        .expect("a dropped callback returns its mixer")
                }
            }
        }
        Err(mixer)
    }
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
        returned
            .recv()
            .expect("a dropped callback returns its mixer")
    }
}
