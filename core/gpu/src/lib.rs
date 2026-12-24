// SPDX-License-Identifier: MIT
//! The GPU as the solvers use it (mitcad#6076, moved out of the finite
//! element crate's GPU backend, mitcad#3282): wgpu's compute shaders (WGSL)
//! over Vulkan, Metal and DX12.
//!
//! - [`open`]: the best adapter that computes with what the caller needs, a
//!   discrete GPU before an integrated one; a software adapter (an emulation
//!   on the CPU, such as Mesa's lavapipe) only when the caller asks for any.
//!   Its limits are the adapter's own (large buffers).
//! - [`Device`]: the device, its queue, its name for the results
//!   (`NVIDIA GeForce RTX 3060 (Vulkan)`), kernels compiled in an error
//!   scope, copies in error scopes that tell a system too large from a
//!   device that stopped, and buffers read back. Several threads may solve
//!   on one device at once.
//! - [`Failure`]: a device that stopped says why in wgpu's own words, for
//!   the log ([`take_fault`]); a person reads the solver's message.
//! - [`Batch`]: how much work to submit at once, so that the caller reads
//!   its cancel flag several times a second and no submission comes near
//!   the time after which a driver stops the device (2 s on Windows).

use std::fmt::Display;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use bytemuck;
pub use wgpu;

/// A text for the log, as `format!` makes it. (By this name the
/// translations' message scan passes its text by: no one reads it in the
/// user interface.)
macro_rules! log {
    ($($text:tt)*) => {
        format!($($text)*)
    };
}

/// How long the answer of a buffer's mapping may take once its work is
/// done ([`answer_of`]).
const ANSWER_TIME: Duration = Duration::from_secs(30);

/// Why the GPU could not do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The work does not fit in the GPU's memory or buffers.
    TooLarge,
    /// The device reported an error or was lost: what it was doing and
    /// wgpu's own error, for the log.
    Stopped(String),
}

/// Why a GPU stopped last ([`take_fault`]).
static FAULT: Mutex<Option<String>> = Mutex::new(None);

impl Failure {
    /// A device that stopped: `why` goes to standard error and is kept for
    /// [`take_fault`].
    pub fn stopped(why: String) -> Self {
        eprintln!("GPU stopped: {why}");
        if let Ok(mut fault) = FAULT.lock() {
            *fault = Some(why.clone());
        }
        Self::Stopped(why)
    }
}

/// Why a GPU stopped last in this process, taken: a second call gives
/// none until one stops again. For a log that standard error does not
/// reach (the application's).
pub fn take_fault() -> Option<String> {
    FAULT.lock().ok().and_then(|mut fault| fault.take())
}

/// A device's first error outside every scope, or why it was lost.
type Trouble = Arc<Mutex<Option<String>>>;

fn note(trouble: &Trouble, why: String) {
    if let Ok(mut first) = trouble.lock()
        && first.is_none()
    {
        *first = Some(why);
    }
}

/// An error of wgpu in one line, with its cause.
fn words(error: &wgpu::Error) -> String {
    let text = error.to_string();
    one_line(&match error {
        // Its own words do not say of what.
        wgpu::Error::OutOfMemory { source } => log!("{text}: {source}"),
        _ => text,
    })
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Waits for the answer of a buffer's mapping, at most `most`.
///
/// The work it waited for is done, but the answer may still be on its way:
/// wgpu hands a mapping's callback to whichever thread polls the device
/// first, and that thread calls it a little later, after a query of the
/// memory left on DX12. When two solves share the device, this thread's
/// own poll can therefore return before its answer has come.
fn answer_of<E: Display>(receiver: &Receiver<Result<(), E>>, most: Duration) -> Result<(), String> {
    match receiver.recv_timeout(most) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(error) => Err(log!("no answer in {} s: {error}", most.as_secs())),
    }
}

/// An opened GPU: its device and queue.
pub struct Device {
    // Kept for the device's lifetime.
    _instance: wgpu::Instance,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
    pub limits: wgpu::Limits,
    /// Set by an error no scope caught and by a lost device (the device's
    /// handlers).
    trouble: Trouble,
}

