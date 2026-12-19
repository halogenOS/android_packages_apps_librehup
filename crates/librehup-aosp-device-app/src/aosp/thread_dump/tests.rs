// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::{
    CancelOutcome, CaptureSlot, CapturedSample, FrameKind, ProcessMaps, SymbolInfo,
    ThreadCaptureOutcome, ThreadMetadata, ThreadStatus, VmaRange, extract_stack_scan_hits,
    find_containing_vma, format_frame, format_mapped_libraries, format_thread_entry,
    parse_thread_status, should_run_stack_scan, strip_arm64_pointer_tag,
};

const SAMPLE_MAPS: &str = "\
7000000000-7000020000 r--p 00000000 fd:01 101 /product/priv-app/librehup/lib/arm64/liblibrehup.so
7000020000-7000120000 r-xp 00020000 fd:01 101 /product/priv-app/librehup/lib/arm64/liblibrehup.so
7000120000-7000130000 rw-p 00120000 fd:01 101 /product/priv-app/librehup/lib/arm64/liblibrehup.so
7100000000-7100010000 r--p 00000000 fd:02 202 /vendor/lib64/hw/vulkan.adreno.so
7100010000-7100200000 r-xp 00010000 fd:02 202 /vendor/lib64/hw/vulkan.adreno.so
7200000000-7200080000 r-xp 00040000 fd:03 303 /system/lib64/libc.so
7300000000-7300040000 r--p 00000000 fd:04 404 /data/app/base.apk
7300040000-7300080000 r-xp 00080000 fd:04 404 /data/app/base.apk!libembedded.so
7a00000000-7a00001000 ---p 00000000 00:00 0
7a00001000-7a00100000 rw-p 00000000 00:00 0 [anon:stack_and_tls:4242]
7ff8000000-7ff8800000 rw-p 00000000 00:00 0 [stack]
malformed line without range
8000-4000 rw-p 00000000 00:00 0 /bad/inverted
";

#[test]
fn parses_maps_and_computes_file_and_load_offsets() {
    let maps = ProcessMaps::parse(SAMPLE_MAPS);

    let librehup = maps.find_mapping(0x70_0002_1234);
    assert!(librehup.is_some());
    if let Some(mapping) = librehup {
        assert_eq!(
            mapping.path,
            "/product/priv-app/librehup/lib/arm64/liblibrehup.so"
        );
        assert_eq!(mapping.file_offset_for(0x70_0002_1234), 0x2_1234);
        assert_eq!(maps.lowest_load_base(&mapping.path), Some(0x70_0000_0000));
    }

    let libc_exec = maps.find_executable_dso(0x72_0000_0100);
    assert!(libc_exec.is_some());
    if let Some(mapping) = libc_exec {
        assert_eq!(mapping.file_offset_for(0x72_0000_0100), 0x4_0100);
        assert_eq!(maps.lowest_load_base(&mapping.path), Some(0x72_0000_0000));
    }

    assert!(maps.find_executable_dso(0x70_0000_0010).is_none());
    assert!(maps.find_executable_dso(0x7a_0000_2000).is_none());
    assert!(maps.find_mapping(0x7a_0000_0800).is_some());
    assert!(maps.find_mapping(0x99_0000_0000).is_none());
}

#[test]
fn collects_stack_vmas_and_binary_searches_bounds() {
    let maps = ProcessMaps::parse(SAMPLE_MAPS);
    let vmas = maps.collect_stack_vmas(64);
    assert_eq!(
        vmas,
        vec![
            VmaRange {
                start: 0x70_0012_0000,
                end: 0x70_0013_0000,
            },
            VmaRange {
                start: 0x7a_0000_1000,
                end: 0x7a_0010_0000,
            },
            VmaRange {
                start: 0x7f_f800_0000,
                end: 0x7f_f880_0000,
            },
        ]
    );

    assert_eq!(
        find_containing_vma(&vmas, 0x7a_0000_1000),
        Some(VmaRange {
            start: 0x7a_0000_1000,
            end: 0x7a_0010_0000,
        })
    );
    assert_eq!(
        find_containing_vma(&vmas, 0x7a_000f_fff8),
        Some(VmaRange {
            start: 0x7a_0000_1000,
            end: 0x7a_0010_0000,
        })
    );
    assert_eq!(find_containing_vma(&vmas, 0x7a_0010_0000), None);
    assert_eq!(find_containing_vma(&vmas, 0x7a_0000_0fff), None);
    assert_eq!(find_containing_vma(&[], 0x7a_0000_2000), None);

    let prioritized = maps.collect_stack_vmas(2);
    assert_eq!(
        prioritized,
        vec![
            VmaRange {
                start: 0x7a_0000_1000,
                end: 0x7a_0010_0000,
            },
            VmaRange {
                start: 0x7f_f800_0000,
                end: 0x7f_f880_0000,
            },
        ]
    );
}

