// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::UnsafeCell;
use std::convert::Infallible;
use std::ffi::{CStr, c_void};
use std::fmt::Write as _;
use std::fs;
use std::hint;
use std::io;
use std::mem::{self, MaybeUninit};
use std::ptr;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use jni::EnvUnowned;
use jni::objects::{JObject, JString};
use librehup_aosp_host::{EntryError, boundary};

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
use super::find_containing_vma;
#[cfg(target_arch = "aarch64")]
use super::strip_arm64_pointer_tag;
use super::{
    CancelOutcome, CaptureSlot, CapturedSample, ProcessMaps, SymbolInfo, ThreadCaptureOutcome,
    ThreadMetadata, VmaRange, format_mapped_libraries, format_thread_entry, parse_thread_status,
};

const MAX_STACK_VMAS: usize = 4096;
const MAX_FP_FRAMES: usize = 64;
const MAX_STACK_WORDS: usize = 1024;
const POLL_TIMEOUT_MILLIS: usize = 150;
const INITIAL_SPIN_CHECKS: usize = 32;

type SigActionHandler = extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut c_void);

struct SyncCell<T>(UnsafeCell<T>);

// SAFETY: Access to static instances of `SyncCell` is strictly serialized:
// `VMA_TABLE` is written only under `DUMP_LOCK` before signals are armed and read-only inside the
// signal handler; `RAW_SAMPLE` is owned exclusively by the signal handler while `CAPTURE_SLOT` is
// in `WRITING` and exclusively by the dumper thread after `DONE` and before `IDLE`.
unsafe impl<T> Sync for SyncCell<T> {}

struct VmaTable {
    len: usize,
    ranges: [VmaRange; MAX_STACK_VMAS],
}

struct RawSample {
    has_registers: bool,
    pc: u64,
    lr: u64,
    fp: u64,
    sp: u64,
    fp_len: usize,
    fp_frames: [u64; MAX_FP_FRAMES],
    stack_len: usize,
    stack_words: [u64; MAX_STACK_WORDS],
}

static DUMP_LOCK: Mutex<()> = Mutex::new(());
static CAPTURE_SLOT: CaptureSlot = CaptureSlot::new();
static VMA_TABLE: SyncCell<VmaTable> = SyncCell(UnsafeCell::new(VmaTable {
    len: 0,
    ranges: [VmaRange { start: 0, end: 0 }; MAX_STACK_VMAS],
}));
static RAW_SAMPLE: SyncCell<RawSample> = SyncCell(UnsafeCell::new(RawSample {
    has_registers: false,
    pc: 0,
    lr: 0,
    fp: 0,
    sp: 0,
    fp_len: 0,
    fp_frames: [0; MAX_FP_FRAMES],
    stack_len: 0,
    stack_words: [0; MAX_STACK_WORDS],
}));

struct SignalGuard {
    signal: libc::c_int,
    previous: libc::sigaction,
}

impl SignalGuard {
    fn install() -> Result<Self, String> {
        let signal = libc::SIGRTMIN() + 1;
        let max_signal = libc::SIGRTMAX();
        if signal > max_signal {
            return Err(format!(
                "no free real-time signal available (SIGRTMIN+1={signal} > SIGRTMAX={max_signal})"
            ));
        }

        let mut action_uninit = MaybeUninit::<libc::sigaction>::zeroed();
        let mut previous_uninit = MaybeUninit::<libc::sigaction>::zeroed();
        let action_ptr = action_uninit.as_mut_ptr();

        // SAFETY: `action_ptr` points to zeroed storage of a valid `libc::sigaction`; `sigemptyset`
        // initializes `sa_mask` in place and `sa_sigaction` receives a valid `extern "C"` handler
        // pointer matching POSIX `SA_SIGINFO` ABI (verified against AOSP Bionic headers).
        let install_status = unsafe {
            let empty_rc = libc::sigemptyset(ptr::addr_of_mut!((*action_ptr).sa_mask));
            if empty_rc != 0 {
                return Err(format!(
                    "sigemptyset failed: {}",
                    io::Error::last_os_error()
                ));
            }
            let handler: SigActionHandler = sample_signal_handler;
            const {
                assert!(mem::size_of::<SigActionHandler>() == mem::size_of::<*const ()>());
                assert!(mem::align_of::<SigActionHandler>() >= mem::align_of::<*const ()>());
            }
            let handler_addr: libc::sighandler_t =
                ptr::from_ref(&handler).cast::<*const ()>().read().addr();
            ptr::addr_of_mut!((*action_ptr).sa_sigaction).write(handler_addr);
            ptr::addr_of_mut!((*action_ptr).sa_flags).write(libc::SA_SIGINFO | libc::SA_RESTART);
            libc::sigaction(signal, action_ptr, previous_uninit.as_mut_ptr())
        };

        if install_status != 0 {
            return Err(format!(
                "sigaction({signal}) failed: {}",
                io::Error::last_os_error()
            ));
        }

        // SAFETY: `libc::sigaction` succeeded and populated `previous_uninit`.
        let previous = unsafe { previous_uninit.assume_init() };
        Ok(Self { signal, previous })
    }
}