/// Opens the best adapter whose limits `suits`, with `prepare` making what
/// the caller keeps on it (its kernels); an adapter that fails either is
/// passed over for the next. `software` takes an emulation on the CPU too.
/// `Err(None)`: there is no adapter, `Err(Some(why))`: one was there and
/// failed.
pub fn open<T>(
    label: &'static str,
    software: bool,
    suits: impl Fn(&wgpu::Limits) -> bool,
    prepare: impl Fn(&Device) -> Result<T, String>,
) -> Result<(Device, T), Option<String>> {
    let guarded = std::panic::AssertUnwindSafe(|| open_best(label, software, &suits, &prepare));
    match std::panic::catch_unwind(guarded) {
        Ok(opened) => opened,
        Err(_) => Err(Some("opening the GPU panicked".to_owned())),
    }
}

fn open_best<T>(
    label: &'static str,
    software: bool,
    suits: &dyn Fn(&wgpu::Limits) -> bool,
    prepare: &dyn Fn(&Device) -> Result<T, String>,
) -> Result<(Device, T), Option<String>> {
    let backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL | wgpu::Backends::DX12;
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    descriptor.backends &= backends;
    if descriptor.backends.is_empty() {
        return Err(None);
    }
    let chosen = descriptor.backends;
    let instance = wgpu::Instance::new(descriptor);
    let rank = |kind: wgpu::DeviceType| match kind {
        wgpu::DeviceType::DiscreteGpu => Some(0),
        wgpu::DeviceType::IntegratedGpu => Some(1),
        wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other if software => Some(2),
        wgpu::DeviceType::Cpu if software => Some(3),
        _ => None,
    };
    let mut adapters: Vec<(i32, wgpu::Adapter)> = block_on(instance.enumerate_adapters(chosen))
        .into_iter()
        .filter_map(|adapter| {
            let kind = adapter.get_info().device_type;
            rank(kind)
                .filter(|_| {
                    adapter
                        .get_downlevel_capabilities()
                        .flags
                        .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
                        && suits(&adapter.limits())
                })
                .map(|r| (r, adapter))
        })
        .collect();
    adapters.sort_by_key(|(r, _)| *r);
    let mut why = None;
    for (_, adapter) in adapters {
        let opened = device_of(label, instance.clone(), &adapter)
            .and_then(|device| prepare(&device).map(|kept| (device, kept)));
        match opened {
            Ok(opened) => return Ok(opened),
            Err(reason) => why = Some(reason),
        }
    }
    Err(why)
}

/// The adapter's device with the adapter's own limits.
fn device_of(
    label: &'static str,
    instance: wgpu::Instance,
    adapter: &wgpu::Adapter,
) -> Result<Device, String> {
    let descriptor = wgpu::DeviceDescriptor {
        label: Some(label),
        required_limits: adapter.limits(),
        ..Default::default()
    };
    let (device, queue) =
        block_on(adapter.request_device(&descriptor)).map_err(|e| e.to_string())?;
    let trouble = Trouble::default();
    let noted = Arc::clone(&trouble);
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        note(&noted, words(&error));
    }));
    // A lost device is told only here: wgpu's error scopes stay empty.
    let noted = Arc::clone(&trouble);
    device.set_device_lost_callback(move |reason, message| {
        note(&noted, log!("device lost ({reason:?}): {message}"));
    });
    Ok(Device {
        _instance: instance,
        name: device_name(&adapter.get_info()),
        limits: device.limits(),
        device,
        queue,
        trouble,
    })
}

/// The device as the results name it (mitcad#3882): the adapter and the
/// graphics interface it runs through, such as `NVIDIA GeForce RTX 3060
/// (Vulkan)`; an emulation on the CPU says so.
fn device_name(info: &wgpu::AdapterInfo) -> String {
    let backend = match info.backend {
        wgpu::Backend::Vulkan => "Vulkan".to_owned(),
        wgpu::Backend::Metal => "Metal".to_owned(),
        wgpu::Backend::Dx12 => "DX12".to_owned(),
        wgpu::Backend::Gl => "OpenGL".to_owned(),
        other => format!("{other:?}"),
    };
    if info.device_type == wgpu::DeviceType::Cpu {
        format!("{} ({backend}, emulated on the CPU)", info.name)
    } else {
        format!("{} ({backend})", info.name)
    }
}