#[test]
fn strips_arm64_top_byte_tag_on_user_addresses() {
    assert_eq!(strip_arm64_pointer_tag(0), 0);
    assert_eq!(
        strip_arm64_pointer_tag(0x2a00_0070_0002_1234),
        0x0000_0070_0002_1234
    );
    assert_eq!(
        strip_arm64_pointer_tag(0x0000_0070_0002_1234),
        0x0000_0070_0002_1234
    );
    assert_eq!(
        strip_arm64_pointer_tag(0xffff_8000_0000_1000),
        0xffff_8000_0000_1000
    );
}

#[test]
fn parses_thread_status_fields() {
    let status = parse_thread_status(
        "Name:\trenderer\n\
         State:\tS (sleeping)\n\
         Tgid:\t1000\n\
         voluntary_ctxt_switches:\t1234\n\
         nonvoluntary_ctxt_switches:\t56\n",
    );
    assert_eq!(
        status,
        ThreadStatus {
            state: "S (sleeping)".to_owned(),
            voluntary_ctxt_switches: Some(1234),
            nonvoluntary_ctxt_switches: Some(56),
        }
    );
}

#[test]
fn decides_stack_scan_and_filters_hits() {
    let maps = ProcessMaps::parse(SAMPLE_MAPS);

    let short_fp = vec![0x70_0002_1000, 0x72_0000_0100];
    assert!(should_run_stack_scan(&short_fp, &maps));

    let deep_libc = vec![
        0x70_0002_1000,
        0x70_0002_1100,
        0x70_0002_1200,
        0x70_0002_1300,
        0x70_0002_1400,
        0x70_0002_1500,
        0x70_0002_1600,
        0x72_0000_0100,
    ];
    assert!(!should_run_stack_scan(&deep_libc, &maps));

    let deep_vendor_truncated = vec![
        0x71_0001_1000,
        0x71_0001_1100,
        0x71_0001_1200,
        0x71_0001_1300,
        0x71_0001_1400,
        0x71_0001_1500,
        0x71_0001_1600,
        0x71_0001_1700,
    ];
    assert!(should_run_stack_scan(&deep_vendor_truncated, &maps));

    let stack_words = [
        0,
        0x7a_0000_2000,
        0x70_0002_1234,
        0x70_0002_1235,
        0x3f00_0071_0001_2000,
        0x71_0001_2000,
        0x73_0004_0400,
        0x72_0000_0200,
    ];
    let existing = [0x70_0002_1234];
    let hits = extract_stack_scan_hits(&stack_words, &existing, &maps, true, 2);
    assert_eq!(hits, vec![0x71_0001_2000, 0x73_0004_0400]);
}