impl Drop for SignalGuard {
    fn drop(&mut self) {
        let mut ignore_uninit = MaybeUninit::<libc::sigaction>::zeroed();
        let ignore_ptr = ignore_uninit.as_mut_ptr();
        // SAFETY: Installing `SIG_IGN` first discards any undelivered pending occurrences of
        // `self.signal` from all threads (POSIX `sigaction` guarantee), preventing a late signal
        // from hitting `SIG_DFL` after restoring `self.previous`. Both structs are properly
        // initialized before calling `libc::sigaction`.
        unsafe {
            if libc::sigemptyset(ptr::addr_of_mut!((*ignore_ptr).sa_mask)) == 0 {
                ptr::addr_of_mut!((*ignore_ptr).sa_sigaction).write(libc::SIG_IGN);
                if libc::sigaction(self.signal, ignore_ptr, ptr::null_mut()) != 0 {}
            }
            if libc::sigaction(self.signal, &raw const self.previous, ptr::null_mut()) != 0 {}
        }
    }
}

extern "C" fn sample_signal_handler(
    _sig: libc::c_int,
    _info: *mut libc::siginfo_t,
    ucontext: *mut c_void,
) {
    // SAFETY: `gettid` is a plain async-signal-safe syscall wrapper in Bionic.
    let current_tid = unsafe { libc::gettid() };
    if !CAPTURE_SLOT.try_begin_write(current_tid) {
        return;
    }

    let sample_ptr = RAW_SAMPLE.0.get();
    // SAFETY: `CAPTURE_SLOT.try_begin_write` succeeded (`ARMED -> WRITING`), granting this signal
    // handler exclusive mutable access to `RAW_SAMPLE` until `CAPTURE_SLOT.finish_write()`.
    unsafe {
        capture_ucontext(ucontext, sample_ptr);
    }

    CAPTURE_SLOT.finish_write();
}

#[cfg(target_arch = "aarch64")]
mod aarch64_abi {
    use std::mem;

    #[repr(C, align(16))]
    pub(super) struct Reserved([u8; 4096]);

    #[repr(C, align(16))]
    pub(super) struct AospAarch64Mcontext {
        pub(super) fault_address: u64,
        pub(super) regs: [u64; 31],
        pub(super) sp: u64,
        pub(super) pc: u64,
        pub(super) pstate: u64,
        pub(super) reserved: Reserved,
    }

    #[repr(C)]
    pub(super) struct AospAarch64Ucontext {
        pub(super) uc_flags: libc::c_ulong,
        pub(super) uc_link: *mut Self,
        pub(super) uc_stack: libc::stack_t,
        pub(super) uc_sigmask: libc::sigset_t,
        pub(super) padding: [u8; 128 - mem::size_of::<libc::sigset_t>()],
        pub(super) uc_mcontext: AospAarch64Mcontext,
    }

