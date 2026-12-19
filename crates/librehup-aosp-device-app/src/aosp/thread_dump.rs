// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
mod native;
#[cfg(test)]
mod tests;

use std::fmt::{self, Write as _};
use std::hint;
use std::path::Path;
use std::sync::atomic::{AtomicI32, AtomicU8, Ordering};

pub(super) const MAX_STACK_SCAN_HITS: usize = 32;

const MIN_FP_FRAMES_BEFORE_SKIPPING_SCAN: usize = 8;
const ARM64_TBI_MASK: u64 = 0x00ff_ffff_ffff_ffff;
const ARM64_USER_VA_SIGN_BIT: u64 = 1 << 55;

const STATE_IDLE: u8 = 0;
const STATE_ARMED: u8 = 1;
const STATE_WRITING: u8 = 2;
const STATE_DONE: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct MappingPermissions(u8);

impl MappingPermissions {
    const READ: u8 = 1 << 0;
    const WRITE: u8 = 1 << 1;
    const EXEC: u8 = 1 << 2;
    const SHARED: u8 = 1 << 3;

    pub(super) fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 4 {
            return None;
        }
        let mut bits = 0_u8;
        match bytes[0] {
            b'r' => bits |= Self::READ,
            b'-' => {}
            _ => return None,
        }
        match bytes[1] {
            b'w' => bits |= Self::WRITE,
            b'-' => {}
            _ => return None,
        }
        match bytes[2] {
            b'x' => bits |= Self::EXEC,
            b'-' => {}
            _ => return None,
        }
        match bytes[3] {
            b's' => bits |= Self::SHARED,
            b'p' => {}
            _ => return None,
        }
        Some(Self(bits))
    }

    pub(super) const fn is_readable(self) -> bool {
        (self.0 & Self::READ) != 0
    }

    pub(super) const fn is_writable(self) -> bool {
        (self.0 & Self::WRITE) != 0
    }

    pub(super) const fn is_executable(self) -> bool {
        (self.0 & Self::EXEC) != 0
    }

    pub(super) const fn is_shared(self) -> bool {
        (self.0 & Self::SHARED) != 0
    }

    pub(super) fn push_display(self, out: &mut String) {
        out.push(if self.is_readable() { 'r' } else { '-' });
        out.push(if self.is_writable() { 'w' } else { '-' });
        out.push(if self.is_executable() { 'x' } else { '-' });
        out.push(if self.is_shared() { 's' } else { 'p' });
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct VmaRange {
    pub(super) start: u64,
    pub(super) end: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mapping {
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) perms: MappingPermissions,
    pub(super) file_offset: u64,
    pub(super) path: String,
}

impl Mapping {
    pub(super) const fn file_offset_for(&self, addr: u64) -> u64 {
        self.file_offset
            .saturating_add(addr.saturating_sub(self.start))
    }

    fn is_stack_candidate(&self) -> bool {
        self.perms.is_readable() && self.perms.is_writable() && !self.perms.is_executable()
    }

    fn is_prioritized_stack(&self) -> bool {
        self.path.is_empty()
            || self.path.starts_with("[stack")
            || self.path.contains("stack")
            || self.path.starts_with("[anon:")
    }

    fn is_shared_object_path(&self) -> bool {
        path_is_dso(&self.path)
    }

    fn is_mapped_library_entry(&self) -> bool {
        path_is_mapped_library(&self.path) && (self.perms.is_executable() || self.file_offset == 0)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct ProcessMaps {
    mappings: Vec<Mapping>,
    load_bases: Vec<(String, u64)>,
}

impl ProcessMaps {
    pub(super) fn parse(contents: &str) -> Self {
        let mut mappings = Vec::new();
        for line in contents.lines() {
            if let Some(mapping) = parse_map_line(line) {
                mappings.push(mapping);
            }
        }
        mappings.sort_by_key(|mapping| mapping.start);

        let mut load_bases: Vec<(String, u64)> = mappings
            .iter()
            .filter(|mapping| !mapping.path.is_empty())
            .map(|mapping| (mapping.path.clone(), mapping.start))
            .collect();
        load_bases.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        load_bases.dedup_by(|later, earlier| later.0 == earlier.0);

        Self {
            mappings,
            load_bases,
        }
    }

    pub(super) fn find_mapping(&self, addr: u64) -> Option<&Mapping> {
        let index = self
            .mappings
            .partition_point(|mapping| mapping.start <= addr);
        let mapping = index
            .checked_sub(1)
            .and_then(|idx| self.mappings.get(idx))?;
        (addr < mapping.end).then_some(mapping)
    }

    pub(super) fn find_executable_dso(&self, addr: u64) -> Option<&Mapping> {
        let mapping = self.find_mapping(addr)?;
        (mapping.perms.is_executable() && mapping.is_shared_object_path()).then_some(mapping)
    }

    pub(super) fn lowest_load_base(&self, path: &str) -> Option<u64> {
        if path.is_empty() {
            return None;
        }
        let index = self
            .load_bases
            .binary_search_by(|(candidate, _)| candidate.as_str().cmp(path))
            .ok()?;
        self.load_bases.get(index).map(|(_, base)| *base)
    }

    pub(super) fn collect_stack_vmas(&self, limit: usize) -> Vec<VmaRange> {
        let candidates: Vec<&Mapping> = self
            .mappings
            .iter()
            .filter(|mapping| mapping.is_stack_candidate())
            .collect();

        let mut selected = Vec::with_capacity(candidates.len().min(limit));
        if candidates.len() <= limit {
            for mapping in candidates {
                selected.push(VmaRange {
                    start: mapping.start,
                    end: mapping.end,
                });
            }
            return selected;
        }

        for mapping in candidates
            .iter()
            .copied()
            .filter(|mapping| mapping.is_prioritized_stack())
            .take(limit)
        {
            selected.push(VmaRange {
                start: mapping.start,
                end: mapping.end,
            });
        }
        if selected.len() < limit {
            let remaining = limit - selected.len();
            for mapping in candidates
                .iter()
                .copied()
                .filter(|mapping| !mapping.is_prioritized_stack())
                .take(remaining)
            {
                selected.push(VmaRange {
                    start: mapping.start,
                    end: mapping.end,
                });
            }
        }
        selected.sort_by_key(|range| range.start);
        selected
    }

    pub(super) fn mapped_libraries(&self) -> impl Iterator<Item = &Mapping> {
        self.mappings
            .iter()
            .filter(|mapping| mapping.is_mapped_library_entry())
    }
}

pub(super) fn find_containing_vma(ranges: &[VmaRange], addr: u64) -> Option<VmaRange> {
    let mut lo = 0_usize;
    let mut hi = ranges.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if ranges[mid].start <= addr {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let idx = lo.checked_sub(1)?;
    let range = ranges[idx];
    (addr < range.end).then_some(range)
}

#[cfg(target_arch = "aarch64")]
pub(super) fn strip_arm64_pointer_tag(addr: u64) -> u64 {
    if addr == 0 || (addr & ARM64_USER_VA_SIGN_BIT) != 0 {
        return addr;
    }
    let mut stripped = addr;
    // SAFETY: `hint #7` (`xpaclri`) is in the ARMv8 HINT encoding space: it strips the hardware
    // instruction PAC bits from `x30` using the active `TCR_EL1.T0SZ` on CPUs with `FEAT_PAuth`
    // and executes as a NOP on CPUs without it. It touches no memory and modifies only `x30`.
    unsafe {
        std::arch::asm!(
            "hint #7",
            inout("x30") stripped,
            options(pure, nomem, nostack, preserves_flags),
        );
    }
    stripped & ARM64_TBI_MASK
}

#[cfg(not(target_arch = "aarch64"))]
pub(super) const fn strip_arm64_pointer_tag(addr: u64) -> u64 {
    if (addr & ARM64_USER_VA_SIGN_BIT) == 0 {
        addr & ARM64_TBI_MASK
    } else {
        addr
    }
}

fn parse_map_line(line: &str) -> Option<Mapping> {
    let mut fields = line.split_whitespace();
    let range = fields.next()?;
    let perms_str = fields.next()?;
    let offset_str = fields.next()?;
    let _dev = fields.next()?;
    let inode_str = fields.next()?;

    let (start_str, end_str) = range.split_once('-')?;
    let start = u64::from_str_radix(start_str, 16).ok()?;
    let end = u64::from_str_radix(end_str, 16).ok()?;
    if end <= start {
        return None;
    }
    let perms = MappingPermissions::parse(perms_str)?;
    let file_offset = u64::from_str_radix(offset_str, 16).ok()?;
    let _inode = inode_str.parse::<u64>().ok()?;

    let path = extract_map_path(line, inode_str);

    Some(Mapping {
        start,
        end,
        perms,
        file_offset,
        path,
    })
}

fn extract_map_path(line: &str, inode_str: &str) -> String {
    let mut remaining = line;
    for _ in 0..4 {
        remaining = remaining.trim_start();
        let Some(end) = remaining.find(char::is_whitespace) else {
            return String::new();
        };
        remaining = &remaining[end..];
    }
    remaining = remaining.trim_start();
    if let Some(after_inode) = remaining.strip_prefix(inode_str) {
        after_inode.trim().to_owned()
    } else {
        String::new()
    }
}

fn has_extension(path: &str, expected: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn path_is_dso(path: &str) -> bool {
    let base = path.strip_suffix(" (deleted)").unwrap_or(path);
    has_extension(base, "so") || base.contains(".so.") || base.contains(".apk!")
}

fn path_is_mapped_library(path: &str) -> bool {
    let base = path.strip_suffix(" (deleted)").unwrap_or(path);
    path_is_dso(base)
        || has_extension(base, "apk")
        || has_extension(base, "odex")
        || has_extension(base, "oat")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ThreadStatus {
    pub(super) state: String,
    pub(super) voluntary_ctxt_switches: Option<u64>,
    pub(super) nonvoluntary_ctxt_switches: Option<u64>,
}

pub(super) fn parse_thread_status(contents: &str) -> ThreadStatus {
    let mut status = ThreadStatus::default();
    for line in contents.lines() {
        if let Some(value) = line.strip_prefix("State:") {
            value.trim().clone_into(&mut status.state);
        } else if let Some(value) = line.strip_prefix("voluntary_ctxt_switches:") {
            status.voluntary_ctxt_switches = value.trim().parse::<u64>().ok();
        } else if let Some(value) = line.strip_prefix("nonvoluntary_ctxt_switches:") {
            status.nonvoluntary_ctxt_switches = value.trim().parse::<u64>().ok();
        }
    }
    status
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SymbolInfo {
    pub(super) dso_name: Option<String>,
    pub(super) dso_base: Option<u64>,
    pub(super) symbol_name: Option<String>,
    pub(super) symbol_addr: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameKind {
    Pc,
    Lr,
    Fp,
    Scan,
}

impl FrameKind {
    const fn tag(self) -> &'static str {
        match self {
            Self::Pc => "pc",
            Self::Lr => "lr",
            Self::Fp => "fp",
            Self::Scan => "scan",
        }
    }
}

pub(super) fn should_run_stack_scan(fp_frames: &[u64], maps: &ProcessMaps) -> bool {
    if fp_frames.len() < MIN_FP_FRAMES_BEFORE_SKIPPING_SCAN {
        return true;
    }
    let Some(&last_frame) = fp_frames.last() else {
        return true;
    };
    let Some(mapping) = maps.find_mapping(last_frame) else {
        return true;
    };
    !mapping.path.contains("liblibrehup") && !mapping.path.ends_with("/libc.so")
}

pub(super) fn extract_stack_scan_hits(
    stack_words: &[u64],
    existing_addrs: &[u64],
    maps: &ProcessMaps,
    require_4byte_align: bool,
    max_hits: usize,
) -> Vec<u64> {
    let mut hits = Vec::new();
    for &raw_word in stack_words {
        if hits.len() >= max_hits {
            break;
        }
        let addr = strip_arm64_pointer_tag(raw_word);
        if addr == 0 {
            continue;
        }
        if require_4byte_align && (addr & 3) != 0 {
            continue;
        }
        if maps.find_executable_dso(addr).is_none() {
            continue;
        }
        if existing_addrs.contains(&addr) || hits.contains(&addr) {
            continue;
        }
        hits.push(addr);
    }
    hits
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CapturedSample {
    pub(super) has_registers: bool,
    pub(super) pc: u64,
    pub(super) lr: u64,
    pub(super) fp: u64,
    pub(super) sp: u64,
    pub(super) fp_frames: Vec<u64>,
    pub(super) stack_words: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ThreadCaptureOutcome {
    SelfThread,
    Captured(CapturedSample),
    TimedOut,
    SignalFailed(i32),
}

pub(super) struct ThreadMetadata<'a> {
    pub(super) tid: i32,
    pub(super) comm: &'a str,
    pub(super) status: &'a ThreadStatus,
    pub(super) wchan: &'a str,
}

pub(super) fn format_frame(
    out: &mut String,
    index: usize,
    kind: FrameKind,
    addr: u64,
    maps: &ProcessMaps,
    symbol: &SymbolInfo,
) -> fmt::Result {
    let prefix = match kind {
        FrameKind::Scan => '~',
        FrameKind::Pc | FrameKind::Lr | FrameKind::Fp => '#',
    };
    let tag = kind.tag();
    if let Some(mapping) = maps.find_mapping(addr) {
        let file_offset = mapping.file_offset_for(addr);
        let location = if mapping.path.is_empty() {
            "<anonymous>"
        } else {
            mapping.path.as_str()
        };
        write!(
            out,
            "  {prefix}{index:02} {tag} 0x{file_offset:016x} {location}"
        )?;
        if let Some(load_base) = maps.lowest_load_base(&mapping.path) {
            let load_offset = addr.saturating_sub(load_base);
            if load_offset != file_offset {
                write!(out, " [load+0x{load_offset:x}]")?;
            }
        }
    } else if let (Some(dso_name), Some(dso_base)) = (&symbol.dso_name, symbol.dso_base) {
        let dso_offset = addr.saturating_sub(dso_base);
        write!(
            out,
            "  {prefix}{index:02} {tag} 0x{dso_offset:016x} {dso_name}"
        )?;
    } else {
        write!(out, "  {prefix}{index:02} {tag} 0x{addr:016x} <unknown>")?;
    }

    if let Some(symbol_name) = &symbol.symbol_name {
        if let Some(symbol_addr) = symbol.symbol_addr
            && addr >= symbol_addr
        {
            let sym_offset = addr - symbol_addr;
            write!(out, " ({symbol_name}+0x{sym_offset:x})")?;
        } else {
            write!(out, " ({symbol_name})")?;
        }
    }

    writeln!(out, " [abs 0x{addr:x}]")
}

pub(super) fn format_thread_entry(
    out: &mut String,
    meta: &ThreadMetadata<'_>,
    outcome: &ThreadCaptureOutcome,
    maps: &ProcessMaps,
    require_4byte_align: bool,
    mut resolve_symbol: impl FnMut(u64) -> SymbolInfo,
) -> fmt::Result {
    let state = if meta.status.state.is_empty() {
        "?"
    } else {
        meta.status.state.as_str()
    };
    let wchan = if meta.wchan.is_empty() {
        "-"
    } else {
        meta.wchan
    };
    write!(
        out,
        "--- Thread {} \"{}\" state={state} wchan={wchan}",
        meta.tid, meta.comm
    )?;
    if let (Some(vol), Some(nonvol)) = (
        meta.status.voluntary_ctxt_switches,
        meta.status.nonvoluntary_ctxt_switches,
    ) {
        write!(out, " ctxt={vol}/{nonvol}")?;
    }
    writeln!(out, " ---")?;

    match outcome {
        ThreadCaptureOutcome::SelfThread => writeln!(out, "  (log-export dumper)"),
        ThreadCaptureOutcome::TimedOut => writeln!(out, "  (signal capture timed out)"),
        ThreadCaptureOutcome::SignalFailed(errno) => {
            writeln!(out, "  (signal delivery failed: errno={errno})")
        }
        ThreadCaptureOutcome::Captured(sample) => {
            format_captured_sample(out, sample, maps, require_4byte_align, &mut resolve_symbol)
        }
    }
}

fn format_captured_sample(
    out: &mut String,
    sample: &CapturedSample,
    maps: &ProcessMaps,
    require_4byte_align: bool,
    resolve_symbol: &mut impl FnMut(u64) -> SymbolInfo,
) -> fmt::Result {
    if !sample.has_registers {
        return writeln!(out, "  (registers unavailable on this architecture)");
    }
    writeln!(
        out,
        "  regs: pc=0x{:x} lr=0x{:x} fp=0x{:x} sp=0x{:x}",
        sample.pc, sample.lr, sample.fp, sample.sp
    )?;

    let mut frame_index = 0_usize;
    let mut seen_addrs = Vec::with_capacity(sample.fp_frames.len().saturating_add(2));

    if sample.pc != 0 {
        let symbol = resolve_symbol(sample.pc);
        format_frame(out, frame_index, FrameKind::Pc, sample.pc, maps, &symbol)?;
        frame_index += 1;
        seen_addrs.push(sample.pc);
    }

    if sample.lr != 0 && sample.lr != sample.pc {
        let symbol = resolve_symbol(sample.lr);
        format_frame(out, frame_index, FrameKind::Lr, sample.lr, maps, &symbol)?;
        frame_index += 1;
        seen_addrs.push(sample.lr);
    }

    for &frame_addr in &sample.fp_frames {
        if frame_addr == 0 {
            continue;
        }
        let symbol = resolve_symbol(frame_addr);
        format_frame(out, frame_index, FrameKind::Fp, frame_addr, maps, &symbol)?;
        frame_index += 1;
        seen_addrs.push(frame_addr);
    }

    if !sample.stack_words.is_empty() && should_run_stack_scan(&sample.fp_frames, maps) {
        let hits = extract_stack_scan_hits(
            &sample.stack_words,
            &seen_addrs,
            maps,
            require_4byte_align,
            MAX_STACK_SCAN_HITS,
        );
        if !hits.is_empty() {
            writeln!(out, "  [stack-scan]")?;
            for (scan_index, addr) in hits.into_iter().enumerate() {
                let symbol = resolve_symbol(addr);
                format_frame(out, scan_index, FrameKind::Scan, addr, maps, &symbol)?;
            }
        }
    }

    Ok(())
}

pub(super) fn format_mapped_libraries(maps: &ProcessMaps, out: &mut String) -> fmt::Result {
    writeln!(out, "--- Mapped libraries (r-xp / .so) ---")?;
    for mapping in maps.mapped_libraries() {
        write!(out, "{:012x}-{:012x} ", mapping.start, mapping.end)?;
        mapping.perms.push_display(out);
        writeln!(out, " {:08x} {}", mapping.file_offset, mapping.path)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CancelOutcome {
    TimedOut,
    ReadyToRead,
}

pub(super) struct CaptureSlot {
    state: AtomicU8,
    target_tid: AtomicI32,
}

impl CaptureSlot {
    pub(super) const fn new() -> Self {
        Self {
            state: AtomicU8::new(STATE_IDLE),
            target_tid: AtomicI32::new(0),
        }
    }

    pub(super) fn arm(&self, tid: i32) -> bool {
        if self.state.load(Ordering::Acquire) != STATE_IDLE {
            return false;
        }
        self.target_tid.store(tid, Ordering::Release);
        self.state
            .compare_exchange(STATE_IDLE, STATE_ARMED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub(super) fn try_begin_write(&self, current_tid: i32) -> bool {
        if current_tid != self.target_tid.load(Ordering::Acquire) {
            return false;
        }
        self.state
            .compare_exchange(
                STATE_ARMED,
                STATE_WRITING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    pub(super) fn finish_write(&self) {
        self.state.store(STATE_DONE, Ordering::Release);
    }

    pub(super) fn is_done(&self) -> bool {
        self.state.load(Ordering::Acquire) == STATE_DONE
    }

    pub(super) fn finish_read(&self) {
        self.target_tid.store(0, Ordering::Release);
        self.state.store(STATE_IDLE, Ordering::Release);
    }

    pub(super) fn try_cancel_or_wait(&self) -> CancelOutcome {
        match self.state.compare_exchange(
            STATE_ARMED,
            STATE_IDLE,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Err(STATE_WRITING) => {
                while self.state.load(Ordering::Acquire) != STATE_DONE {
                    hint::spin_loop();
                }
                CancelOutcome::ReadyToRead
            }
            Err(STATE_DONE) => CancelOutcome::ReadyToRead,
            Ok(_) | Err(_) => {
                self.target_tid.store(0, Ordering::Release);
                CancelOutcome::TimedOut
            }
        }
    }
}