#[test]
fn formats_frames_threads_and_mapped_libraries() {
    let maps = ProcessMaps::parse(SAMPLE_MAPS);
    let mut frame_line = String::new();
    let symbol = SymbolInfo {
        dso_name: Some("/system/lib64/libc.so".to_owned()),
        dso_base: Some(0x72_0000_0000),
        symbol_name: Some("syscall".to_owned()),
        symbol_addr: Some(0x72_0000_00e0),
    };
    let result = format_frame(
        &mut frame_line,
        0,
        FrameKind::Pc,
        0x72_0000_0100,
        &maps,
        &symbol,
    );
    assert!(result.is_ok());
    assert_eq!(
        frame_line,
        "  #00 pc 0x0000000000040100 /system/lib64/libc.so [load+0x100] (syscall+0x20) [abs 0x7200000100]\n"
    );

    let status = ThreadStatus {
        state: "S (sleeping)".to_owned(),
        voluntary_ctxt_switches: Some(10),
        nonvoluntary_ctxt_switches: Some(2),
    };
    let meta = ThreadMetadata {
        tid: 4242,
        comm: "renderer",
        status: &status,
        wchan: "futex_wait_queue",
    };
    let sample = CapturedSample {
        has_registers: true,
        pc: 0x71_0001_1000,
        lr: 0x70_0002_1234,
        fp: 0x7a_0001_0000,
        sp: 0x7a_0000_ff00,
        fp_frames: vec![0x70_0002_2000],
        stack_words: vec![0x70_0002_1234, 0x72_0000_0200],
    };
    let mut thread_out = String::new();
    let formatted = format_thread_entry(
        &mut thread_out,
        &meta,
        &ThreadCaptureOutcome::Captured(sample),
        &maps,
        true,
        |_| SymbolInfo::default(),
    );
    assert!(formatted.is_ok());
    assert!(thread_out.contains(
        "--- Thread 4242 \"renderer\" state=S (sleeping) wchan=futex_wait_queue ctxt=10/2 ---"
    ));
    assert!(thread_out.contains("#00 pc 0x0000000000011000 /vendor/lib64/hw/vulkan.adreno.so"));
    assert!(
        thread_out.contains(
            "#01 lr 0x0000000000021234 /product/priv-app/librehup/lib/arm64/liblibrehup.so"
        )
    );
    assert!(
        thread_out.contains(
            "#02 fp 0x0000000000022000 /product/priv-app/librehup/lib/arm64/liblibrehup.so"
        )
    );
    assert!(thread_out.contains("[stack-scan]"));
    assert!(thread_out.contains("~00 scan 0x0000000000040200 /system/lib64/libc.so"));

    let mut special_out = String::new();
    for outcome in [
        ThreadCaptureOutcome::SelfThread,
        ThreadCaptureOutcome::TimedOut,
        ThreadCaptureOutcome::SignalFailed(3),
    ] {
        assert!(
            format_thread_entry(&mut special_out, &meta, &outcome, &maps, true, |_| {
                SymbolInfo::default()
            },)
            .is_ok()
        );
    }
    assert!(special_out.contains("(log-export dumper)"));
    assert!(special_out.contains("(signal capture timed out)"));
    assert!(special_out.contains("(signal delivery failed: errno=3)"));

    let mut mapped_out = String::new();
    assert!(format_mapped_libraries(&maps, &mut mapped_out).is_ok());
    assert!(mapped_out.contains("--- Mapped libraries (r-xp / .so) ---"));
    assert!(mapped_out.contains("liblibrehup.so"));
    assert!(mapped_out.contains("base.apk!libembedded.so"));
    assert!(!mapped_out.contains("00120000 /product/priv-app/librehup/lib/arm64/liblibrehup.so"));
    assert!(!mapped_out.contains("[stack]"));
}

#[test]
fn capture_slot_enforces_tid_and_handles_timeout_races() {
    let slot = CaptureSlot::new();

    assert!(slot.arm(101));
    assert!(!slot.arm(102));
    assert!(!slot.try_begin_write(999));
    assert!(slot.try_begin_write(101));
    assert!(!slot.try_begin_write(101));
    assert!(!slot.is_done());
    slot.finish_write();
    assert!(slot.is_done());
    slot.finish_read();

    assert!(slot.arm(202));
    assert_eq!(slot.try_cancel_or_wait(), CancelOutcome::TimedOut);
    assert!(!slot.try_begin_write(202));

    let shared = Arc::new(CaptureSlot::new());
    assert!(shared.arm(303));
    assert!(shared.try_begin_write(303));
    let writer = Arc::clone(&shared);
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(5));
        writer.finish_write();
    });
    assert_eq!(shared.try_cancel_or_wait(), CancelOutcome::ReadyToRead);
    assert!(shared.is_done());
    shared.finish_read();
    assert!(handle.join().is_ok());

    assert!(shared.arm(404));
}