    const _: () = {
        assert!(mem::size_of::<libc::sigset_t>() == 8);
        assert!(mem::size_of::<libc::stack_t>() == 24);
        assert!(mem::offset_of!(AospAarch64Ucontext, uc_flags) == 0);
        assert!(mem::offset_of!(AospAarch64Ucontext, uc_link) == 8);
        assert!(mem::offset_of!(AospAarch64Ucontext, uc_stack) == 16);
        assert!(mem::offset_of!(AospAarch64Ucontext, uc_sigmask) == 40);
        assert!(mem::offset_of!(AospAarch64Ucontext, padding) == 48);
        assert!(mem::offset_of!(AospAarch64Ucontext, uc_mcontext) == 176);
        assert!(mem::align_of::<AospAarch64Mcontext>() == 16);
        assert!(mem::align_of::<AospAarch64Ucontext>() == 16);
        assert!(mem::offset_of!(AospAarch64Mcontext, fault_address) == 0);
        assert!(mem::offset_of!(AospAarch64Mcontext, regs) == 8);
        assert!(mem::offset_of!(AospAarch64Mcontext, sp) == 256);
        assert!(mem::offset_of!(AospAarch64Mcontext, pc) == 264);
        assert!(mem::offset_of!(AospAarch64Mcontext, pstate) == 272);
        assert!(mem::offset_of!(AospAarch64Mcontext, reserved) == 288);
        assert!(mem::size_of::<AospAarch64Mcontext>() == 4384);
        assert!(mem::size_of::<AospAarch64Ucontext>() == 4560);
    };
}

