// SPDX-License-Identifier: MIT
//! The GPU as the solvers use it (mitcad#6076, moved out of the finite
//! element crate's GPU backend, mitcad#3282): wgpu's compute shaders (WGSL)
//! over Vulkan, Metal and DX12.
//!
//! - [`open`]: the best adapter that computes with what the caller needs, a
//!   discrete GPU before an integrated one; a software adapter (an emulation
//!   on the CPU, such as Mesa's lavapipe) only when the caller asks for any.
//!   Its limits are the adapter's own (large buffers). A Vulkan driver whose
//!   device creation ends the program is not asked for a device: the same GPU
//!   is opened over DX12 (mitcad#7746, `ends_the_program`).
//! - [`Device`]: the device, its queue, its name for the results
//!   (`NVIDIA GeForce RTX 3060 (Vulkan)`), kernels compiled in an error
//!   scope, copies in error scopes that tell a system too large from a
//!   device that stopped, and buffers read back. Several threads may solve
//!   on one device at once.
//! - **Buffers** ([`Device::buffer`], [`Device::filled`]) are made and
//!   filled one by one, each with its error looked at before its memory is
//!   touched (mitcad#7295): wgpu gives a buffer it could not allocate as an
//!   invalid one, and its helper that fills a new buffer panics on it.
//!   [`Device::uploading`] ends with the copies on the device, so that a
//!   system it cannot hold is known before the first step. The copies go in
//!   parts of about 256 MiB (mitcad#7313): wgpu keeps a second copy of each
//!   filled buffer until its submission is done, and all of them together
//!   would take the system's memory twice.
//! - [`Failure`]: a device that stopped, or whose memory was full, says why
//!   in wgpu's own words, for the log ([`take_fault`]); a person reads the
//!   solver's message.
//! - [`Kept`]: an opened device kept for the process, and opened again after
//!   it stopped: wgpu loses the whole device when the memory runs out under
//!   its own copies.
//! - [`testing`]: faults a test plans.
//! - [`Batch`]: how much work to submit at once, so that the caller reads
//!   its cancel flag several times a second and no submission comes near
//!   the time after which a driver stops the device (2 s on Windows).

use std::fmt::Display;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use bytemuck;
pub use wgpu;

pub mod testing;

use testing::FaultKind;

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

/// The copies of filled buffers are carried out once this many bytes of
/// them wait ([`Copies`]).
const MOST_WAITING: u64 = 256 << 20;

/// What a device did when a system's copies failed, for the log.
const COPYING: &str = "copying a system";

/// The most of a buffer's contents on their way to the device at once
/// ([`Device::filled`], mitcad#7364).
const PART: usize = 16 << 20;

/// Why the GPU could not do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The work does not fit in the GPU's memory or buffers.
    TooLarge,
    /// The device reported an error or was lost: what it was doing and
    /// wgpu's own error, for the log.
    Stopped(String),
}

/// Why a GPU stopped or was full last ([`take_fault`]).
static FAULT: Mutex<Option<String>> = Mutex::new(None);

impl Failure {
    /// A device that stopped: `why` goes to standard error and is kept for
    /// [`take_fault`].
    pub fn stopped(why: String) -> Self {
        eprintln!("GPU stopped: {why}");
        keep_fault(log!("stopped: {why}"));
        Self::Stopped(why)
    }

    /// A device whose memory did not hold the work: `why` goes where
    /// [`Failure::stopped`]'s does.
    fn full(why: &str) -> Self {
        eprintln!("GPU memory full: {why}");
        keep_fault(log!("memory full: {why}"));
        Self::TooLarge
    }
}

fn keep_fault(why: String) {
    if let Ok(mut fault) = FAULT.lock() {
        *fault = Some(why);
    }
}

/// Why a GPU stopped, or that its memory was full, last in this process,
/// taken: a second call gives none until it happens again. For a log that
/// standard error does not reach (the application's).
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

/// What a solver opened on the GPU, kept for the process. Once its device
/// has stopped it is opened again for the next solve; a solve that still
/// holds the stopped one keeps it to its end.
pub struct Kept<T> {
    /// None before the first open, `Some(None)` where nothing opened.
    slot: Mutex<Option<Option<Arc<T>>>>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Kept<T> {
    /// Nothing opened yet.
    pub const fn new() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }

    /// What is kept while it is `usable`, else what `open` gives. Others
    /// wait while it opens.
    pub fn get(
        &self,
        usable: impl Fn(&T) -> bool,
        open: impl FnOnce() -> Option<T>,
    ) -> Option<Arc<T>> {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kept) = slot.as_ref()
            && kept.as_deref().is_none_or(&usable)
        {
            return kept.clone();
        }
        // The stopped one's memory goes before another is opened.
        *slot = None;
        let opened = open().map(Arc::new);
        *slot = Some(opened.clone());
        opened
    }

    /// Lets go of what is kept when it is not `usable`: the memory of a
    /// device that was lost is given back only with the device.
    pub fn forget_stopped(&self, usable: impl Fn(&T) -> bool) {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let stopped = slot
            .as_ref()
            .and_then(|kept| kept.as_deref())
            .is_some_and(|kept| !usable(kept));
        if stopped {
            *slot = None;
        }
    }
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

/// The bytes of the filled buffers whose copies wait for a submission.
///
/// wgpu fills a buffer from one of its own of the same size, which it keeps
/// until the submission that carries the copy is done. They wait in the
/// device's queue, whichever thread filled them, so they are counted for the
/// device.
struct Copies {
    /// Once this many wait, they are sent.
    most: u64,
    waiting: AtomicU64,
    /// The bytes each submission carried.
    #[cfg(test)]
    sent: Mutex<Vec<u64>>,
}

impl Copies {
    fn new(most: u64) -> Self {
        Self {
            most,
            waiting: AtomicU64::new(0),
            #[cfg(test)]
            sent: Mutex::default(),
        }
    }

    /// Counts a copy that waits now, and has them all sent once they reach
    /// the bound. Counted after wgpu took the copy: a submission of another
    /// thread in between leaves too many counted, never too few.
    fn add<E>(&self, bytes: u64, send: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
        let before = self.waiting.fetch_add(bytes, Ordering::AcqRel);
        if before.saturating_add(bytes) < self.most {
            return Ok(());
        }
        send()
    }