/// Runs a future of wgpu to its end on this thread (wgpu's native
/// futures are ready at once or after the device is polled).
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
}

impl Device {
    /// The device's first error outside every scope, or why it was lost.
    fn trouble(&self) -> Option<String> {
        self.trouble.lock().ok().and_then(|first| first.clone())
    }

    /// The failure of a device that stopped, with its name, what it was
    /// doing with the error (`why`) and the device's own trouble.
    fn stopped(&self, why: &str) -> Failure {
        let mut text = log!("{}: {}", self.name, one_line(why));
        if let Some(trouble) = self.trouble()
            && !text.contains(&trouble)
        {
            text = log!("{text}; {trouble}");
        }
        Failure::stopped(text)
    }

    /// Compiles kernels (label and WGSL source, entry point `main`), each
    /// with the bind group layout its source declares.
    pub fn kernels(
        &self,
        sources: &[(&str, String)],
    ) -> Result<Vec<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>, String> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = sources
            .iter()
            .map(|(label, source)| {
                let module = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some(label),
                        source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
                    });
                let pipeline =
                    self.device
                        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                            label: Some(label),
                            layout: None,
                            module: &module,
                            entry_point: Some("main"),
                            compilation_options: Default::default(),
                            cache: None,
                        });
                let layout = pipeline.get_bind_group_layout(0);
                (pipeline, layout)
            })
            .collect();
        match block_on(scope.pop()) {
            Some(error) => Err(format!("the kernels did not compile: {error}")),
            None => Ok(pipelines),
        }
    }

    /// The workgroups of `count` over two dimensions when one does not
    /// hold them.
    pub fn groups(&self, count: usize) -> [u32; 2] {
        let most = self.limits.max_compute_workgroups_per_dimension.max(1) as usize;
        let count = count.max(1);
        if count <= most {
            [count as u32, 1]
        } else {
            [most as u32, count.div_ceil(most) as u32]
        }
    }

    /// Whether the device can bind a storage buffer of `bytes`.
    pub fn binds(&self, bytes: u64) -> bool {
        bytes
            <= self
                .limits
                .max_storage_buffer_binding_size
                .min(self.limits.max_buffer_size)
    }

    /// Runs `build`, which makes buffers and copies into them, in error
    /// scopes: a memory error is a system too large, any other a stopped
    /// device.
    pub fn copying<T, E: From<Failure>>(
        &self,
        build: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = build();
        let invalid = block_on(validation.pop());
        let full = block_on(memory.pop());
        if full.is_some() {
            return Err(Failure::TooLarge.into());
        }
        if let Some(error) = invalid {
            return Err(self
                .stopped(&log!("copying a system: {}", words(&error)))
                .into());
        }
        built
    }

    /// Submits what `record` records, in a validation error scope.
    pub fn submit(
        &self,
        label: &str,
        record: impl FnOnce(&mut wgpu::CommandEncoder),
    ) -> Result<(), Failure> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        record(&mut encoder);
        self.queue.submit([encoder.finish()]);
        match block_on(scope.pop()) {
            Some(error) => Err(self.stopped(&log!("submitting {label}: {}", words(&error)))),
            None => Ok(()),
        }
    }

    /// Waits until the work submitted is done, and says why it could not.
    /// wgpu panics when the device is lost while it waits: caught here, so
    /// that the solve ends in words.
    fn wait(&self) -> Result<(), String> {
        let poll =
            std::panic::AssertUnwindSafe(|| self.device.poll(wgpu::PollType::wait_indefinitely()));
        match std::panic::catch_unwind(poll) {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(panic) => Err(match panic.downcast_ref::<String>() {
                Some(text) => text.clone(),
                None => log!("{:?}", panic.downcast_ref::<&str>()),
            }),
        }
    }

    /// Maps a staging buffer after the work submitted and returns its
    /// first `bytes` as f32 values.
    pub fn read(&self, staging: &wgpu::Buffer, bytes: u64) -> Result<Vec<f32>, Failure> {
        let started = Instant::now();
        let slice = staging.slice(0..bytes);
        let (sender, receiver) = std::sync::mpsc::channel();
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        if let Some(error) = block_on(scope.pop()) {
            return Err(self.stopped(&log!("mapping a buffer: {}", words(&error))));
        }
        // The time tells a device its driver stopped (after 2 s on Windows)
        // from one that refused the work at once.
        self.wait()
            .and_then(|()| answer_of(&receiver, ANSWER_TIME))
            .map_err(|why| {
                let seconds = started.elapsed().as_secs_f64();
                self.stopped(&log!("reading a buffer, after {seconds:.2} s: {why}"))
            })?;
        let values = {
            let view = slice
                .get_mapped_range()
                .map_err(|error| self.stopped(&log!("reading a buffer: {error}")))?;
            view.as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| f32::from_le_bytes(*bytes))
                .collect()
        };
        staging.unmap();
        if let Some(trouble) = self.trouble() {
            return Err(self.stopped(&log!("after reading a buffer: {trouble}")));
        }
        Ok(values)
    }
}