/// # Safety
/// Caller must hold exclusive write ownership of `sample_ptr` (between `try_begin_write` and
/// `finish_write`), and `VMA_TABLE` must be immutable for the duration of the call.
#[cfg(target_arch = "aarch64")]
unsafe fn capture_ucontext(ucontext: *mut c_void, sample_ptr: *mut RawSample) {
    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).fp_len).write(0);
        ptr::addr_of_mut!((*sample_ptr).stack_len).write(0);
    }
    if ucontext.is_null() {
        // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
        unsafe {
            ptr::addr_of_mut!((*sample_ptr).has_registers).write(false);
        }
        return;
    }

    // SAFETY: POSIX `SA_SIGINFO` on AOSP aarch64 delivers a 16-byte aligned Bionic `ucontext_t`
    // matching `AospAarch64Ucontext` (offsets verified at compile time above).
    let (pc, lr, fp, sp) = unsafe {
        let uc = &*ucontext.cast::<aarch64_abi::AospAarch64Ucontext>();
        (
            strip_arm64_pointer_tag(uc.uc_mcontext.pc),
            strip_arm64_pointer_tag(uc.uc_mcontext.regs[30]),
            uc.uc_mcontext.regs[29],
            uc.uc_mcontext.sp,
        )
    };

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).has_registers).write(true);
        ptr::addr_of_mut!((*sample_ptr).pc).write(pc);
        ptr::addr_of_mut!((*sample_ptr).lr).write(lr);
        ptr::addr_of_mut!((*sample_ptr).fp).write(fp);
        ptr::addr_of_mut!((*sample_ptr).sp).write(sp);
    }

    let table_ptr = VMA_TABLE.0.get();
    // SAFETY: `VMA_TABLE` is populated before signals are armed and stays read-only until all
    // threads are sampled; `len <= MAX_STACK_VMAS`.
    let stack_vma = unsafe {
        let len = ptr::addr_of!((*table_ptr).len).read().min(MAX_STACK_VMAS);
        let ranges_ptr = ptr::addr_of!((*table_ptr).ranges).cast::<VmaRange>();
        let ranges = std::slice::from_raw_parts(ranges_ptr, len);
        find_containing_vma(ranges, sp)
    };

    let Some(vma) = stack_vma else {
        return;
    };

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr` and `vma` is a readable,
    // writable VMA from `/proc/self/maps` containing the interrupted thread's active stack pointer.
    unsafe {
        walk_aarch64_frames(fp, sp, vma, sample_ptr);
        copy_stack_words(sp, vma, sample_ptr);
    }
}

/// # Safety
/// `sample_ptr` must be exclusively owned by the caller, and `vma` must be the mapped stack range
/// containing the interrupted thread's `sp`.
#[cfg(target_arch = "aarch64")]
unsafe fn walk_aarch64_frames(initial_fp: u64, sp: u64, vma: VmaRange, sample_ptr: *mut RawSample) {
    let mut current_fp = initial_fp;
    let mut count = 0_usize;
    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    let frames_ptr = unsafe { ptr::addr_of_mut!((*sample_ptr).fp_frames).cast::<u64>() };

    while count < MAX_FP_FRAMES {
        if current_fp < sp || current_fp < vma.start || (current_fp & 0xf) != 0 {
            break;
        }
        let Some(frame_end) = current_fp.checked_add(16) else {
            break;
        };
        if frame_end > vma.end {
            break;
        }
        let Ok(fp_addr) = usize::try_from(current_fp) else {
            break;
        };
        let Ok(lr_addr) = usize::try_from(current_fp + 8) else {
            break;
        };

        // SAFETY: `current_fp` is 16-byte aligned and `[current_fp, current_fp + 16)` lies within
        // the interrupted thread's mapped readable stack VMA `vma`.
        let (next_fp, saved_lr) = unsafe {
            let next_fp = ptr::with_exposed_provenance::<u64>(fp_addr).read();
            let saved_lr = ptr::with_exposed_provenance::<u64>(lr_addr).read();
            (next_fp, saved_lr)
        };

        let stripped_lr = strip_arm64_pointer_tag(saved_lr);
        if stripped_lr != 0 {
            // SAFETY: `count < MAX_FP_FRAMES` and `frames_ptr` points to `fp_frames`.
            unsafe {
                frames_ptr.add(count).write(stripped_lr);
            }
            count += 1;
        }
        if next_fp <= current_fp {
            break;
        }
        current_fp = next_fp;
    }

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).fp_len).write(count);
    }
}

/// # Safety
/// `sample_ptr` must be exclusively owned by the caller, and `vma` must be the mapped stack range
/// containing the interrupted thread's `sp`.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
unsafe fn copy_stack_words(sp: u64, vma: VmaRange, sample_ptr: *mut RawSample) {
    let aligned_sp = sp.saturating_add(7) & !7;
    let mut word_addr = aligned_sp;
    let mut count = 0_usize;
    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    let words_ptr = unsafe { ptr::addr_of_mut!((*sample_ptr).stack_words).cast::<u64>() };

    while count < MAX_STACK_WORDS {
        let Some(word_end) = word_addr.checked_add(8) else {
            break;
        };
        if word_addr < vma.start || word_end > vma.end {
            break;
        }
        let Ok(addr_usize) = usize::try_from(word_addr) else {
            break;
        };
        // SAFETY: `word_addr` is 8-byte aligned and `[word_addr, word_addr + 8)` lies within the
        // interrupted thread's mapped readable stack VMA `vma`.
        let word = unsafe { ptr::with_exposed_provenance::<u64>(addr_usize).read() };
        // SAFETY: `count < MAX_STACK_WORDS` and `words_ptr` points to `stack_words`.
        unsafe {
            words_ptr.add(count).write(word);
        }
        count += 1;
        word_addr = word_end;
    }

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).stack_len).write(count);
    }
}

/// # Safety
/// Caller must hold exclusive write ownership of `sample_ptr` (between `try_begin_write` and
/// `finish_write`), and `VMA_TABLE` must be immutable for the duration of the call.
#[cfg(target_arch = "x86_64")]
unsafe fn capture_ucontext(ucontext: *mut c_void, sample_ptr: *mut RawSample) {
    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).fp_len).write(0);
        ptr::addr_of_mut!((*sample_ptr).stack_len).write(0);
    }
    if ucontext.is_null() {
        // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
        unsafe {
            ptr::addr_of_mut!((*sample_ptr).has_registers).write(false);
        }
        return;
    }

    // SAFETY: POSIX `SA_SIGINFO` delivers a valid `ucontext_t` pointer for the interrupted thread.
    let (pc, fp, sp) = unsafe {
        let uc = &*ucontext.cast::<libc::ucontext_t>();
        let rip = usize::try_from(libc::REG_RIP)
            .ok()
            .and_then(|idx| uc.uc_mcontext.gregs.get(idx))
            .map_or(0, |val| val.cast_unsigned());
        let rbp = usize::try_from(libc::REG_RBP)
            .ok()
            .and_then(|idx| uc.uc_mcontext.gregs.get(idx))
            .map_or(0, |val| val.cast_unsigned());
        let rsp = usize::try_from(libc::REG_RSP)
            .ok()
            .and_then(|idx| uc.uc_mcontext.gregs.get(idx))
            .map_or(0, |val| val.cast_unsigned());
        (rip, rbp, rsp)
    };

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).has_registers).write(true);
        ptr::addr_of_mut!((*sample_ptr).pc).write(pc);
        ptr::addr_of_mut!((*sample_ptr).lr).write(0);
        ptr::addr_of_mut!((*sample_ptr).fp).write(fp);
        ptr::addr_of_mut!((*sample_ptr).sp).write(sp);
    }

    let table_ptr = VMA_TABLE.0.get();
    // SAFETY: `VMA_TABLE` is populated before signals are armed and stays read-only until all
    // threads are sampled; `len <= MAX_STACK_VMAS`.
    let stack_vma = unsafe {
        let len = ptr::addr_of!((*table_ptr).len).read().min(MAX_STACK_VMAS);
        let ranges_ptr = ptr::addr_of!((*table_ptr).ranges).cast::<VmaRange>();
        let ranges = std::slice::from_raw_parts(ranges_ptr, len);
        find_containing_vma(ranges, sp)
    };

    let Some(vma) = stack_vma else {
        return;
    };

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr` and `vma` is a readable,
    // writable VMA from `/proc/self/maps` containing the interrupted thread's active stack pointer.
    unsafe {
        copy_stack_words(sp, vma, sample_ptr);
    }
}