    /// None waits any more: the submission that follows carries them.
    fn leave(&self) {
        let _bytes = self.waiting.swap(0, Ordering::AcqRel);
        #[cfg(test)]
        self.sent.lock().expect("not poisoned").push(_bytes);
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
    /// Whether its buffers may lie in the computer's own memory: every
    /// adapter but a discrete GPU (mitcad#7364).
    pub shares_memory: bool,
    /// Set by an error no scope caught and by a lost device (the device's
    /// handlers).
    trouble: Trouble,
    copies: Copies,
}

/// The vendor of Intel's GPUs, as every graphics interface numbers it.
const INTEL: u32 = 0x8086;

/// The first of the newer builds of Intel's driver for Windows, by the last
/// two numbers of its version (`31.0.101.3000`). The builds before it are the
/// older line, the only one there is for the UHD Graphics 600 series.
const INTEL_NEWER_LINE: [u32; 2] = [101, 3000];

/// Whether making a Vulkan device on `adapter`, one of `found` on Windows,
/// is known to end the program (mitcad#7746).
///
/// wgpu's first step on a new device is a layout without bindings, for which
/// it makes a descriptor pool without sizes. Vulkan allows that, but the
/// older line of Intel's driver for Windows reads memory that is not there
/// (seen with 31.0.101.2127 on UHD Graphics 620). No error comes back that
/// could be caught, so such an adapter is not opened at all.
///
/// Vulkan's adapter does not say the driver's version in full; the same GPU's
/// DX12 adapter does. Where it does not either, the driver is not trusted.
fn ends_the_program(adapter: &wgpu::AdapterInfo, found: &[wgpu::AdapterInfo]) -> bool {
    if adapter.backend != wgpu::Backend::Vulkan || adapter.vendor != INTEL {
        return false;
    }
    let build = found
        .iter()
        .filter(|other| {
            other.backend == wgpu::Backend::Dx12
                && (other.vendor, other.device) == (adapter.vendor, adapter.device)
        })
        .find_map(|other| build_of(&other.driver));
    build.is_none_or(|build| build < INTEL_NEWER_LINE)
}

/// The last two of the four numbers of a Windows driver's version.
fn build_of(version: &str) -> Option<[u32; 2]> {
    let numbers: Vec<u32> = version
        .split('.')
        .map(|number| number.parse().ok())
        .collect::<Option<_>>()?;
    match numbers[..] {
        [_, _, third, last] => Some([third, last]),
        _ => None,
    }
}

/// The adapters of `found` to open, by their places in it, the best first:
/// a discrete GPU before an integrated one, an emulation last and only with
/// `software`. On `windows` those that end the program are left out.
fn tried(found: &[wgpu::AdapterInfo], software: bool, windows: bool) -> Vec<usize> {
    let rank = |kind: wgpu::DeviceType| match kind {
        wgpu::DeviceType::DiscreteGpu => Some(0),
        wgpu::DeviceType::IntegratedGpu => Some(1),
        wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other if software => Some(2),
        wgpu::DeviceType::Cpu if software => Some(3),
        _ => None,
    };
    let mut order: Vec<(i32, usize)> = found
        .iter()
        .enumerate()
        .filter(|(_, info)| !(windows && ends_the_program(info, found)))
        .filter_map(|(at, info)| rank(info.device_type).map(|rank| (rank, at)))
        .collect();
    order.sort_by_key(|(rank, _)| *rank);
    order.into_iter().map(|(_, at)| at).collect()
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
    let adapters = block_on(instance.enumerate_adapters(chosen));
    let infos: Vec<wgpu::AdapterInfo> = adapters.iter().map(wgpu::Adapter::get_info).collect();
    let mut why = None;
    for at in tried(&infos, software, cfg!(windows)) {
        let adapter = &adapters[at];
        let computes = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
        if !computes || !suits(&adapter.limits()) {
            continue;
        }
        let opened = device_of(label, instance.clone(), adapter)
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
    let info = adapter.get_info();
    Ok(Device {
        _instance: instance,
        name: device_name(&info),
        shares_memory: info.device_type != wgpu::DeviceType::DiscreteGpu,
        limits: device.limits(),
        device,
        queue,
        trouble,
        copies: Copies::new(MOST_WAITING),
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

    /// Whether the device still works: no error outside every scope came
    /// and it was not lost.
    pub fn usable(&self) -> bool {
        self.trouble().is_none()
    }

    /// Fails when the device has stopped, `doing` said.
    fn working(&self, doing: &str) -> Result<(), Failure> {
        if self.usable() {
            Ok(())
        } else {
            Err(self.stopped(doing))
        }
    }

    /// Runs `act` in error scopes, which are gone at every exit: what it
    /// gives, the memory error and the validation error.
    fn caught<T>(&self, act: impl FnOnce() -> T) -> (T, Option<wgpu::Error>, Option<wgpu::Error>) {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let done = act();
        let invalid = block_on(validation.pop());
        let full = block_on(memory.pop());
        (done, full, invalid)
    }

    /// Runs `act` in error scopes: a memory error is work too large, any
    /// other a stopped device. A validation error beside a memory error
    /// follows from it.
    fn scoped<T>(&self, doing: &str, act: impl FnOnce() -> T) -> Result<T, Failure> {
        let (done, full, invalid) = self.caught(act);
        if let Some(error) = full {
            let why = log!("{}: {doing}: {}", self.name, words(&error));
            return Err(Failure::full(&why));
        }
        if let Some(error) = invalid {
            return Err(self.stopped(&log!("{doing}: {}", words(&error))));
        }
        Ok(done)
    }

    /// A new buffer. One the device refuses is an error at once, so that
    /// nobody maps or binds it.
    pub fn buffer(&self, descriptor: &wgpu::BufferDescriptor<'_>) -> Result<wgpu::Buffer, Failure> {
        let label = descriptor.label.unwrap_or_default();
        let doing = log!("making {label} of {} bytes", descriptor.size);
        if let Some(kind) = testing::fault_at(label) {
            return Err(self.planned(kind, descriptor, &doing));
        }
        let buffer = self.scoped(&doing, || self.device.create_buffer(descriptor))?;
        // A lost device gives an invalid buffer and no error in any scope.
        self.working(&doing)?;
        Ok(buffer)
    }

    /// The failure of a buffer a test planned to fail: it is asked for with
    /// usages that do not go together, which every device refuses.
    fn planned(
        &self,
        kind: FaultKind,
        descriptor: &wgpu::BufferDescriptor<'_>,
        doing: &str,
    ) -> Failure {
        let (_, _, refused) = self.caught(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: descriptor.label,
                size: descriptor.size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::STORAGE,
                mapped_at_creation: descriptor.mapped_at_creation,
            })
        });
        if kind == FaultKind::Validation {
            let why = refused.as_ref().map(words).unwrap_or_default();
            return self.stopped(&log!("{doing}: {why}"));
        }
        if kind == FaultKind::Lost {
            self.device.destroy();
            note(
                &self.trouble,
                log!("device lost: {doing}, planned by a test"),
            );
        }
        Failure::full(&log!("{}: {doing}: planned by a test", self.name))
    }

    /// A new buffer with `contents`, padded with zeros to whole words and
    /// to at least one.
    ///
    /// They go over in parts, no buffer being mapped as it is made: a mapped
    /// one has a second of its size until its copy is carried out, in the
    /// computer's own memory (mitcad#7364). A whole part is on the device
    /// before the next is written, and once about 256 MiB of smaller copies
    /// wait, they are carried out before this returns (mitcad#7313).
    pub fn filled(
        &self,
        label: &str,
        contents: &[u8],
        usage: wgpu::BufferUsages,
    ) -> Result<wgpu::Buffer, Failure> {
        let word = wgpu::COPY_BUFFER_ALIGNMENT;
        let buffer = self.buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (contents.len() as u64).next_multiple_of(word).max(word),
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?;
        let doing = log!("filling {label}");
        let mut at = 0;
        // The bytes written whose copies still wait.
        let mut waiting = 0;
        for part in contents.chunks(PART) {
            let (words, rest) = part.split_at(part.len() - part.len() % word as usize);
            self.scoped(&doing, || {
                self.queue.write_buffer(&buffer, at, words);
                if !rest.is_empty() {
                    let mut last = [0; wgpu::COPY_BUFFER_ALIGNMENT as usize];
                    last[..rest.len()].copy_from_slice(rest);
                    self.queue
                        .write_buffer(&buffer, at + words.len() as u64, &last);
                }
            })?;
            if part.len() == PART {
                self.settle()?;
            } else {
                waiting = (part.len() as u64).next_multiple_of(word);
            }
            at += part.len() as u64;
        }
        self.working(&doing)?;
        self.copies.add(waiting, || self.settle())?;
        Ok(buffer)
    }

    /// Runs `build`, which makes buffers and copies into them, in error
    /// scopes: a memory error is a system too large, any other a stopped
    /// device. When it fails, what it had made is given back to the device
    /// before this returns.
    pub fn copying<T, E: From<Failure>>(
        &self,
        build: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let built = match self.scoped(COPYING, build) {
            // A refused buffer has said why itself, also when the device
            // was lost with it.
            Ok(built) => built.and_then(|made| {
                self.working(COPYING)?;
                Ok(made)
            }),
            Err(failure) => Err(failure.into()),
        };
        if built.is_err() {
            self.release();
        }
        built
    }

    /// [`Device::copying`] with the copies carried out before it returns:
    /// a system the device cannot hold is known here, before the first
    /// step, and wgpu's own copies of it are gone.
    pub fn uploading<T, E: From<Failure>>(
        &self,
        build: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let made = self.copying(build)?;
        if let Err(failure) = self.settle() {
            drop(made);
            self.release();
            return Err(failure.into());
        }
        Ok(made)
    }

    /// Submits the copies wgpu holds back and waits for them.
    fn settle(&self) -> Result<(), Failure> {
        let waited = self.scoped(COPYING, || self.send())?;
        waited.map_err(|why| self.stopped(&log!("{COPYING}: {why}")))?;
        self.working(COPYING)
    }

    /// Gives the memory of dropped buffers back: wgpu keeps those with a
    /// copy under way until it is done. What goes wrong here follows from
    /// what went wrong before, which has been told.
    fn release(&self) {
        if self.usable() {
            let _ = self.caught(|| self.send());
        }
    }

    /// Submits what wgpu holds back, and waits for it on a device that
    /// still works.
    fn send(&self) -> Result<(), String> {
        self.copies.leave();
        self.queue.submit([]);
        if self.usable() { self.wait() } else { Ok(()) }
    }

    /// Submits what `record` records, in error scopes.
    pub fn submit(
        &self,
        label: &str,
        record: impl FnOnce(&mut wgpu::CommandEncoder),
    ) -> Result<(), Failure> {
        self.scoped(&log!("submitting {label}"), || {
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
            record(&mut encoder);
            self.queue.submit([encoder.finish()]);
        })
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

    /// The report's GPU (mitcad#7746): its Vulkan driver ends the program as
    /// the device is made, so the GPU is opened over DX12, or not at all.
    /// Every other GPU is tried as before, Vulkan first where it is found
    /// first.
    #[test]
    fn a_vulkan_driver_that_ends_the_program_is_not_opened() {
        use wgpu::{Backend, DeviceType};
        let adapter = |backend, vendor, device_type, driver: &str| {
            let mut info = wgpu::AdapterInfo::new(device_type, backend);
            (info.vendor, info.device) = (vendor, 0x3EA0);
            info.driver = driver.to_owned();
            info
        };
        let integrated =
            |backend, driver| adapter(backend, INTEL, DeviceType::IntegratedGpu, driver);
        let vulkan = integrated(Backend::Vulkan, "Intel Corporation");
        let on_dx12 = |version| integrated(Backend::Dx12, version);
        let both = |version| [vulkan.clone(), on_dx12(version)];
        assert_eq!(tried(&both("31.0.101.2127"), false, true), [1]);
        assert_eq!(tried(&both("27.20.100.9664"), false, true), [1]);
        // A driver whose version nobody tells: the CPU solves.
        assert!(tried(&both("31.0.101.2127")[..1], true, true).is_empty());
        // The newer line, and the older GPU under another system.
        assert_eq!(tried(&both("32.0.101.6078"), false, true), [0, 1]);
        assert_eq!(tried(&both("31.0.101.2127")[..1], false, false), [0]);
        // A discrete GPU beside it comes first, over Vulkan.
        let discrete = adapter(Backend::Vulkan, 0x10DE, DeviceType::DiscreteGpu, "NVIDIA");
        let beside = [vulkan.clone(), on_dx12("31.0.101.2127"), discrete];
        assert_eq!(tried(&beside, false, true), [2, 1]);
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
        assert_eq!(take_fault(), Some(format!("stopped: {why}")));
        assert_eq!(take_fault(), None);
        // A full memory is no stopped device, and its words are kept too.
        assert_eq!(Failure::full("making values"), Failure::TooLarge);
        assert_eq!(take_fault().as_deref(), Some("memory full: making values"));
        // The first trouble is kept: the later ones follow from it.
        let trouble = Trouble::default();
        note(&trouble, "first".to_owned());
        note(&trouble, "second".to_owned());
        assert_eq!(
            trouble.lock().expect("not poisoned").as_deref(),
            Some("first")
        );
    }

    /// A device is opened once, and again only after it stopped; where
    /// none opened, none is tried again.
    #[test]
    fn a_stopped_gpu_is_opened_again() {
        let kept = Kept::new();
        let working = |gpu: &(u32, std::sync::atomic::AtomicBool)| {
            gpu.1.load(std::sync::atomic::Ordering::Relaxed)
        };
        let gpu = |number| Some((number, std::sync::atomic::AtomicBool::new(true)));
        let first = kept.get(working, || gpu(1)).expect("opened");
        let same = kept.get(working, || gpu(2)).expect("kept");
        assert_eq!((first.0, same.0), (1, 1));
        first.1.store(false, std::sync::atomic::Ordering::Relaxed);
        let again = kept.get(working, || gpu(3)).expect("opened again");
        assert_eq!((first.0, again.0), (1, 3));
        again.1.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(kept.get(working, || None).is_none());
        assert!(kept.get(working, || gpu(4)).is_none());
        // Let go of once it stopped, not while it works.
        let kept = Kept::new();
        let held = kept.get(working, || gpu(5)).expect("opened");
        kept.forget_stopped(working);
        assert_eq!(Arc::strong_count(&held), 2);
        held.1.store(false, std::sync::atomic::Ordering::Relaxed);
        kept.forget_stopped(working);
        assert_eq!(Arc::strong_count(&held), 1);
    }

    /// The bytes each submission of `copies` carried so far, taken.
    fn sent(copies: &Copies) -> Vec<u64> {
        std::mem::take(&mut *copies.sent.lock().expect("not poisoned"))
    }

    /// A system of over 1 GiB leaves in parts: no more waits than the bound
    /// and the largest buffer (mitcad#7313). One below the bound leaves
    /// once, at the end of its upload.
    #[test]
    fn a_large_upload_waits_in_parts() {
        const MIB: u64 = 1 << 20;
        let copies = Copies::new(MOST_WAITING);
        let upload = |sizes: &[u64]| {
            for size in sizes {
                let counted: Result<(), Failure> = copies.add(*size, || {
                    copies.leave();
                    Ok(())
                });
                counted.expect("counted");
            }
            // The end of the upload.
            copies.leave();
            sent(&copies)
        };
        let sizes = [12, 400, 400, 12, 12, 100, 100, 100, 3].map(|size| size * MIB);
        let parts = upload(&sizes);
        assert_eq!(parts, [412, 400, 324, 3].map(|size| size * MIB));
        let largest = sizes.iter().max().expect("sizes");
        assert!(parts.iter().all(|part| *part <= MOST_WAITING + largest));
        assert_eq!(parts.iter().sum::<u64>(), sizes.iter().sum::<u64>());
        assert_eq!(upload(&[MIB, 2 * MIB]), [3 * MIB]);
        // A submission that fails ends the filling with its reason.
        let failed = copies.add(MOST_WAITING, || Err(Failure::TooLarge));
        assert_eq!(failed, Err(Failure::TooLarge));
    }

    /// The same on a device, where one is, with a lower bound: the buffers
    /// hold their contents whichever part carried them, and an upload that
    /// ends early leaves nothing waiting.
    #[test]
    fn an_upload_in_parts_reaches_the_gpu() {
        // The solvers' GPU tests are skipped by the same value.
        if std::env::var("MITCAD_FEA_REQUIRE_GPU").is_ok_and(|value| value.trim() == "0") {
            return;
        }
        let opened = open("mitcad-gpu test", true, |_| true, |_| Ok(()));
        let Ok((mut device, ())) = opened else {
            println!("skipped: no GPU on this machine");
            return;
        };
        device.copies = Copies::new(64 << 10);
        let usage = wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC;
        let contents: Vec<Vec<f32>> = [5000, 5000, 5000, 5000, 25_000, 5000, 5000, 5000]
            .iter()
            .enumerate()
            .map(|(at, len)| (0..*len).map(|i| (100_000 * at + i) as f32).collect())
            .collect();
        let fill = |values: &Vec<f32>| device.filled("part", bytemuck::cast_slice(values), usage);
        let made: Result<Vec<wgpu::Buffer>, Failure> =
            device.uploading(|| contents.iter().map(fill).collect());
        let made = made.expect("uploaded");
        assert_eq!(sent(&device.copies), [80_000, 100_000, 60_000]);
        for (buffer, values) in made.iter().zip(&contents) {
            let staging = device
                .buffer(&wgpu::BufferDescriptor {
                    label: Some("read"),
                    size: buffer.size(),
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
                .expect("a buffer to read");
            device
                .submit("read", |encoder| {
                    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
                })
                .expect("submitted");
            let read = device.read(&staging, buffer.size()).expect("read");
            assert!(read == *values, "a buffer lost its contents");
        }
        // As a cancel between two buffers ends it.
        let ended: Result<(), Failure> = device.uploading(|| {
            fill(&contents[0])?;
            Err(Failure::TooLarge)
        });
        assert_eq!(ended, Err(Failure::TooLarge));
        assert_eq!(sent(&device.copies), [20_000]);
        assert_eq!(device.copies.waiting.load(Ordering::Acquire), 0);
    }
}