/// How many iterations to submit at once: doubled while a batch runs
/// shorter than half the time aimed at, halved when it runs longer than
/// twice, so that the caller's cancel flag is read between batches.
#[derive(Clone, Copy, Debug)]
pub struct Batch {
    size: usize,
    most: usize,
    aim: Duration,
}

impl Batch {
    /// Batches from `first` to at most `most` iterations of about `aim`.
    pub fn new(first: usize, most: usize, aim: Duration) -> Self {
        Self {
            size: first.clamp(1, most.max(1)),
            most: most.max(1),
            aim,
        }
    }

    /// The next batch's iterations.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Takes the time the last batch took.
    pub fn took(&mut self, took: Duration) {
        if took < self.aim / 2 {
            self.size = (2 * self.size).min(self.most);
        } else if took > 2 * self.aim {
            self.size = (self.size / 2).max(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_follows_the_time_it_takes() {
        let aim = Duration::from_millis(100);
        let mut batch = Batch::new(4, 512, aim);
        batch.took(Duration::from_millis(10));
        assert_eq!(batch.size(), 8);
        batch.took(aim);
        assert_eq!(batch.size(), 8);
        for _ in 0..20 {
            batch.took(Duration::from_millis(1));
        }
        assert_eq!(batch.size(), 512);
        batch.took(Duration::from_millis(500));
        assert_eq!(batch.size(), 256);
    }

    /// The answer of a mapping that another thread's poll took comes after
    /// this thread's own poll has returned.
    #[test]
    fn a_late_answer_is_waited_for() {
        let (sender, receiver) = std::sync::mpsc::channel::<Result<(), String>>();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            let _ = sender.send(Ok(()));
        });
        assert_eq!(answer_of(&receiver, ANSWER_TIME), Ok(()));
        other.join().expect("the other thread ends");
        // A refusal keeps its words; no answer at all is an error, not a
        // wait without end.
        let (sender, receiver) = std::sync::mpsc::channel();
        sender.send(Err("refused")).expect("sent");
        assert_eq!(answer_of(&receiver, ANSWER_TIME), Err("refused".to_owned()));
        assert!(answer_of(&receiver, Duration::from_millis(1)).is_err());
        drop(sender);
        assert!(answer_of(&receiver, ANSWER_TIME).is_err());
    }

    /// wgpu's own error reaches the failure and the log in one line.
    #[test]
    fn a_stopped_gpu_says_why() {
        let error = wgpu::Error::Validation {
            source: Box::new(std::io::Error::other("cause")),
            description: "Validation Error\n\nCaused by:\n  In Queue::submit\n".to_owned(),
        };
        let why = words(&error);
        assert_eq!(why, "Validation Error Caused by: In Queue::submit");
        let full = wgpu::Error::OutOfMemory {
            source: Box::new(std::io::Error::other("In Device::create_buffer")),
        };
        assert!(words(&full).ends_with("In Device::create_buffer"));
        assert_eq!(Failure::stopped(why.clone()), Failure::Stopped(why.clone()));
        assert_eq!(take_fault(), Some(why));
        assert_eq!(take_fault(), None);
        // The first trouble is kept: the later ones follow from it.
        let trouble = Trouble::default();
        note(&trouble, "first".to_owned());
        note(&trouble, "second".to_owned());
        assert_eq!(
            trouble.lock().expect("not poisoned").as_deref(),
            Some("first")
        );
    }
}