/// # Safety
/// Caller must hold exclusive write ownership of `sample_ptr`.
#[cfg(target_arch = "arm")]
unsafe fn capture_ucontext(ucontext: *mut c_void, sample_ptr: *mut RawSample) {
    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).fp_len).write(0);
        ptr::addr_of_mut!((*sample_ptr).stack_len).write(0);
    }
    if ucontext.is_null() {
        // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
        unsafe {
            ptr::addr_of_mut!((*sample_ptr).has_registers).write(false);
        }
        return;
    }

    // SAFETY: POSIX `SA_SIGINFO` delivers a valid `ucontext_t` pointer for the interrupted thread.
    let (pc, lr, fp, sp) = unsafe {
        let uc = &*ucontext.cast::<libc::ucontext_t>();
        (
            u64::from(uc.uc_mcontext.arm_pc),
            u64::from(uc.uc_mcontext.arm_lr),
            u64::from(uc.uc_mcontext.arm_fp),
            u64::from(uc.uc_mcontext.arm_sp),
        )
    };

    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).has_registers).write(true);
        ptr::addr_of_mut!((*sample_ptr).pc).write(pc);
        ptr::addr_of_mut!((*sample_ptr).lr).write(lr);
        ptr::addr_of_mut!((*sample_ptr).fp).write(fp);
        ptr::addr_of_mut!((*sample_ptr).sp).write(sp);
    }
}

/// # Safety
/// Caller must hold exclusive write ownership of `sample_ptr`.
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64", target_arch = "arm")))]
unsafe fn capture_ucontext(_ucontext: *mut c_void, sample_ptr: *mut RawSample) {
    // SAFETY: Caller guarantees exclusive ownership of `sample_ptr`.
    unsafe {
        ptr::addr_of_mut!((*sample_ptr).has_registers).write(false);
        ptr::addr_of_mut!((*sample_ptr).fp_len).write(0);
        ptr::addr_of_mut!((*sample_ptr).stack_len).write(0);
    }
}

fn populate_vma_table(vmas: &[VmaRange]) {
    let table_ptr = VMA_TABLE.0.get();
    let count = vmas.len().min(MAX_STACK_VMAS);
    // SAFETY: Caller holds `DUMP_LOCK` and no sampling signal is installed or armed, so `VMA_TABLE`
    // has no concurrent readers or writers.
    unsafe {
        let ranges_ptr = ptr::addr_of_mut!((*table_ptr).ranges).cast::<VmaRange>();
        for (idx, &range) in vmas.iter().take(count).enumerate() {
            ranges_ptr.add(idx).write(range);
        }
        ptr::addr_of_mut!((*table_ptr).len).write(count);
    }
}

fn read_captured_sample() -> CapturedSample {
    let sample_ptr = RAW_SAMPLE.0.get();
    // SAFETY: Called only after `CAPTURE_SLOT` reached `STATE_DONE` (observed with `Acquire`
    // ordering) and before `finish_read()` transitions it back to `STATE_IDLE`, guaranteeing no
    // concurrent signal handler can write to `RAW_SAMPLE`.
    unsafe {
        let has_registers = ptr::addr_of!((*sample_ptr).has_registers).read();
        let pc = ptr::addr_of!((*sample_ptr).pc).read();
        let lr = ptr::addr_of!((*sample_ptr).lr).read();
        let fp = ptr::addr_of!((*sample_ptr).fp).read();
        let sp = ptr::addr_of!((*sample_ptr).sp).read();
        let fp_len = ptr::addr_of!((*sample_ptr).fp_len)
            .read()
            .min(MAX_FP_FRAMES);
        let fp_ptr = ptr::addr_of!((*sample_ptr).fp_frames).cast::<u64>();
        let fp_frames = std::slice::from_raw_parts(fp_ptr, fp_len).to_vec();
        let stack_len = ptr::addr_of!((*sample_ptr).stack_len)
            .read()
            .min(MAX_STACK_WORDS);
        let stack_ptr = ptr::addr_of!((*sample_ptr).stack_words).cast::<u64>();
        let stack_words = std::slice::from_raw_parts(stack_ptr, stack_len).to_vec();
        CapturedSample {
            has_registers,
            pc,
            lr,
            fp,
            sp,
            fp_frames,
            stack_words,
        }
    }
}

fn sample_thread(pid: libc::pid_t, tid: libc::pid_t, signal: libc::c_int) -> ThreadCaptureOutcome {
    if !CAPTURE_SLOT.arm(tid) {
        return ThreadCaptureOutcome::TimedOut;
    }

    // SAFETY: `pid`, `tid`, and `signal` are valid OS identifiers and our signal handler is
    // installed for `signal`.
    let send_rc = unsafe { libc::tgkill(pid, tid, signal) };
    if send_rc != 0 {
        let errno = io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        if CAPTURE_SLOT.try_cancel_or_wait() == CancelOutcome::ReadyToRead {
            let sample = read_captured_sample();
            CAPTURE_SLOT.finish_read();
            return ThreadCaptureOutcome::Captured(sample);
        }
        return ThreadCaptureOutcome::SignalFailed(errno);
    }

    for _ in 0..INITIAL_SPIN_CHECKS {
        if CAPTURE_SLOT.is_done() {
            let sample = read_captured_sample();
            CAPTURE_SLOT.finish_read();
            return ThreadCaptureOutcome::Captured(sample);
        }
        hint::spin_loop();
    }

    thread::yield_now();
    for _ in 0..POLL_TIMEOUT_MILLIS {
        if CAPTURE_SLOT.is_done() {
            let sample = read_captured_sample();
            CAPTURE_SLOT.finish_read();
            return ThreadCaptureOutcome::Captured(sample);
        }
        thread::sleep(Duration::from_millis(1));
    }

    match CAPTURE_SLOT.try_cancel_or_wait() {
        CancelOutcome::ReadyToRead => {
            let sample = read_captured_sample();
            CAPTURE_SLOT.finish_read();
            ThreadCaptureOutcome::Captured(sample)
        }
        CancelOutcome::TimedOut => ThreadCaptureOutcome::TimedOut,
    }
}

fn resolve_symbol(addr: u64) -> SymbolInfo {
    let Ok(addr_usize) = usize::try_from(addr) else {
        return SymbolInfo::default();
    };
    let mut info_uninit = MaybeUninit::<libc::Dl_info>::zeroed();
    // SAFETY: `dladdr` runs strictly on the dumper thread (outside signal context) and inspects
    // loaded ELF symbol tables for `addr` without dereferencing `addr`.
    let found = unsafe {
        libc::dladdr(
            ptr::without_provenance(addr_usize),
            info_uninit.as_mut_ptr(),
        )
    };
    if found == 0 {
        return SymbolInfo::default();
    }
    // SAFETY: `dladdr` returned non-zero and populated `info_uninit`.
    let info = unsafe { info_uninit.assume_init() };
    let dso_name = if info.dli_fname.is_null() {
        None
    } else {
        // SAFETY: `dli_fname` is a non-null NUL-terminated C string from Bionic's dynamic linker.
        Some(
            unsafe { CStr::from_ptr(info.dli_fname) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    let dso_base = if info.dli_fbase.is_null() {
        None
    } else {
        u64::try_from(info.dli_fbase.addr()).ok()
    };
    let symbol_name = if info.dli_sname.is_null() {
        None
    } else {
        // SAFETY: `dli_sname` is a non-null NUL-terminated C string from Bionic's dynamic linker.
        Some(
            unsafe { CStr::from_ptr(info.dli_sname) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    let symbol_addr = if info.dli_saddr.is_null() {
        None
    } else {
        u64::try_from(info.dli_saddr.addr()).ok()
    };

    SymbolInfo {
        dso_name,
        dso_base,
        symbol_name,
        symbol_addr,
    }
}

fn read_proc_trimmed(path: &str) -> String {
    fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

fn list_task_tids() -> Result<Vec<libc::pid_t>, io::Error> {
    let mut tids = Vec::new();
    for entry_result in fs::read_dir("/proc/self/task")? {
        let Ok(entry) = entry_result else {
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Ok(tid) = name.parse::<libc::pid_t>() {
            tids.push(tid);
        }
    }
    tids.sort_unstable();
    Ok(tids)
}

pub(super) fn dump_process_threads() -> String {
    let _guard = DUMP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = String::new();

    let maps = match fs::read_to_string("/proc/self/maps") {
        Ok(contents) => ProcessMaps::parse(&contents),
        Err(error) => {
            if writeln!(out, "failed to read /proc/self/maps: {error}").is_err() {
                return out;
            }
            ProcessMaps::default()
        }
    };

    let stack_vmas = maps.collect_stack_vmas(MAX_STACK_VMAS);
    populate_vma_table(&stack_vmas);

    let signal_guard = match SignalGuard::install() {
        Ok(guard) => Some(guard),
        Err(error) => {
            if writeln!(out, "signal sampling disabled: {error}").is_err() {
                return out;
            }
            None
        }
    };

    let tids = match list_task_tids() {
        Ok(tids) => tids,
        Err(error) => {
            if writeln!(out, "failed to read /proc/self/task: {error}").is_err() {
                return out;
            }
            Vec::new()
        }
    };

    // SAFETY: `getpid` and `gettid` are plain OS queries with no memory safety preconditions.
    let (pid, self_tid) = unsafe { (libc::getpid(), libc::gettid()) };
    let require_4byte_align = cfg!(not(target_arch = "x86_64"));

    for tid in tids {
        let comm = read_proc_trimmed(&format!("/proc/self/task/{tid}/comm"));
        let status = fs::read_to_string(format!("/proc/self/task/{tid}/status"))
            .map(|contents| parse_thread_status(&contents))
            .unwrap_or_default();
        let wchan = read_proc_trimmed(&format!("/proc/self/task/{tid}/wchan"));
        let outcome = if tid == self_tid {
            ThreadCaptureOutcome::SelfThread
        } else if let Some(guard) = &signal_guard {
            sample_thread(pid, tid, guard.signal)
        } else {
            ThreadCaptureOutcome::TimedOut
        };
        let meta = ThreadMetadata {
            tid,
            comm: &comm,
            status: &status,
            wchan: &wchan,
        };
        if format_thread_entry(
            &mut out,
            &meta,
            &outcome,
            &maps,
            require_4byte_align,
            resolve_symbol,
        )
        .is_err()
        {
            return out;
        }
    }

    drop(signal_guard);

    if format_mapped_libraries(&maps, &mut out).is_err() {
        return out;
    }

    out
}

// SAFETY: The JVM binds `external fun dumpProcessThreads(): String` in NativeEntry.kt only to an
// exported symbol with this JNI name. Its `(JNIEnv, jobject) -> jstring` signature matches that
// declaration and the safe `jni` wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_dumpProcessThreads")]
pub extern "system" fn dump_process_threads_jni<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
) -> JString<'local> {
    boundary(
        &mut env,
        |env| -> Result<JString<'local>, EntryError<Infallible>> {
            let report = dump_process_threads();
            Ok(env.new_string(&report)?)
        },
    )
}
