use super::*;

// Positive tests
#[test]
fn version_reservations_exclude_duplicates_but_not_other_versions() {
    let name = format!("HardwareInfo-test-{}-stable", std::process::id());
    let other = format!("HardwareInfo-test-{}-prerelease", std::process::id());
    let ReservationResult::Acquired(first) = reserve_version(&name, false).unwrap() else {
        panic!("first launch must reserve the version");
    };
    assert!(matches!(
        reserve_version(&name, false),
        Ok(ReservationResult::AlreadyRunning)
    ));
    let ReservationResult::Acquired(second) = reserve_version(&other, false).unwrap() else {
        panic!("a different version must be allowed");
    };
    drop((first, second));
    assert!(matches!(
        reserve_version(&name, false),
        Ok(ReservationResult::Acquired(_))
    ));
}

#[test]
fn handoff_keeps_the_reservation_until_the_replacement_exits() {
    let name = format!("HardwareInfo-test-{}-handoff", std::process::id());
    let ReservationResult::Acquired(parent) = reserve_version(&name, false).unwrap() else {
        panic!("parent must reserve the version");
    };
    let ReservationResult::Acquired(child) = reserve_version(&name, true).unwrap() else {
        panic!("replacement must retain the reservation");
    };
    drop(parent);
    assert!(matches!(
        reserve_version(&name, false),
        Ok(ReservationResult::AlreadyRunning)
    ));
    drop(child);
    assert!(matches!(
        reserve_version(&name, false),
        Ok(ReservationResult::Acquired(_))
    ));
}

#[test]
fn reservation_blocks_a_second_process_and_allows_its_handoff_handle() {
    let name = format!("HardwareInfo-test-{}-process", std::process::id());
    let ReservationResult::Acquired(parent) = reserve_version(&name, false).unwrap() else {
        panic!("parent must reserve the version");
    };
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "window::tests::reservation_child_fixture",
            "--ignored",
        ])
        .env("HARDWARE_INFO_TEST_RESERVATION", &name)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child reservation fixture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("test result: ok. 1 passed;"),
        "child reservation fixture did not run"
    );
    drop(parent);
}

#[test]
#[ignore = "launched by the reservation process test"]
fn reservation_child_fixture() {
    let name = std::env::var("HARDWARE_INFO_TEST_RESERVATION").unwrap();
    assert!(matches!(
        reserve_version(&name, false),
        Ok(ReservationResult::AlreadyRunning)
    ));
    assert!(matches!(
        reserve_version(&name, true),
        Ok(ReservationResult::Acquired(_))
    ));
}

#[test]
fn tray_recovery_identifies_the_exact_version() {
    let window = HiddenWindow::new(dashboard());
    let stable = wide(&version_name("1.3.0"));
    assert_ne!(
        // SAFETY: the live fixture owns the window; the marker is opaque and
        // the terminated property name remains live through the call.
        unsafe {
            SetPropW(
                window.0,
                stable.as_ptr(),
                std::ptr::without_provenance_mut(1),
            )
        },
        0
    );
    assert!(window_has_version(window.0, "1.3.0"));
    assert!(!window_has_version(window.0, "1.3.0-beta.1"));
    // SAFETY: remove the fixture's property before destroying its window.
    unsafe { RemovePropW(window.0, stable.as_ptr()) };
}

#[test]
fn handoff_hides_the_original_and_reveals_it_after_a_clean_failure() {
    let window = HiddenWindow::new(dashboard());
    // SAFETY: this test owns the live fixture window.
    unsafe { ShowWindow(window.0, SW_SHOW) };
    assert_eq!(window.send(WM_HIDE_FOR_HANDOFF, 0, 0), 0);
    app_from_window(window.0).unwrap().handoff_pending = true;
    assert_eq!(window.send(WM_HIDE_FOR_HANDOFF, 0, 0), 1);
    // SAFETY: read-only visibility query on the live fixture.
    assert_eq!(unsafe { IsWindowVisible(window.0) }, 0);
    let revealed = Cell::new(false);
    let (status, details) = handoff::encode_result(Err(HandoffError::Cancelled.into()));
    finish_handoff(
        window.0,
        status,
        details,
        &|_| revealed.set(true),
        &|_, _, _, _, _| {},
        &|_, _| Ok(()),
    );
    assert!(revealed.get());
}

#[test]
fn release_checks_do_not_start_when_the_selected_mode_is_off() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.settings.release_check, ReleaseCheckMode::Off);

    start_release_check(window.0, app);

    assert!(!app.release_check_pending);
    assert_eq!(app.release_last_checked, None);
    assert_eq!(
        *app.release_status.lock().unwrap(),
        release_check::ReleaseStatus::NeverChecked
    );
}

#[test]
fn showing_dashboard_starts_the_opted_in_release_check() {
    let mut app = dashboard();
    app.settings.release_check = ReleaseCheckMode::Release;
    let window = HiddenWindow::new(app);
    let called = std::cell::Cell::new(false);

    show_dashboard_with(window.0, |hwnd, app| {
        assert_eq!(hwnd, window.0);
        assert_eq!(app.settings.release_check, ReleaseCheckMode::Release);
        called.set(true);
    });

    assert!(called.get());
}

// Negative tests
#[test]
fn handoff_cannot_start_without_an_existing_reservation() {
    let name = format!("HardwareInfo-test-{}-missing", std::process::id());
    assert!(reserve_version(&name, true).is_err());
}

#[test]
fn reservation_rejects_an_existing_object_of_the_wrong_type() {
    let name = format!("HardwareInfo-test-{}-collision", std::process::id());
    let full_name = wide(&format!("Local\\{name}"));
    // SAFETY: the terminated name is valid and the returned event is closed.
    let event = unsafe {
        windows_sys::Win32::System::Threading::CreateEventW(null(), 0, 0, full_name.as_ptr())
    };
    assert!(!event.is_null());
    assert!(reserve_version(&name, false).is_err());
    // SAFETY: the successful call above returned this owned event handle.
    unsafe { CloseHandle(event) };
}

#[test]
fn reservation_does_not_grant_mutex_mutation_access() {
    let name = format!("HardwareInfo-test-{}-access", std::process::id());
    let ReservationResult::Acquired(_reservation) = reserve_version(&name, false).unwrap() else {
        panic!("first launch must reserve the version");
    };
    let full_name = wide(&format!("Local\\{name}"));
    // SAFETY: the name is terminated; a successful handle is closed below.
    let handle = unsafe {
        OpenMutexW(
            windows_sys::Win32::System::Threading::MUTEX_MODIFY_STATE,
            0,
            full_name.as_ptr(),
        )
    };
    if !handle.is_null() {
        // SAFETY: this closes the unexpected handle before failing the test.
        unsafe { CloseHandle(handle) };
        panic!("reservation unexpectedly granted mutation access");
    }
}

#[test]
fn handoff_does_not_reveal_the_original_if_child_cleanup_failed() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.handoff_pending = true;
    app.handoff_hidden = true;
    let revealed = Cell::new(false);
    let failure = HandoffFailure {
        cause: HandoffError::CommitTimedOut,
        rollback_error: None,
        cleanup_error: Some(handoff::CleanupError::TimedOut),
    };
    let (status, details) = handoff::encode_result(Err(failure));
    finish_handoff(
        window.0,
        status,
        details,
        &|_| revealed.set(true),
        &|_, _, _, actual, _| assert_eq!(actual, failure),
        &|_, _| Ok(()),
    );
    assert!(!revealed.get());
}

#[test]
fn showing_dashboard_does_not_check_releases_when_checks_are_off() {
    let window = HiddenWindow::new(dashboard());
    let called = std::cell::Cell::new(false);

    show_dashboard_with(window.0, |_, _| called.set(true));

    assert!(!called.get());
}

use crate::display::{Display, Inventory as DisplayInventory, Orientation};
use crate::settings::{RefreshInterval, TemperatureUnit, Theme};
use crate::view::SectionHit;
use hardware_info::device::DeviceInfo;
use hardware_info::model::{
    Arch, Battery, BatteryAvailability, BatteryPowerState, Fan, Group, MemoryUse, Temperature,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, MSG, PM_REMOVE, PeekMessageW, SendMessageW, SetWindowPos,
};

fn fixture_rows(info: &SystemInfo, snapshot: &Snapshot, unit: TemperatureUnit) -> DashboardRows {
    DashboardRows::new(
        info,
        snapshot,
        unit,
        hardware_info::number_format::NumberFormat::invariant(),
    )
}

fn save_section_layout(_: usize, _: &SectionLayout) -> Result<(), u32> {
    Ok(())
}

fn section_hit(section: SectionId, top: i32) -> SectionHit {
    SectionHit {
        section,
        bounds: Area {
            left: 20,
            top,
            right: 180,
            bottom: top + 40,
        },
        handle: Area {
            left: 20,
            top,
            right: 44,
            bottom: top + 24,
        },
        toggle: Area {
            left: 48,
            top,
            right: 150,
            bottom: top + 30,
        },
    }
}

fn dashboard() -> App {
    let info = SystemInfo {
        device: DeviceInfo {
            manufacturer: Some("Fixture maker".into()),
            model: Some("Fixture model".into()),
            ..DeviceInfo::default()
        },
        cpu_name: "Fixture processor".into(),
        logical_processors: 4,
        gpus: Vec::new(),
        npus: Vec::new(),
        gpu_details: Vec::new(),
        npu_details: Vec::new(),
        network_hardware: hardware_info::model::NetworkHardware::default(),
        optical_drives: hardware_info::model::OpticalDriveInventory::default(),
        build_arch: Arch::X64,
        native_arch: Arch::X64,
        hardware: Default::default(),
    };
    let snapshot = Snapshot::default();
    let rows = fixture_rows(&info, &snapshot, Settings::default().unit);
    App {
        info,
        displays: DisplayInventory::default(),
        snapshot,
        storage: StorageSnapshot::default(),
        dxcore: dxcore::Snapshot::default(),
        rows: RefCell::new(rows),
        rows_dirty: Cell::new(false),
        sampling_pending: false,
        minimized: false,
        in_size_move: false,
        process: None,
        shared: Arc::new(Shared {
            latest: Mutex::new(None),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            interval_secs: AtomicU32::new(Settings::default().refresh.seconds()),
        }),
        worker: None,
        settings: Settings::default(),
        temperature_tracking: TemperatureTracking::default(),
        section_layout: SectionLayout::default(),
        save_section_layout,
        section_drag: None,
        drop_target: None,
        keyboard_reorder: None,
        saved_placement: None,
        placement_load_error: None,
        elevated: Some(false),
        profile: None,
        handoff_child: false,
        startup_action: StartupAction::Show,
        handoff_pending: false,
        handoff_hidden: false,
        handoff_target: None,
        handoff_cancelled: Arc::new(AtomicBool::new(false)),
        handoff_committed: Arc::new(AtomicBool::new(false)),
        dark: false,
        dpi: 96,
        resources: None,
        hints: Hints::default(),
        scroll: 0,
        content_height: 0,
        live_span: Cell::new((0, 0)),
        scrollbar: (0, 0, 0),
        scrollbar_window: null_mut(),
        menu_popup: null_mut(),
        open_menu: None,
        bar_hot: None,
        footer_hot: false,
        footer_link_focused: false,
        copy_feedback: None,
        tray_icon: null_mut(),
        taskbar_created: 0,
        release_status: Arc::new(Mutex::new(release_check::ReleaseStatus::NeverChecked)),
        release_check_pending: false,
        release_last_checked: None,
    }
}

fn reading_sample(cpu_mhz: u32) -> Sample {
    Sample {
        snapshot: Snapshot {
            cpu_mhz: Some(cpu_mhz),
            temperatures: vec![Temperature {
                id: "fixture".into(),
                label: "Fixture zone".into(),
                group: Group::Cpu,
                celsius: Some(f64::from(cpu_mhz) / 100.0),
            }],
            ..Snapshot::default()
        },
        storage: StorageSnapshot::default(),
        dxcore: dxcore::Snapshot::default(),
        process: None,
    }
}

// Positive tests
#[test]
fn section_copy_passes_the_visible_formatted_rows_to_the_clipboard_writer() {
    let app = dashboard();
    app.rows.borrow_mut().cpu = vec![
        Row::found("Current clock", "2,400 MHz"),
        Row::missing("Unavailable field", "n/a"),
        Row::found("", "Second processor"),
    ];
    let copied = RefCell::new(None);

    let result = copy_section_with(&app, SectionId::Processor, |text| {
        *copied.borrow_mut() = Some(text.to_string());
        Ok(())
    });

    assert_eq!(result, Ok(()));
    assert_eq!(
        copied.into_inner().as_deref(),
        Some("Central Processing Unit (CPU)\r\nCurrent clock: 2,400 MHz\r\nSecond processor")
    );
}

// Negative tests
#[test]
fn collapsed_section_copy_contains_only_its_heading() {
    let mut app = dashboard();
    app.rows.borrow_mut().cpu = vec![Row::found("Current clock", "2,400 MHz")];
    app.section_layout.toggle_collapsed(SectionId::Processor);

    assert_eq!(
        section_copy_text(&app, SectionId::Processor),
        "Central Processing Unit (CPU)"
    );
}

#[test]
fn section_copy_propagates_clipboard_writer_errors() {
    let app = dashboard();

    assert_eq!(
        copy_section_with(&app, SectionId::Processor, |_| Err(5)),
        Err(5)
    );
}

// Positive tests
#[test]
fn interactive_resize_keeps_readings_fixed_while_layout_paints_and_then_resumes() {
    let window = HiddenWindow::new(dashboard());
    let shared = Arc::clone(&app_from_window(window.0).unwrap().shared);
    for cancel in [false, true] {
        let app = app_from_window(window.0).unwrap();
        app.accept_sample(reading_sample(2400), |_| true);
        let before = app.snapshot.clone();
        let before_clock = app
            .dashboard_rows()
            .cpu
            .iter()
            .find(|row| row.label == "Current clock")
            .unwrap()
            .value
            .clone();

        window.send(WM_ENTERSIZEMOVE, 0, 0);
        for clock in [2500, 2600, 2700] {
            window.send(WM_SIZE, 0, 0);
            assert!(shared.paused.load(Ordering::Relaxed));
            *shared.latest.lock().unwrap() = Some(reading_sample(clock));
            window.send(WM_APP_SAMPLE, 0, 0);
            window.send(WM_PAINT, 0, 0);
            let app = app_from_window(window.0).unwrap();
            assert_eq!(app.snapshot, before);
            assert!(!app.rows_dirty.get());
            assert!(app.content_height > 0);
            assert_eq!(
                app.dashboard_rows()
                    .cpu
                    .iter()
                    .find(|row| row.label == "Current clock")
                    .unwrap()
                    .value,
                before_clock
            );
            assert!(shared.latest.lock().unwrap().is_none());
        }
        if cancel {
            window.send(WM_CANCELMODE, 0, 0);
        }
        // Windows sends the same exit notification after release or Escape.
        window.send(WM_EXITSIZEMOVE, 0, 0);
        assert!(!shared.paused.load(Ordering::Relaxed));
        *shared.latest.lock().unwrap() = Some(reading_sample(2800));
        window.send(WM_APP_SAMPLE, 0, 0);
        assert_eq!(
            app_from_window(window.0).unwrap().snapshot,
            reading_sample(2800).snapshot
        );
    }
}

#[test]
fn resize_pauses_worker_until_exit_without_size_messages_triggering_extra_polls() {
    let window = HiddenWindow::new(dashboard());
    let shared = Arc::clone(&app_from_window(window.0).unwrap().shared);
    let interval = shared.interval_secs.load(Ordering::Relaxed);
    window.send(WM_ENTERSIZEMOVE, 0, 0);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (sample_tx, sample_rx) = std::sync::mpsc::channel();
    let worker_shared = Arc::clone(&shared);
    let hwnd = window.0 as usize;
    let worker = thread::spawn(move || {
        ready_tx.send(()).unwrap();
        sample_on_worker(
            hwnd,
            &worker_shared,
            1,
            || {
                sample_tx.send(()).unwrap();
                (reading_sample(2400).snapshot, dxcore::Snapshot::default())
            },
            StorageSnapshot::default,
        );
    });
    app_from_window(window.0).unwrap().worker = Some(worker.thread().clone());
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    for _ in 0..3 {
        window.send(WM_SIZE, 0, 0);
    }
    assert_eq!(
        sample_rx
            .recv_timeout(Duration::from_secs(u64::from(interval)) + Duration::from_millis(100)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    );
    window.send(WM_EXITSIZEMOVE, 0, 0);
    sample_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let started = Instant::now();
    while window.take_message(WM_APP_SAMPLE).is_none() {
        assert!(started.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(10));
    }
    window.send(WM_APP_SAMPLE, 0, 0);
    assert_eq!(
        app_from_window(window.0).unwrap().snapshot.cpu_mhz,
        Some(2400)
    );
    for _ in 0..3 {
        window.send(WM_SIZE, 0, 0);
    }
    assert_eq!(
        sample_rx.recv_timeout(Duration::from_millis(100)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    );
    assert_eq!(shared.interval_secs.load(Ordering::Relaxed), interval);
    drop(window);
    worker.join().unwrap();
}

// Negative tests
#[test]
fn poll_finishing_after_pause_skips_storage_and_publication() {
    let window = HiddenWindow::new(dashboard());
    let shared = Arc::clone(&app_from_window(window.0).unwrap().shared);
    let storage_reads = Cell::new(0);
    sample_on_worker(
        window.0 as usize,
        &shared,
        1,
        || {
            shared.paused.store(true, Ordering::Relaxed);
            shared.stop.store(true, Ordering::Relaxed);
            (reading_sample(2400).snapshot, dxcore::Snapshot::default())
        },
        || {
            storage_reads.set(storage_reads.get() + 1);
            StorageSnapshot::default()
        },
    );
    assert_eq!(storage_reads.get(), 0);
    assert!(shared.latest.lock().unwrap().is_none());
    assert!(window.take_message(WM_APP_SAMPLE).is_none());
}

#[test]
fn overlapping_minimize_and_resize_pauses_do_not_resume_each_other() {
    let window = HiddenWindow::new(dashboard());
    let shared = Arc::clone(&app_from_window(window.0).unwrap().shared);
    window.send(WM_ENTERSIZEMOVE, 0, 0);
    window.send(WM_SIZE, SIZE_MINIMIZED as WPARAM, 0);
    window.send(WM_EXITSIZEMOVE, 0, 0);
    assert!(shared.paused.load(Ordering::Relaxed));
    window.send(WM_ENTERSIZEMOVE, 0, 0);
    window.send(WM_SIZE, 0, 0);
    assert!(shared.paused.load(Ordering::Relaxed));
    window.send(WM_EXITSIZEMOVE, 0, 0);
    assert!(!shared.paused.load(Ordering::Relaxed));

    let app = app_from_window(window.0).unwrap();
    app.sampling_pending = true;
    window.send(WM_ENTERSIZEMOVE, 0, 0);
    *shared.latest.lock().unwrap() = Some(reading_sample(2400));
    window.send(WM_APP_SAMPLE, 0, 0);
    assert!(app_from_window(window.0).unwrap().sampling_pending);
    window.send(WM_EXITSIZEMOVE, 0, 0);
    *shared.latest.lock().unwrap() = Some(reading_sample(2500));
    window.send(WM_APP_SAMPLE, 0, 0);
    assert!(!app_from_window(window.0).unwrap().sampling_pending);
}

// Positive tests
#[test]
fn battery_estimate_remains_in_layout_when_it_becomes_unavailable() {
    for custom_layout in [false, true] {
        let mut app = dashboard();
        app.snapshot.battery_availability = BatteryAvailability::Available;
        app.snapshot.batteries.push(Battery {
            label: "Battery 1".into(),
            charge_percent: Some(50),
            remaining_mwh: None,
            design_mwh: None,
            full_mwh: None,
            cycle_count: None,
            retention_percent: None,
            power_state: BatteryPowerState::Charging,
            rate_mw: Some(1000),
            temperature_tenth_kelvin: None,
            estimated_minutes: Some(69),
        });
        if custom_layout {
            app.section_layout
                .move_to_other_column(SectionId::Power, true);
        }
        app.rows_dirty.set(true);
        app.rebuild_resources();
        let dc = Canvas::new();
        let client = RECT {
            right: 1600,
            bottom: 2400,
            ..RECT::default()
        };
        let mut hints = Hints::default();
        let before = draw(dc.0, client, &app, &mut hints);
        let power_height = |hints: &Hints| {
            let bounds = hints
                .sections
                .iter()
                .find(|hit| hit.section == SectionId::Power)
                .unwrap()
                .bounds;
            bounds.bottom - bounds.top
        };
        let before_power = power_height(&hints);
        app.snapshot.batteries[0].estimated_minutes = None;
        app.snapshot.batteries[0].power_state = BatteryPowerState::Unknown;
        app.rows_dirty.set(true);
        assert_eq!(draw(dc.0, client, &app, &mut hints), before);
        assert_eq!(power_height(&hints), before_power);
    }
}

// Positive tests
#[test]
fn collapsing_a_section_keeps_its_header_and_removes_its_rows() {
    let mut app = dashboard();
    app.rebuild_resources();
    let dc = Canvas::new();
    let client = RECT {
        right: 1200,
        bottom: 1800,
        ..RECT::default()
    };
    let mut hints = Hints::default();
    draw(dc.0, client, &app, &mut hints);
    let expanded = hints
        .sections
        .iter()
        .find(|hit| hit.section == SectionId::System)
        .copied()
        .unwrap();

    app.section_layout.toggle_collapsed(SectionId::System);
    draw(dc.0, client, &app, &mut hints);
    let collapsed = hints
        .sections
        .iter()
        .find(|hit| hit.section == SectionId::System)
        .copied()
        .unwrap();

    assert!(
        collapsed.bounds.bottom - collapsed.bounds.top
            < expanded.bounds.bottom - expanded.bounds.top
    );
    assert!(collapsed.toggle.right > collapsed.toggle.left);
    assert!(app.section_layout.is_collapsed(SectionId::System));
}

#[test]
fn display_groups_have_only_an_inter_display_gap_at_each_dpi() {
    let mut app = dashboard();
    let dc = Canvas::new();
    let painter = Painter {
        dc: dc.0,
        visible_height: 2400,
    };
    for dpi in [96, 144] {
        app.dpi = dpi;
        app.rebuild_resources();
        let s = |value| scale(value, dpi);
        for count in 0..=3 {
            let inventory = DisplayInventory::available(
                (0..count)
                    .map(|index| Display {
                        label: format!("Display {}", index + 1),
                        manufacturer: None,
                        model: None,
                        resolution: None,
                        refresh_rate: None,
                        orientation: None,
                        connection: None,
                    })
                    .collect(),
            );
            let rows = inventory.rows(&hardware_info::number_format::NumberFormat::invariant());
            let layout = SectionLayout::default();
            for show_unavailable in [false, true] {
                let mut hints = Hints::default();
                let mut board = Dashboard {
                    painter: &painter,
                    resources: app.resources.as_ref().unwrap(),
                    palette: app.palette(),
                    dpi,
                    columns: Columns::new(s(1080), 0, s),
                    hints: &mut hints,
                    show_unavailable,
                    layout: &layout,
                    keyboard_reorder: None,
                    label_alignment: app.settings.label_alignment,
                };
                let body = board.rows(Card::Displays, &rows, None).unwrap();
                let visible_count = visible_rows(&rows, show_unavailable, None).count();
                assert_eq!(
                    body.bottom - body.top,
                    visible_count as i32 * s(26) + (count - 1).max(0) * s(12),
                    "display count={count}, dpi={dpi}, show unavailable={show_unavailable}"
                );
            }
        }
    }
}

#[test]
fn unavailable_cards_take_no_space_and_toggle_without_a_new_sample() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.elevated = Some(!cfg!(feature = "microsoft-store"));
    app.rebuild_resources();
    let dc = Canvas::new();
    let client = RECT {
        right: 460,
        bottom: 560,
        ..RECT::default()
    };
    let mut hints = Hints::default();
    let hidden_height = draw(dc.0, client, app, &mut hints);
    assert!(hints.buttons.iter().all(|hint| !matches!(
        hint.target,
        HintTarget::Information(Card::Power | Card::Storage | Card::Fans)
            | HintTarget::Copy(SectionId::Power | SectionId::Storage | SectionId::Fans)
    )));

    let enabled = Settings {
        show_unavailable: true,
        ..app.settings
    };
    apply_settings_with(window.0, app, enabled, false, |_| Ok(()));
    let shown_height = draw(dc.0, client, app, &mut hints);
    assert!(shown_height > hidden_height);
    for card in [Card::Power, Card::Storage, Card::Fans] {
        assert!(
            hints
                .buttons
                .iter()
                .any(|hint| hint.target == HintTarget::Information(card))
        );
    }
    hints.open = Some(HintTarget::Information(Card::Power));
    hints.focused = Some(HintTarget::Information(Card::Power));
    apply_settings_with(window.0, app, Settings::default(), true, |_| Ok(()));
    assert_eq!(draw(dc.0, client, app, &mut hints), hidden_height);
    assert_eq!((hints.open, hints.focused, hints.popup), (None, None, None));
}

#[test]
fn missing_sensor_rows_and_groups_do_not_leave_layout_gaps() {
    let mut app = dashboard();
    app.rebuild_resources();
    let dc = Canvas::new();
    let client = RECT {
        right: 460,
        bottom: 560,
        ..RECT::default()
    };
    let mut hints = Hints::default();
    let empty_height = draw(dc.0, client, &app, &mut hints);
    app.snapshot.fans.push(Fan {
        label: "Unavailable fan".into(),
        rpm: None,
    });
    app.snapshot.temperatures.push(Temperature {
        id: "missing".into(),
        label: "Unavailable zone".into(),
        group: Group::Npu,
        celsius: None,
    });
    assert_eq!(draw(dc.0, client, &app, &mut hints), empty_height);
    app.snapshot.fans.push(Fan {
        label: "Stopped fan".into(),
        rpm: Some(0),
    });
    app.snapshot.temperatures.push(Temperature {
        id: "available".into(),
        label: "Available zone".into(),
        group: Group::Cpu,
        celsius: Some(0.0),
    });
    let mixed_height = draw(dc.0, client, &app, &mut hints);
    assert!(mixed_height > empty_height);
    app.snapshot.fans.remove(0);
    app.snapshot.temperatures.remove(0);
    assert_eq!(draw(dc.0, client, &app, &mut hints), mixed_height);
    app.settings.show_unavailable = true;
    let available_height = draw(dc.0, client, &app, &mut hints);
    app.snapshot.fans.push(Fan {
        label: "Unavailable fan".into(),
        rpm: None,
    });
    app.snapshot.temperatures.push(Temperature {
        id: "missing".into(),
        label: "Unavailable zone".into(),
        group: Group::Npu,
        celsius: None,
    });
    assert!(draw(dc.0, client, &app, &mut hints) > available_height);
}

// Positive tests
#[test]
fn display_configuration_changes_refresh_the_dashboard_rows() {
    let mut app = dashboard();
    let inventory = DisplayInventory::available(vec![Display {
        label: "Display 1".into(),
        manufacturer: Some("DEL".into()),
        model: Some("Dell Monitor".into()),
        resolution: Some((2560, 1440)),
        refresh_rate: Some((144, 1)),
        orientation: Some(Orientation::Landscape),
        connection: Some("DisplayPort"),
    }]);

    assert!(app.update_displays(inventory.clone()));
    assert!(
        app.rows
            .borrow()
            .displays
            .iter()
            .any(|row| row.value == "2560 x 1440")
    );
    assert!(!app.update_displays(inventory));
}

struct Canvas(HDC);

impl Canvas {
    fn new() -> Self {
        // SAFETY: null requests a memory DC compatible with the screen.
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        assert!(!dc.is_null(), "could not create dashboard drawing surface");
        Self(dc)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: the memory DC belongs to this fixture.
        unsafe { DeleteDC(self.0) };
    }
}

// Positive tests
#[test]
fn keyboard_reorder_cancel_restores_the_original_section_layout() {
    let mut app = dashboard();
    let original = app.section_layout.clone();
    app.keyboard_reorder = Some(KeyboardReorder {
        original: original.clone(),
        section: SectionId::System,
    });
    assert!(
        app.section_layout
            .move_before(SectionId::System, SectionId::Processor, false)
    );

    assert!(!cancel_reordering(&mut app));

    assert_eq!(app.section_layout, original);
    assert!(app.keyboard_reorder.is_none());
    assert!(app.section_drag.is_none());
}

#[test]
fn resetting_settings_returns_capture_release_after_clearing_drag_state() {
    let window = HiddenWindow::new(dashboard());
    {
        let app = app_from_window(window.0).unwrap();
        app.elevated = Some(!cfg!(feature = "microsoft-store"));
        app.section_drag = Some(SectionId::Displays);
        app.drop_target = Some(DropTarget {
            section: SectionId::System,
            after: false,
        });
    }

    let release_capture = {
        let app = app_from_window(window.0).unwrap();
        apply_settings_with(window.0, app, Settings::default(), true, |_| Ok(()))
    };

    assert!(release_capture);
    {
        let app = app_from_window(window.0).unwrap();
        assert!(app.section_drag.is_none());
        assert!(app.drop_target.is_none());
    }
    release_capture_after_update(release_capture, || {
        window.send(WM_CAPTURECHANGED, 0, 0);
    });
}

// Negative tests
#[test]
fn failed_section_layout_save_rolls_back_the_previewed_order() {
    let mut app = dashboard();
    let original = app.section_layout.clone();
    assert!(
        app.section_layout
            .move_before(SectionId::System, SectionId::Processor, false)
    );

    let result = persist_section_layout_with(&mut app, original.clone(), |_| Err(5));

    assert_eq!(result, Err(5));
    assert_eq!(app.section_layout, original);
}

// Positive tests
#[test]
fn dragging_does_not_add_a_status_row_or_shift_the_dashboard() {
    let mut app = dashboard();
    app.rebuild_resources();
    let dc = Canvas::new();
    let client = RECT {
        right: 1080,
        bottom: 900,
        ..RECT::default()
    };
    let mut hints = Hints::default();
    let original_height = draw(dc.0, client, &app, &mut hints);
    let original_top = hints.sections[0].bounds.top;

    app.section_drag = Some(SectionId::System);
    let dragging_height = draw(dc.0, client, &app, &mut hints);

    assert_eq!(dragging_height, original_height);
    assert_eq!(hints.sections[0].bounds.top, original_top);
}

// Positive tests
#[test]
fn hand_cursor_marks_section_controls_and_active_drags() {
    let mut app = dashboard();
    app.hints.sections = vec![section_hit(SectionId::System, 80)];
    assert!(section_hand_cursor_at(&app, POINT { x: 30, y: 90 }));
    assert!(section_hand_cursor_at(&app, POINT { x: 100, y: 90 }));
    assert!(!section_hand_cursor_at(&app, POINT { x: 170, y: 90 }));

    app.section_drag = Some(SectionId::System);
    assert!(section_hand_cursor_at(&app, POINT { x: 1000, y: 1000 }));
}

// Positive tests
#[test]
fn section_titles_and_controls_align_at_each_dpi() {
    let bounds = Area {
        left: 100,
        top: 200,
        right: 500,
        bottom: 400,
    };
    let header = RECT {
        left: 116,
        top: 208,
        right: 484,
        bottom: 238,
    };

    for dpi in [96, 144] {
        let handle = section_drag_handle(bounds, dpi);
        let copy = section_copy_button(handle, header, dpi);
        let info = section_info_button(copy, header, dpi);
        let title = section_title_area(header, header.left + scale(48, dpi), info.left, dpi);

        assert_eq!(handle.right, bounds.right - scale(10, dpi));
        assert_eq!(copy.right, handle.left - scale(4, dpi));
        assert_eq!(copy.left, copy.right - scale(30, dpi));
        assert_eq!(info.right, copy.left - scale(4, dpi));
        assert_eq!(title.top, header.top + scale(3, dpi));
        assert_eq!(title.bottom, header.bottom + scale(3, dpi));
    }
}

// Positive tests
#[test]
fn keyboard_reordering_commits_the_selected_section_position() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.hints.sections = vec![
        section_hit(SectionId::System, 80),
        section_hit(SectionId::Displays, 140),
    ];

    window.send(WM_KEYDOWN, VK_F6.into(), 0);
    window.send(WM_KEYDOWN, VK_DOWN.into(), 0);
    window.send(WM_KEYDOWN, VK_RETURN.into(), 0);

    let app = app_from_window(window.0).unwrap();
    assert!(app.keyboard_reorder.is_none());
    assert_eq!(app.section_layout.position(SectionId::System), Some(1));
    assert_eq!(app.section_layout.position(SectionId::Displays), Some(0));
}

#[test]
fn dragging_a_section_above_another_commits_the_new_order() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.hints.sections = vec![
        section_hit(SectionId::System, 80),
        section_hit(SectionId::Displays, 140),
    ];
    let before = app.section_layout.clone();

    window.send(WM_LBUTTONDOWN, 0, 30 | (150 << 16));
    window.send(WM_MOUSEMOVE, 0, 30 | (90 << 16));
    window.send(WM_LBUTTONUP, 0, 30 | (90 << 16));

    let app = app_from_window(window.0).unwrap();
    assert!(app.section_drag.is_none());
    assert_ne!(app.section_layout, before);
    assert_eq!(app.section_layout.position(SectionId::Displays), Some(0));
}

// Capture release may dispatch another message and destroy the owner before it returns.
#[test]
fn drag_completion_allows_reentry_and_destruction_during_capture_release() {
    let window = HiddenWindow::new(dashboard());
    {
        let app = app_from_window(window.0).unwrap();
        app.section_drag = Some(SectionId::Displays);
        app.drop_target = Some(DropTarget {
            section: SectionId::System,
            after: false,
        });
    }

    finish_section_drag(window.0, || {
        window.send(WM_CAPTURECHANGED, 0, 0);
        {
            let app = app_from_window(window.0).unwrap();
            assert!(app.section_drag.is_none());
            assert!(app.drop_target.is_none());
            assert_eq!(app.section_layout.position(SectionId::Displays), Some(0));
        }
        // SAFETY: this fixture owns the live window on its creating thread.
        assert_ne!(unsafe { DestroyWindow(window.0) }, 0);
    });

    assert!(!is_window(window.0));
}

#[test]
fn drag_cancellation_clears_state_before_releasing_capture() {
    let window = HiddenWindow::new(dashboard());
    {
        let app = app_from_window(window.0).unwrap();
        app.section_drag = Some(SectionId::Displays);
        app.drop_target = Some(DropTarget {
            section: SectionId::System,
            after: false,
        });
    }

    let release_capture = {
        let app = app_from_window(window.0).unwrap();
        cancel_reordering(app)
    };
    assert!(release_capture);
    release_capture_after_update(release_capture, || {
        window.send(WM_CAPTURECHANGED, 0, 0);
        {
            let app = app_from_window(window.0).unwrap();
            assert!(app.section_drag.is_none());
            assert!(app.drop_target.is_none());
        }
        // SAFETY: this fixture owns the live window on its creating thread.
        assert_ne!(unsafe { DestroyWindow(window.0) }, 0);
    });

    assert!(!is_window(window.0));
}

#[test]
fn clicking_section_headers_toggles_their_states_independently() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.hints.sections = vec![
        section_hit(SectionId::System, 80),
        section_hit(SectionId::Displays, 140),
    ];

    window.send(WM_LBUTTONDOWN, 0, 80 | (90 << 16));
    window.send(WM_LBUTTONUP, 0, 80 | (90 << 16));
    window.send(WM_LBUTTONDOWN, 0, 80 | (150 << 16));
    window.send(WM_LBUTTONUP, 0, 80 | (150 << 16));

    let app = app_from_window(window.0).unwrap();
    assert!(app.section_layout.is_collapsed(SectionId::System));
    assert!(app.section_layout.is_collapsed(SectionId::Displays));
    assert!(!app.section_layout.is_collapsed(SectionId::Power));
}

// Negative tests
#[test]
fn drag_completion_without_an_active_drag_does_not_release_capture() {
    let window = HiddenWindow::new(dashboard());
    finish_section_drag(window.0, || panic!("no drag owns capture"));
    assert!(is_window(window.0));
}

#[test]
fn clipboard_copy_tolerates_owner_destruction_during_write() {
    let window = HiddenWindow::new(dashboard());
    copy_section_to_clipboard_with(window.0, SectionId::System, |_| {
        // SAFETY: this fixture owns the live window on its creating thread.
        assert_ne!(unsafe { DestroyWindow(window.0) }, 0);
        Ok(())
    });
    assert!(!is_window(window.0));
}

#[test]
fn cancelled_drag_outside_sections_keeps_the_saved_order() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.hints.sections = vec![
        section_hit(SectionId::System, 80),
        section_hit(SectionId::Displays, 140),
    ];
    let before = app.section_layout.clone();

    window.send(WM_LBUTTONDOWN, 0, 30 | (150 << 16));
    window.send(WM_MOUSEMOVE, 0, 300 | (300 << 16));
    window.send(WM_LBUTTONUP, 0, 300 | (300 << 16));

    let app = app_from_window(window.0).unwrap();
    assert!(app.section_drag.is_none());
    assert_eq!(app.section_layout, before);
}

#[test]
#[ignore = "manual synthetic repaint timing"]
fn measure_synthetic_dashboard_repaints() {
    let mut app = dashboard();
    app.info.device.placeholder = true;
    app.info.hardware.board.model = Some("Fixture board".into());
    app.info.gpus.push("Fixture display adapter".into());
    app.info.npus.push("Fixture compute adapter".into());
    app.rows = RefCell::new(fixture_rows(&app.info, &app.snapshot, app.settings.unit));
    app.rebuild_resources();
    let dc = Canvas::new();
    let client = RECT {
        right: 1080,
        bottom: 560,
        ..RECT::default()
    };
    let mut hints = Hints::default();
    let start = Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(draw(dc.0, client, &app, &mut hints));
    }
    eprintln!("1000 synthetic draws: {:?}", start.elapsed());
}

// Positive: synthetic readings use the same drawing and measurement paths as the window.
#[test]
fn dashboard_keeps_content_height_and_live_range_when_scrolled() {
    let mut app = dashboard();
    app.settings.show_unavailable = true;
    app.dark = true;
    app.info.device.placeholder = true;
    app.info.hardware.board.model = Some("Fixture board".into());
    app.info.gpus.push("Fixture display adapter".into());
    app.info.npus.push("Fixture compute adapter".into());
    app.process = Some(ProcessUsage {
        cpu_tenths: Some(24),
        cpu_unavailable: false,
        private_tenth_mb: 21,
        total_tenth_mb: 56,
    });
    app.snapshot = Snapshot {
        temperatures: [
            (Group::Cpu, Some(44.0)),
            (Group::Gpu, Some(72.0)),
            (Group::System, Some(94.0)),
            (Group::Npu, None),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (group, celsius))| Temperature {
            id: format!("fixture-{i}"),
            label: format!("Zone {i}"),
            celsius,
            group,
        })
        .collect(),
        fans: vec![
            Fan {
                label: "Fan 1".into(),
                rpm: Some(1700),
            },
            Fan {
                label: "Fan 2".into(),
                rpm: None,
            },
        ],
        fan_note: Some("Fixture fan note."),
        memory: Some(MemoryUse {
            used_mb: 1024,
            total_mb: 8192,
        }),
        cpu_mhz: Some(2400),
        warnings: vec!["Some fixture readings are unavailable.".into()],
        ..Snapshot::default()
    };
    app.rows = RefCell::new(fixture_rows(&app.info, &app.snapshot, app.settings.unit));
    app.rebuild_resources();
    app.bar_hot = Some(BarMenu::Settings);
    let dc = Canvas::new();
    for width in [380, 1080] {
        let client = RECT {
            right: width,
            bottom: 560,
            ..RECT::default()
        };
        let mut hints = Hints::default();
        hints.open = Some(HintTarget::Information(Card::Power));
        let height = draw(dc.0, client, &app, &mut hints);
        assert_eq!(height, measure_content(&app, width));
        let span = app.live_span.get();
        assert!(span.0 < span.1 && span.1 <= height);
        assert!(
            hints
                .buttons
                .iter()
                .any(|hint| hint.target == HintTarget::Information(Card::App))
        );
        let power_hint = hints
            .buttons
            .iter()
            .find(|hint| hint.target == HintTarget::Information(Card::Power))
            .unwrap();
        assert!(power_hint.text.contains("Smart Charging"));
        assert!(
            power_hint
                .text
                .contains("whether it affects the reported capacity is unknown")
        );
        assert!(hints.popup.is_some());
        let before = hints
            .buttons
            .iter()
            .find(|hint| hint.target == HintTarget::Information(Card::Fans))
            .unwrap()
            .button;
        app.scroll = 120;
        assert_eq!(draw(dc.0, client, &app, &mut hints), height);
        assert_eq!(app.live_span.get(), span);
        let after = hints
            .buttons
            .iter()
            .find(|hint| hint.target == HintTarget::Information(Card::Fans))
            .unwrap()
            .button;
        assert_eq!(before.top - after.top, app.scroll);
        app.scroll = 0;
    }
}

// Negative: unavailable readings still render; an offscreen hint is dismissed.
#[test]
fn dashboard_dismisses_unavailable_hints_without_losing_content() {
    let mut app = dashboard();
    app.settings.show_unavailable = true;
    let dc = Canvas::new();
    let client = RECT {
        right: 460,
        bottom: 320,
        ..RECT::default()
    };
    let mut hints = Hints::default();
    assert_eq!(draw(dc.0, client, &app, &mut hints), 0);
    app.rebuild_resources();
    hints.focused = Some(HintTarget::Information(Card::App));
    hints.open = Some(HintTarget::Information(Card::App));
    let height = draw(dc.0, client, &app, &mut hints);
    assert!(height > client.bottom);
    assert_eq!((hints.open, hints.focused, hints.popup), (None, None, None));
    assert!(
        hints
            .buttons
            .iter()
            .all(|hint| hint.target != HintTarget::Information(Card::App))
    );
}

// Positive and negative: monitor selection restores a synthetic placement
// within the work area, but ignores malformed saved dimensions.
#[test]
fn startup_fits_saved_bounds_to_a_monitor_and_ignores_invalid_bounds() {
    let mut app = dashboard();
    app.rebuild_resources();
    let default = initial_placement(&app);
    let work = monitor_work_areas().expect("Windows work areas");
    let area = work[0];
    let saved = SavedPlacement {
        bounds: Bounds {
            x: area.left,
            y: area.top,
            width: 480,
            height: 360,
        },
        dpi: 96,
    };
    app.saved_placement = Some(saved);
    let (x, y, width, height, content) = initial_placement(&app);
    let selected = placement::nearest_work_area(saved.bounds, &work).unwrap();
    assert!(x >= selected.left && y >= selected.top);
    assert!(x + width <= selected.right && y + height <= selected.bottom);
    assert!(width > 0 && height > 0 && content > 0);
    app.saved_placement.as_mut().unwrap().bounds.width = 0;
    assert_eq!(initial_placement(&app), default);
}

struct HiddenWindow(HWND);

// Apply fixture settings without touching the registry or starting a handoff.
#[test]
fn open_settings_menu_reflects_applied_choices_and_reset() {
    let window = HiddenWindow::new(dashboard());
    toggle_menu_with(window.0, BarMenu::Settings, true, menu_window::open_hidden);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    let app = app_from_window(window.0).unwrap();
    app.elevated = Some(!cfg!(feature = "microsoft-store"));
    let changed = Settings {
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Dark,
        ..app.settings
    };
    apply_settings_with(window.0, app, changed, false, |_| Ok(()));
    refresh_settings_menu(window.0);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, popup);
    assert_eq!(
        menu_window::test_entries(popup),
        menu::settings_entries(&changed)
    );

    let app = app_from_window(window.0).unwrap();
    apply_settings_with(window.0, app, Settings::default(), true, |_| Ok(()));
    refresh_settings_menu(window.0);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, popup);
    assert_eq!(
        menu_window::test_entries(popup),
        menu::settings_entries(&Settings::default())
    );
}

// An already-active choice exercises the real command route without writing
// the user's registry or launching a privilege handoff.
#[test]
fn settings_command_refreshes_the_open_popup() {
    let mut app = dashboard();
    app.elevated = Some(!cfg!(feature = "microsoft-store"));
    let window = HiddenWindow::new(app);
    toggle_menu_with(window.0, BarMenu::Settings, true, menu_window::open_hidden);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    let mut entries = menu::settings_entries(&Settings::default());
    let id = entries.iter().find_map(|entry| entry.id()).unwrap();
    entries.retain(|entry| entry.id() != Some(id));
    let app = app_from_window(window.0).unwrap();
    assert!(menu_window::update(
        popup,
        (10, 36),
        entries,
        BarMenu::Settings.popup_width(),
        menu_colors(app.palette()),
    ));
    window.send(WM_COMMAND, id as WPARAM, 0);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, popup);
    assert_eq!(
        menu_window::test_entries(popup),
        menu::settings_entries(&Settings::default())
    );
}

#[test]
fn tracking_command_updates_the_popup_and_reset_clears_session_history() {
    let window = HiddenWindow::new(dashboard());
    toggle_menu_with(window.0, BarMenu::Settings, true, menu_window::open_hidden);
    window.send(WM_COMMAND, menu::ID_TRACK_EXTREMA as WPARAM, 0);

    let app = app_from_window(window.0).unwrap();
    assert!(app.temperature_tracking.enabled());
    assert_eq!(
        menu_window::test_entries(app.menu_popup),
        menu::settings_entries_with_tracking(&app.settings, true)
    );
    app.temperature_tracking
        .observe(&reading_sample(4200).snapshot);
    assert!(
        app.temperature_tracking
            .temperature_range("fixture", "Fixture zone")
            .is_some()
    );

    app.handoff_pending = true;
    window.send(WM_COMMAND, menu::ID_TRACK_EXTREMA as WPARAM, 0);
    assert!(app.temperature_tracking.enabled());
    app.handoff_pending = false;
    app.elevated = Some(!cfg!(feature = "microsoft-store"));
    apply_settings_with(window.0, app, Settings::default(), true, |_| Ok(()));
    assert!(!app.temperature_tracking.enabled());
    assert_eq!(
        app.temperature_tracking
            .temperature_range("fixture", "Fixture zone"),
        None
    );
}

#[test]
fn fan_extrema_are_formatted_with_the_existing_rpm_units() {
    let numbers = hardware_info::number_format::NumberFormat::invariant();
    assert_eq!(
        format_fan_range(
            Extrema {
                low: 800,
                high: 2400
            },
            &numbers
        ),
        "Low: 800 RPM / High: 2400 RPM"
    );
}

#[test]
fn newly_enabled_tracking_redraws_when_a_sample_matches_the_current_snapshot() {
    let mut app = dashboard();
    let sample = reading_sample(4200);
    app.accept_sample(sample, |_| false);
    app.temperature_tracking.set_enabled(true);

    assert!(app.accept_sample(reading_sample(4200), |_| false));
}

// Exercise delivery without starting a network request. A completed check
// updates only the About popup, including failure and newer-release states.
#[test]
fn release_results_refresh_only_an_open_about_menu() {
    let window = HiddenWindow::new(dashboard());
    app_from_window(window.0).unwrap().settings.release_check = ReleaseCheckMode::Release;
    toggle_menu_with(window.0, BarMenu::About, true, menu_window::open_hidden);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    for status in [
        release_check::ReleaseStatus::Failed("Unavailable".into()),
        release_check::ReleaseStatus::Newer {
            tag: "v2.0.0".into(),
            published_at: None,
        },
    ] {
        let app = app_from_window(window.0).unwrap();
        *app.release_status.lock().unwrap() = status.clone();
        app.release_check_pending = true;
        window.send(WM_RELEASE_RESULT, 0, 0);
        let app = app_from_window(window.0).unwrap();
        assert!(!app.release_check_pending);
        assert_eq!(app.menu_popup, popup);
        assert_eq!(
            menu_window::test_entries(popup),
            menu::about_entries_with_status(&status, None, ReleaseCheckMode::Release)
        );
    }
    toggle_menu_with(window.0, BarMenu::Settings, true, menu_window::open_hidden);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    let entries = menu_window::test_entries(popup);
    window.send(WM_RELEASE_RESULT, 0, 0);
    assert_eq!(menu_window::test_entries(popup), entries);
}

// Positive: the release link remains inside the fixed footer at each DPI and
// can be reached and activated without issuing a release check.
#[test]
fn footer_release_link_stays_pinned_and_is_keyboard_accessible() {
    let mut app = dashboard();
    app.settings.release_check = ReleaseCheckMode::Release;
    *app.release_status.lock().unwrap() = release_check::ReleaseStatus::Newer {
        tag: "v1.2.0".into(),
        published_at: None,
    };

    for (dpi, height) in [(96, 360), (144, 540), (192, 720)] {
        app.dpi = dpi;
        let client = RECT {
            right: 380 * dpi as i32 / 96,
            bottom: height,
            ..RECT::default()
        };
        let footer = footer_bounds(client, dpi);
        let link = footer_link_area(&app, client).unwrap();
        assert_eq!(footer.bottom, client.bottom);
        assert_eq!(footer.top, client.bottom - scale(FOOTER_HEIGHT, dpi));
        assert_eq!(footer.bottom - footer.top, scale(FOOTER_HEIGHT, dpi));
        assert_eq!(link.top, footer.top + scale(FOOTER_TOP_GAP + 3, dpi));
        assert!(link.top >= footer.top && link.bottom <= footer.bottom);
    }

    app.dpi = 96;
    app.hints.buttons.clear();
    let window = HiddenWindow::new(app);
    window.send(WM_KEYDOWN, VK_TAB as WPARAM, 0);
    assert!(app_from_window(window.0).unwrap().footer_link_focused);
    window.send(WM_KEYDOWN, VK_RETURN as WPARAM, 0);
    let command = window.take_message(WM_COMMAND).unwrap();
    assert_eq!(command.wParam, menu::ID_OPEN_RELEASE as WPARAM);
    assert!(!app_from_window(window.0).unwrap().release_check_pending);

    let client = window_client_rect(window.0);
    let link = footer_link_area(app_from_window(window.0).unwrap(), client).unwrap();
    let x = (link.left + link.right) / 2;
    let y = (link.top + link.bottom) / 2;
    let point = (((y as u16 as u32) << 16) | x as u16 as u32) as LPARAM;
    window.send(WM_LBUTTONDOWN, 0, point);
    let command = window.take_message(WM_COMMAND).unwrap();
    assert_eq!(command.wParam, menu::ID_OPEN_RELEASE as WPARAM);
}

// Positive: compact status labels fit on one line at the minimum client width.
#[test]
fn footer_status_fits_the_minimum_supported_width() {
    let mut app = dashboard();
    app.settings.release_check = ReleaseCheckMode::Release;
    app.process = Some(ProcessUsage {
        cpu_tenths: Some(24),
        cpu_unavailable: false,
        private_tenth_mb: 21,
        total_tenth_mb: 56,
    });
    *app.release_status.lock().unwrap() = release_check::ReleaseStatus::Newer {
        tag: "v1.2.0".into(),
        published_at: None,
    };
    let dc = Canvas::new();
    let painter = Painter {
        dc: dc.0,
        visible_height: 400,
    };
    for dpi in [96, 144, 192] {
        app.dpi = dpi;
        app.rebuild_resources();
        let status = current_footer_status(&app);
        let font = app.resources.as_ref().unwrap().footer;
        let parts = [
            format!("{} | ", status.version),
            status.update.unwrap(),
            format!(" | {} | {}", status.privilege, status.usage),
        ];
        let dimensions: Vec<_> = parts
            .iter()
            .map(|part| painter.line_size(font, part))
            .collect();
        let width: i32 = dimensions.iter().map(|size| size.right).sum();
        let area = footer_line_area(
            RECT {
                right: scale(MIN_WIDTH, dpi),
                bottom: scale(FOOTER_HEIGHT, dpi),
                ..RECT::default()
            },
            dpi,
        );
        assert!(
            width <= area.right - area.left,
            "footer line needs {width}px at {dpi} DPI"
        );
        assert!(
            dimensions
                .iter()
                .all(|size| size.bottom <= area.bottom - area.top),
            "footer line is too tall at {dpi} DPI"
        );
    }
}

// Negative: only a validated newer-release state makes a footer row interactive.
#[test]
fn footer_release_row_is_not_a_link_for_other_check_states() {
    let app = dashboard();
    let client = RECT {
        right: 500,
        bottom: 360,
        ..RECT::default()
    };
    for status in [
        release_check::ReleaseStatus::NeverChecked,
        release_check::ReleaseStatus::Checking,
        release_check::ReleaseStatus::UpToDate,
        release_check::ReleaseStatus::Failed("offline".into()),
    ] {
        *app.release_status.lock().unwrap() = status;
        assert_eq!(footer_link_area(&app, client), None);
    }
}

impl HiddenWindow {
    fn new(app: App) -> Self {
        let name = wide(std::thread::current().name().expect("named test thread"));
        // SAFETY: no module name requests the handle of the current executable.
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..WNDCLASSEXW::default()
        };
        // SAFETY: initialized class and terminated class name outlive registration.
        assert_ne!(unsafe { RegisterClassExW(&class) }, 0);
        let hwnd = create_dashboard(&name, &wide(""), instance, Box::new(app));
        assert!(!hwnd.is_null(), "could not create hidden dashboard");
        let window = Self(hwnd);
        assert_ne!(
            // SAFETY: resize only this hidden window on its creating thread.
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    500,
                    360,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            },
            0
        );
        window
    }

    fn send(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: the fixture owns the live window on this thread; callers
        // provide scalar message arguments for the handled paths.
        unsafe { SendMessageW(self.0, message, wparam, lparam) }
    }

    fn take_message(&self, message: u32) -> Option<MSG> {
        let mut received = MSG::default();
        // SAFETY: filter only messages sent to this fixture's live window.
        let found = unsafe { PeekMessageW(&mut received, self.0, message, message, PM_REMOVE) };
        (found != 0).then_some(received)
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        if is_window(self.0) {
            // SAFETY: the fixture owns this window and is on its creating thread.
            unsafe { DestroyWindow(self.0) };
        }
    }
}

// Positive and negative: exercise native input and sampling messages without
// the bootstrap, sampler, settings writes, foreground window, or tray icon.
#[test]
fn scrollbar_stays_between_full_width_bars_as_content_changes() {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetScrollInfo;

    let window = HiddenWindow::new(dashboard());
    let client_before = window_client_rect(window.0);
    let scrollbar = app_from_window(window.0).unwrap().scrollbar_window;
    assert!(!scrollbar.is_null());
    let dpi = app_from_window(window.0).unwrap().dpi;
    let mut bounds = window_rect(scrollbar).unwrap();
    let mut top_left = POINT {
        x: bounds.left,
        y: bounds.top,
    };
    let mut bottom_right = POINT {
        x: bounds.right,
        y: bounds.bottom,
    };
    // SAFETY: both points are writable and the parent window belongs to this fixture.
    unsafe {
        ScreenToClient(window.0, &mut top_left);
        ScreenToClient(window.0, &mut bottom_right);
    }
    bounds = RECT {
        left: top_left.x,
        top: top_left.y,
        right: bottom_right.x,
        bottom: bottom_right.y,
    };
    assert_eq!(bounds.right, client_before.right);
    assert_eq!(bounds.left, content_width(client_before.right, dpi));
    assert_eq!(bounds.top, scale(menu::BAR_HEIGHT, dpi));
    assert_eq!(bounds.bottom, footer_bounds(client_before, dpi).top);
    assert_eq!(footer_bounds(client_before, dpi).right, client_before.right);

    for (height, enabled) in [(0, false), (1300, true), (0, false)] {
        let app = app_from_window(window.0).unwrap();
        app.content_height = height;
        clamp_scroll(window.0, app);
        sync_scrollbar(window.0);
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE,
            ..SCROLLINFO::default()
        };
        // SAFETY: this fixture owns the control and `info` is writable.
        assert_ne!(unsafe { GetScrollInfo(scrollbar, SB_CTL, &mut info) }, 0);
        assert_eq!(info.nMax - info.nMin + 1 > info.nPage as i32, enabled);
        let client = window_client_rect(window.0);
        assert_eq!(client.right, client_before.right);
        assert_eq!(content_width(client.right, dpi), bounds.left);
    }
}

#[test]
fn hidden_dashboard_scrolls_pauses_and_accepts_samples() {
    let app = dashboard();
    let shared = Arc::clone(&app.shared);
    let window = HiddenWindow::new(app);
    let app = app_from_window(window.0).unwrap();
    app.content_height = 1300;
    app.live_span.set((400, 550));
    assert!(!live_cards_visible(window.0, app));

    window.send(WM_KEYDOWN, VK_DOWN.into(), 0);
    let after_line = app_from_window(window.0).unwrap().scroll;
    assert!(after_line > 0);
    window.send(WM_VSCROLL, SB_PAGEDOWN as usize, 0);
    assert!(app_from_window(window.0).unwrap().scroll > after_line);
    window.send(WM_VSCROLL, SB_PAGEUP as usize, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, after_line);
    window.send(WM_KEYDOWN, VK_END.into(), 0);
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.scroll, app.scroll_limit(client_height(window.0)));
    window.send(WM_KEYDOWN, VK_HOME.into(), 0);
    window.send(WM_KEYDOWN, VK_UP.into(), 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, 0);
    window.send(WM_VSCROLL, SB_THUMBTRACK as usize | (160 << 16), 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, 160);
    window.send(WM_MOUSEWHEEL, 120 << 16, 0);
    assert!(app_from_window(window.0).unwrap().scroll < 160);
    window.send(WM_VSCROLL, SB_TOP as usize, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, 0);

    let app = app_from_window(window.0).unwrap();
    app.hints.buttons.push(Hint {
        target: HintTarget::Information(Card::Fans),
        button: Area {
            left: 20,
            top: 100,
            right: 40,
            bottom: 120,
        },
        text: "Fixture fan hint.",
    });
    window.send(WM_KEYDOWN, VK_TAB.into(), 0);
    assert_eq!(
        app_from_window(window.0).unwrap().hints.focused,
        Some(HintTarget::Information(Card::Fans))
    );
    window.send(WM_KEYDOWN, VK_SPACE.into(), 0);
    assert_eq!(
        app_from_window(window.0).unwrap().hints.open,
        Some(HintTarget::Information(Card::Fans))
    );
    window.send(WM_KEYDOWN, VK_ESCAPE.into(), 0);
    assert_eq!(app_from_window(window.0).unwrap().hints.open, None);
    window.send(WM_MOUSEMOVE, 0, 30 | (110 << 16));
    assert_eq!(
        app_from_window(window.0).unwrap().hints.open,
        Some(HintTarget::Information(Card::Fans))
    );
    window.send(WM_MOUSELEAVE, 0, 0);
    assert_eq!(app_from_window(window.0).unwrap().hints.open, None);
    window.send(WM_PAINT, 0, 0);
    assert!(app_from_window(window.0).unwrap().content_height > 0);

    window.send(WM_SIZE, SIZE_MINIMIZED as usize, 0);
    assert!(shared.paused.load(Ordering::Relaxed));
    window.send(WM_SIZE, 0, 0);
    assert!(!shared.paused.load(Ordering::Relaxed));
    let mut snapshot = Snapshot {
        warnings: vec!["Fixture warning".into()],
        ..Snapshot::default()
    };
    for cpu_mhz in [None, Some(2400)] {
        snapshot.cpu_mhz = cpu_mhz;
        *shared.latest.lock().unwrap() = Some(Sample {
            snapshot: snapshot.clone(),
            storage: StorageSnapshot::default(),
            dxcore: dxcore::Snapshot::default(),
            process: None,
        });
        window.send(WM_APP_SAMPLE, 0, 0);
        assert_eq!(app_from_window(window.0).unwrap().snapshot, snapshot);
    }
    window.send(WM_APP_SAMPLE, 0, 0);
    assert_eq!(app_from_window(window.0).unwrap().snapshot, snapshot);

    window.send(WM_EXITSIZEMOVE, 0, 0);
    assert_eq!(window.send(WM_RECOVER_TRAY, 0, 0), 0);
    drop(window);
    assert!(shared.stop.load(Ordering::Relaxed));
}

#[test]
fn native_scroll_commands_clamp_and_ignore_end_scroll() {
    use windows_sys::Win32::UI::WindowsAndMessaging::SB_ENDSCROLL;

    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.content_height = 1300;
    let limit = app.scroll_limit(client_height(window.0));
    let line = scale(48, app.dpi);
    assert!(limit > line);
    window.send(WM_VSCROLL, SB_BOTTOM as usize, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, limit);
    window.send(WM_VSCROLL, SB_LINEDOWN as usize, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, limit);
    window.send(WM_VSCROLL, SB_LINEUP as usize, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, limit - line);
    window.send(WM_VSCROLL, SB_ENDSCROLL as usize, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, limit - line);
    window.send(WM_VSCROLL, SB_THUMBPOSITION as usize | (150 << 16), 0);
    window.send(WM_KEYDOWN, VK_NEXT.into(), 0);
    assert!(app_from_window(window.0).unwrap().scroll > 150);
    window.send(WM_KEYDOWN, VK_PRIOR.into(), 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, 150);
}

#[test]
fn minimize_posts_a_tray_hide_only_in_tray_mode_and_skips_a_restored_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::SIZE_RESTORED;

    let window = HiddenWindow::new(dashboard());
    app_from_window(window.0).unwrap().settings.minimize_to = MinimizeTo::Taskbar;
    window.send(WM_SIZE, SIZE_MINIMIZED as usize, 0);
    assert!(window.take_message(WM_HIDE_TO_TRAY).is_none());

    app_from_window(window.0).unwrap().settings.minimize_to = MinimizeTo::SystemTray;
    window.send(WM_SIZE, SIZE_MINIMIZED as usize, 0);
    let hide = window.take_message(WM_HIDE_TO_TRAY).unwrap();
    window.send(WM_SIZE, SIZE_RESTORED as usize, 0);
    window.send(hide.message, hide.wParam, hide.lParam);
    let app = app_from_window(window.0).unwrap();
    assert!(!app.shared.paused.load(Ordering::Relaxed));
    assert!(
        app.tray_icon.is_null(),
        "a late hide cannot create a tray icon"
    );
}

#[test]
fn tray_registration_reuses_one_icon_and_cleans_up_after_failure_or_mode_change() {
    let window = HiddenWindow::new(dashboard());
    let hwnd = window.0;
    let add_calls = Cell::new(0);
    let remove_calls = Cell::new(0);
    let add = |owner, icon: HICON| {
        assert_eq!(owner, hwnd);
        assert!(!icon.is_null());
        add_calls.set(add_calls.get() + 1);
    };
    let remove = |owner| {
        assert_eq!(owner, hwnd);
        remove_calls.set(remove_calls.get() + 1);
    };

    assert!(!ensure_tray_icon_with(
        hwnd,
        &|_, _| panic!("taskbar mode must not register a tray icon"),
        &remove,
    ));
    app_from_window(hwnd).unwrap().settings.minimize_to = MinimizeTo::SystemTray;
    assert!(!ensure_tray_icon_with(
        hwnd,
        &|owner, icon| {
            add(owner, icon);
            false
        },
        &remove,
    ));
    assert!(app_from_window(hwnd).unwrap().tray_icon.is_null());
    assert_eq!(remove_calls.get(), 0);

    assert!(ensure_tray_icon_with(
        hwnd,
        &|owner, icon| {
            add(owner, icon);
            true
        },
        &remove,
    ));
    assert!(!app_from_window(hwnd).unwrap().tray_icon.is_null());
    assert!(ensure_tray_icon_with(
        hwnd,
        &|_, _| panic!("an existing icon must be reused"),
        &remove,
    ));
    drop_tray_icon_with(hwnd, &remove);
    drop_tray_icon_with(hwnd, &remove);
    assert!(app_from_window(hwnd).unwrap().tray_icon.is_null());
    assert_eq!((add_calls.get(), remove_calls.get()), (2, 1));

    assert!(!ensure_tray_icon_with(
        hwnd,
        &|owner, icon| {
            add(owner, icon);
            // Explorer's calls can dispatch a setting change before returning.
            app_from_window(owner).unwrap().settings.minimize_to = MinimizeTo::Taskbar;
            true
        },
        &remove,
    ));
    assert!(app_from_window(hwnd).unwrap().tray_icon.is_null());
    assert_eq!((add_calls.get(), remove_calls.get()), (3, 2));
}

#[test]
fn tray_removal_can_reenter_after_clearing_the_app_icon() {
    let window = HiddenWindow::new(dashboard());
    let icon = app_icon(16);
    assert!(!icon.is_null());
    app_from_window(window.0).unwrap().tray_icon = icon;

    drop_tray_icon_with(window.0, &|owner| {
        assert!(app_from_window(owner).unwrap().tray_icon.is_null());
        // SAFETY: this fixture owns the live window on its creating thread.
        assert_ne!(unsafe { DestroyWindow(owner) }, 0);
    });

    assert!(!is_window(window.0));
}

#[test]
fn native_popup_toggles_replaces_and_owns_dashboard_key_input() {
    let window = HiddenWindow::new(dashboard());
    let open = menu_window::open_hidden;
    let scroll = app_from_window(window.0).unwrap().scroll;

    toggle_menu_with(window.0, BarMenu::Settings, false, open);
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.open_menu, Some(BarMenu::Settings));
    let settings_popup = app.menu_popup;
    assert!(!settings_popup.is_null());
    toggle_menu_with(window.0, BarMenu::Settings, false, |_, _, _, _, _, _, _| {
        panic!("toggling the open menu must not create another window")
    });
    assert!(!is_window(settings_popup));
    assert_eq!(app_from_window(window.0).unwrap().open_menu, None);
    assert!(window.take_message(WM_MENU_CLOSED).is_some());

    toggle_menu_with(window.0, BarMenu::Settings, true, open);
    let old_popup = app_from_window(window.0).unwrap().menu_popup;
    toggle_menu_with(window.0, BarMenu::About, true, open);
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.open_menu, Some(BarMenu::About));
    let about_popup = app.menu_popup;
    assert_ne!(old_popup, about_popup);
    assert!(!is_window(old_popup));
    let closed = window.take_message(WM_MENU_CLOSED).unwrap();
    window.send(closed.message, closed.wParam, closed.lParam);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, about_popup);

    window.send(WM_KEYDOWN, VK_DOWN.into(), 0);
    window.send(WM_KEYDOWN, VK_TAB.into(), 0);
    window.send(WM_MOUSEWHEEL, 120 << 16, 0);
    assert_eq!(app_from_window(window.0).unwrap().scroll, scroll);
    window.send(WM_KEYDOWN, VK_ESCAPE.into(), 0);
    assert!(window.take_message(WM_COMMAND).is_none());
    let closed = window.take_message(WM_MENU_CLOSED).unwrap();
    window.send(closed.message, closed.wParam, closed.lParam);
    assert!(app_from_window(window.0).unwrap().menu_popup.is_null());

    toggle_menu_with(window.0, BarMenu::About, false, |_, _, _, _, _, _, _| {
        null_mut()
    });
    assert_eq!(app_from_window(window.0).unwrap().open_menu, None);
}

// Positive tests
#[test]
fn menu_headers_highlight_on_hover_and_open_when_clicked() {
    let window = HiddenWindow::new(dashboard());
    for menu in BarMenu::ALL {
        let item = menu::bar_item(menu, |value| value);
        menu_bar_mouse_move(window.0, item.left + 1, item.top + 1);
        let app = app_from_window(window.0).unwrap();
        assert_eq!(app.bar_hot, Some(menu));
        assert!(app.menu_popup.is_null());

        toggle_menu_with(window.0, menu, false, menu_window::open_hidden);
        let app = app_from_window(window.0).unwrap();
        assert_eq!(app.open_menu, Some(menu));
        assert!(is_window(app.menu_popup));
        toggle_menu_with(window.0, menu, false, menu_window::open_hidden);
        assert!(app_from_window(window.0).unwrap().menu_popup.is_null());
    }
}

// Negative tests
#[test]
fn hovering_after_menu_dismissal_only_highlights_headers() {
    let window = HiddenWindow::new(dashboard());
    let open = menu_window::open_hidden;
    for menu in BarMenu::ALL {
        toggle_menu_with(window.0, menu, false, open);
        toggle_menu_with(window.0, menu, false, open);
        menu_bar_mouse_move(window.0, 0, 100);
        let item = menu::bar_item(menu, |value| value);
        menu_bar_mouse_move(window.0, item.left + 1, item.top + 1);
        let app = app_from_window(window.0).unwrap();
        assert_eq!(app.bar_hot, Some(menu));
        assert!(app.menu_popup.is_null());
    }
}

// Negative tests: neither header opens a menu on its initial hover, and an
// existing popup is not replaced by an owner mouse move.
#[test]
fn hovering_either_header_initially_or_over_an_open_menu_does_not_open_it() {
    let window = HiddenWindow::new(dashboard());
    let open = menu_window::open_hidden;
    for menu in BarMenu::ALL {
        let item = menu::bar_item(menu, |value| value);
        menu_bar_mouse_move(window.0, item.left + 1, item.top + 1);
        assert!(app_from_window(window.0).unwrap().menu_popup.is_null());
    }

    toggle_menu_with(window.0, BarMenu::About, false, open);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    let settings = menu::bar_item(BarMenu::Settings, |value| value);
    menu_bar_mouse_move(window.0, settings.left + 1, settings.top + 1);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, popup);
}

// Positive tests
#[test]
fn captured_pointer_switches_menus_and_keyboard_switches_back() {
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;

    let window = HiddenWindow::new(dashboard());
    toggle_menu_with(window.0, BarMenu::Settings, false, menu_window::open_hidden);
    let first = app_from_window(window.0).unwrap().menu_popup;
    let move_to = |popup: HWND, x: i32, y: i32| {
        let mut point = POINT { x, y };
        // SAFETY: both fixtures are live windows and point is writable.
        unsafe {
            assert_ne!(ClientToScreen(window.0, &mut point), 0);
            assert_ne!(ScreenToClient(popup, &mut point), 0);
            let position = ((point.y as u16 as LPARAM) << 16) | point.x as u16 as LPARAM;
            SendMessageW(popup, WM_MOUSEMOVE, 0, position);
        }
    };

    move_to(first, 20, 33);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, first);
    let mut popup_point = POINT { x: 8, y: 8 };
    // SAFETY: both fixtures are live windows and the point is writable.
    unsafe {
        assert_ne!(ClientToScreen(first, &mut popup_point), 0);
        assert_ne!(ScreenToClient(window.0, &mut popup_point), 0);
    }
    move_to(first, popup_point.x, popup_point.y);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, first);
    move_to(first, 20, 10);
    assert_eq!(app_from_window(window.0).unwrap().menu_popup, first);
    move_to(first, 110, 10);
    let second = app_from_window(window.0).unwrap().menu_popup;
    assert_eq!(
        app_from_window(window.0).unwrap().open_menu,
        Some(BarMenu::About)
    );
    assert!(!is_window(first));
    assert!(is_window(second));
    window.send(WM_KEYDOWN, VK_LEFT.into(), 0);
    let third = app_from_window(window.0).unwrap().menu_popup;
    assert_eq!(
        app_from_window(window.0).unwrap().open_menu,
        Some(BarMenu::Settings)
    );
    assert!(!is_window(second));
    assert!(is_window(third));
    move_to(third, 110, 10);
    let fourth = app_from_window(window.0).unwrap().menu_popup;
    assert_eq!(
        app_from_window(window.0).unwrap().open_menu,
        Some(BarMenu::About)
    );
    assert!(!is_window(third));
    assert!(is_window(fourth));
    window.send(WM_KEYDOWN, VK_ESCAPE.into(), 0);
    assert!(!is_window(fourth));
}

// Negative tests
#[test]
fn captured_pointer_leaving_menus_dismisses_and_stale_hover_cannot_reopen() {
    let window = HiddenWindow::new(dashboard());
    toggle_menu_with(window.0, BarMenu::Settings, false, menu_window::open_hidden);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    // SAFETY: the popup is live; negative client coordinates are outside its surface.
    unsafe { SendMessageW(popup, WM_MOUSEMOVE, 0, -1) };
    assert!(!is_window(popup));
    let closed = window.take_message(WM_MENU_CLOSED).unwrap();
    window.send(closed.message, closed.wParam, closed.lParam);
    window.send(WM_MENU_HOVER, 1, popup as LPARAM);
    assert!(app_from_window(window.0).unwrap().menu_popup.is_null());

    toggle_menu_with(window.0, BarMenu::About, false, menu_window::open_hidden);
    let popup = app_from_window(window.0).unwrap().menu_popup;
    window.send(WM_ACTIVATE, WA_INACTIVE as WPARAM, 0);
    assert!(!is_window(popup));
}

#[test]
fn tray_event_routing_ignores_unrelated_events_and_only_exit_posts_close() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_CONTEXTMENU, WM_LBUTTONUP};

    let window = HiddenWindow::new(dashboard());
    let restored = Cell::new(0);
    let restore = |hwnd| {
        assert_eq!(hwnd, window.0);
        restored.set(restored.get() + 1);
    };
    let no_menu = |_, _, _| panic!("not an event that opens a menu");
    let icon = 1 << 16;
    on_tray_event_with(window.0, 0, WM_LBUTTONUP as LPARAM, &no_menu, &restore);
    assert_eq!(restored.get(), 0);
    on_tray_event_with(
        window.0,
        0,
        icon | WM_LBUTTONUP as LPARAM,
        &no_menu,
        &restore,
    );
    assert_eq!(restored.get(), 1);
    let position = usize::from((-10_i16) as u16) | (20 << 16);
    for (choice, count) in [
        (None, 1),
        (Some(TrayCommand::Show), 2),
        (Some(TrayCommand::Exit), 2),
    ] {
        on_tray_event_with(
            window.0,
            position,
            icon | WM_CONTEXTMENU as LPARAM,
            &|hwnd, x, y| {
                assert_eq!((hwnd, x, y), (window.0, -10, 20));
                choice
            },
            &restore,
        );
        assert_eq!(restored.get(), count);
        assert_eq!(
            window.take_message(WM_CLOSE).is_some(),
            choice == Some(TrayCommand::Exit)
        );
    }
}

#[test]
fn a_system_setting_change_preserves_the_explicit_theme() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    app.settings.theme = Theme::Dark;
    assert!(!app.dark);

    window.send(WM_SETTINGCHANGE, 0, 0);
    assert!(app_from_window(window.0).unwrap().dark);
    window.send(WM_SETTINGCHANGE, 0, 0);
    assert!(app_from_window(window.0).unwrap().dark);

    app_from_window(window.0).unwrap().settings.theme = Theme::Light;
    window.send(WM_SETTINGCHANGE, 0, 0);
    assert!(!app_from_window(window.0).unwrap().dark);
}

#[test]
#[cfg(not(feature = "microsoft-store"))]
fn unknown_privilege_blocks_both_a_retry_and_a_new_run_as_selection() {
    let window = HiddenWindow::new(dashboard());
    for change_mode in [false, true] {
        let app = app_from_window(window.0).unwrap();
        app.handoff_pending = false;
        app.handoff_target = None;
        app.elevated = None;
        let old = app.settings;
        let mut new = old;
        if change_mode {
            new.run_as = RunAs::StandardUser;
            assert_ne!(new, old);
        }
        apply_settings_with(window.0, app, new, false, |_| {
            panic!("unverified privilege must not persist settings")
        });
        let message = window.take_message(WM_HANDOFF_FINISHED).unwrap();
        assert_eq!(
            handoff::decode_failure(message.wParam, message.lParam),
            HandoffFailure::from(HandoffError::ActivePrivilegeUnknown)
        );
        let app = app_from_window(window.0).unwrap();
        assert_eq!(app.settings, old);
        assert!(app.handoff_pending);
        assert_eq!(app.handoff_target, Some(new.run_as));
    }
}

// Positive and negative: apply settings without writing the real profile;
// failures are posted to the window while the in-session choices still apply.
#[test]
fn preferences_remain_active_after_a_save_failure_and_pending_restarts_block_edits() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    let new = Settings {
        refresh: RefreshInterval::FiveSeconds,
        theme: Theme::Dark,
        ..app.settings
    };
    apply_settings_with(window.0, app, new, false, |profile| {
        assert_eq!(profile, 0);
        Err(5)
    });
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.settings, new);
    assert!(app.dark);
    assert_eq!(app.shared.interval_secs.load(Ordering::Relaxed), 5);
    assert_eq!(window.take_message(WM_SETTINGS_ERROR).unwrap().wParam, 5);

    let app = app_from_window(window.0).unwrap();
    app.elevated = Some(!cfg!(feature = "microsoft-store"));
    apply_settings_with(window.0, app, new, false, |_| {
        panic!("unchanged settings should not be saved")
    });
    let app = app_from_window(window.0).unwrap();
    app.handoff_pending = true;
    apply_settings_with(window.0, app, Settings::default(), true, |_| {
        panic!("pending restart should block settings changes")
    });
    assert_eq!(app_from_window(window.0).unwrap().settings, new);

    let app = app_from_window(window.0).unwrap();
    app.handoff_pending = false;
    apply_settings_with(window.0, app, Settings::default(), true, |_| Ok(()));
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.settings, Settings::default());
    assert_eq!(
        app.shared.interval_secs.load(Ordering::Relaxed),
        Settings::default().refresh.seconds()
    );
    assert!(window.take_message(WM_SETTINGS_ERROR).is_none());
}

// Negative: a restart with no profile is reported without saving or launching.
#[test]
#[cfg(not(feature = "microsoft-store"))]
fn privilege_change_without_a_profile_posts_a_handoff_failure() {
    let window = HiddenWindow::new(dashboard());
    let app = app_from_window(window.0).unwrap();
    let settings = app.settings;
    apply_settings_with(window.0, app, settings, false, |_| {
        panic!("failed handoff must not persist settings")
    });
    let message = window.take_message(WM_HANDOFF_FINISHED).unwrap();
    let failure = handoff::decode_failure(message.wParam, message.lParam);
    assert_eq!(
        failure,
        HandoffFailure::from(HandoffError::ProfileUnavailable)
    );
    let app = app_from_window(window.0).unwrap();
    assert!(app.handoff_pending);
    assert_eq!(app.settings, settings);
}

#[test]
fn a_failed_handoff_keeps_the_window_and_restores_only_a_verified_active_mode() {
    let window = HiddenWindow::new(dashboard());
    let hwnd = window.0;
    let revealed = Cell::new(false);
    let saves = Cell::new(0);
    for (startup, active, profile, write_result, expected) in [
        (
            StartupAction::StartHiddenHandoff,
            Some(false),
            true,
            Err(5),
            ActiveModePersistence::Failed(5),
        ),
        (
            StartupAction::Show,
            Some(false),
            true,
            Ok(()),
            ActiveModePersistence::Saved,
        ),
        (
            StartupAction::Show,
            Some(false),
            false,
            Ok(()),
            ActiveModePersistence::ProfileUnavailable,
        ),
        (
            StartupAction::Show,
            None,
            false,
            Ok(()),
            ActiveModePersistence::NotApplicable,
        ),
    ] {
        let app = app_from_window(hwnd).unwrap();
        app.elevated = active;
        app.startup_action = startup;
        app.handoff_pending = true;
        app.handoff_target = Some(RunAs::Administrator);
        app.profile = profile.then(|| elevation::UserProfile::current().unwrap());
        app.settings = Settings {
            theme: Theme::Light,
            ..Settings::default()
        };
        let mut expected_settings = app.settings;
        if active == Some(false) {
            expected_settings.run_as = RunAs::StandardUser;
        }
        let token = app
            .profile
            .as_ref()
            .map(|profile| profile.impersonation_handle());
        let failure = HandoffFailure::from(if active.is_none() {
            HandoffError::ActivePrivilegeUnknown
        } else {
            HandoffError::Cancelled
        });
        let (status, details) = handoff::encode_result(Err(failure));
        let reported = Cell::new(false);
        finish_handoff(
            hwnd,
            status,
            details,
            &|owner| {
                assert_eq!(owner, hwnd);
                revealed.set(true);
            },
            &|owner, target, actual, cause, persistence| {
                assert_eq!(
                    (owner, target, actual),
                    (hwnd, RunAs::Administrator, active)
                );
                assert_eq!(cause, failure);
                assert_eq!(persistence, expected);
                reported.set(true);
            },
            &|handle, settings| {
                assert_eq!(Some(handle), token);
                assert_eq!(*settings, expected_settings);
                saves.set(saves.get() + 1);
                write_result
            },
        );
        assert!(reported.get());
        assert_eq!(
            revealed.replace(false),
            startup == StartupAction::StartHiddenHandoff
        );
        assert!(window.take_message(WM_CLOSE).is_none());
        let app = app_from_window(hwnd).unwrap();
        assert_eq!(app.settings, expected_settings);
        assert_eq!(app.startup_action, StartupAction::Show);
        assert!(!app.handoff_pending);
        assert_eq!(app.handoff_target, None);
    }
    assert_eq!(saves.get(), 2);
}

// Positive and negative: only a confirmed successful handoff closes the
// original window; a timeout on an ordinary window must not close it.
#[test]
fn restart_completion_closes_the_original_only_after_success() {
    let window = HiddenWindow::new(dashboard());
    window.send(WM_TIMER, HANDOFF_TIMER_ID, 0);
    assert!(window.take_message(WM_CLOSE).is_none());
    let app = app_from_window(window.0).unwrap();
    app.handoff_pending = true;
    app.handoff_target = Some(RunAs::Administrator);
    window.send(WM_HANDOFF_FINISHED, 0, 0);
    assert!(window.take_message(WM_CLOSE).is_some());
    let app = app_from_window(window.0).unwrap();
    assert!(!app.handoff_pending);
    assert_eq!(app.handoff_target, None);
}

// Negative: a watchdog timeout closes an uncommitted child without showing it.
#[test]
fn uncommitted_handoff_child_is_closed_by_its_watchdog() {
    let mut app = dashboard();
    app.handoff_child = true;
    app.startup_action = StartupAction::WaitForHiddenCommit;
    let window = HiddenWindow::new(app);
    window.send(WM_NULL, HANDOFF_COMMIT_MARKER, 1);
    assert!(window.take_message(WM_CLOSE).is_none());
    window.send(WM_TIMER, HANDOFF_TIMER_ID, 0);
    assert!(window.take_message(WM_CLOSE).is_some());
    assert!(
        !app_from_window(window.0)
            .unwrap()
            .handoff_committed
            .load(Ordering::Relaxed)
    );
}

// Negative: startup registry errors are deferred until the window is ready
// to show and are posted once.
#[test]
fn placement_warning_is_deferred_until_show_and_posted_once() {
    let mut app = dashboard();
    app.placement_load_error = Some(5);
    let window = HiddenWindow::new(app);
    window.send(WM_SHOWWINDOW, 0, 0);
    assert!(window.take_message(WM_PLACEMENT_ERROR).is_none());
    window.send(WM_SHOWWINDOW, 1, 0);
    let warning = window.take_message(WM_PLACEMENT_ERROR).unwrap();
    assert_eq!((warning.wParam, warning.lParam), (5, 1));
    window.send(WM_SHOWWINDOW, 1, 0);
    assert!(window.take_message(WM_PLACEMENT_ERROR).is_none());
}

#[test]
fn normal_window_placement_saves_only_valid_bounds_and_posts_write_errors() {
    let window = HiddenWindow::new(dashboard());
    let normal = (true, false, false);
    let app = app_from_window(window.0).unwrap();
    let no_save = |_, _| panic!("only valid normal bounds should be saved");
    for show_state in [
        (false, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        save_normal_placement_with(
            window.0,
            app,
            show_state,
            |_| panic!("must not read bounds of a hidden, minimized, or maximized window"),
            &no_save,
        );
    }
    save_normal_placement_with(window.0, app, normal, |_| None, &no_save);
    save_normal_placement_with(window.0, app, normal, |_| Some(RECT::default()), &no_save);
    assert!(window.take_message(WM_PLACEMENT_ERROR).is_none());

    let outer = window_rect(window.0).expect("live window has outer bounds");
    let bounds = Bounds::from_edges(outer.left, outer.top, outer.right, outer.bottom).unwrap();
    let app = app_from_window(window.0).unwrap();
    app.dpi = 144;
    save_normal_placement_with(window.0, app, normal, window_rect, &|token, saved| {
        assert_eq!(token, 0);
        assert_eq!(saved, SavedPlacement { bounds, dpi: 144 });
        Ok(())
    });
    assert!(window.take_message(WM_PLACEMENT_ERROR).is_none());

    let app = app_from_window(window.0).unwrap();
    app.dpi = 0;
    app.profile = elevation::UserProfile::current();
    let profile = app.profile.as_ref().expect("duplicate the test profile");
    save_normal_placement_with(window.0, app, normal, window_rect, &|token, saved| {
        assert_eq!(token, profile.impersonation_handle());
        assert_eq!(saved, SavedPlacement { bounds, dpi: 96 });
        Err(5)
    });
    let error = window.take_message(WM_PLACEMENT_ERROR).unwrap();
    assert_eq!((error.wParam, error.lParam), (5, 0));
}

// Positive and negative: startup placement uses the actual hidden window
// without writing preferences, and creation failure drops the unclaimed state.
#[test]
fn native_startup_places_hidden_dashboard_and_reclaims_uncreated_state() {
    let mut app = dashboard();
    let work = monitor_work_areas().expect("Windows work areas");
    app.saved_placement = Some(SavedPlacement {
        bounds: Bounds {
            x: work[0].left,
            y: work[0].top,
            width: 640,
            height: 480,
        },
        dpi: 96,
    });
    let window = HiddenWindow::new(app);
    place_dashboard(window.0);
    let mut outer = RECT::default();
    let mut client = RECT::default();
    // SAFETY: the window is live on this thread and both outputs are writable.
    unsafe {
        assert_ne!(GetWindowRect(window.0, &mut outer), 0);
        assert_ne!(GetClientRect(window.0, &mut client), 0);
        assert_eq!(IsWindowVisible(window.0), 0);
    }
    let app = app_from_window(window.0).unwrap();
    let saved = app.saved_placement.unwrap();
    let area = placement::nearest_work_area(saved.bounds, &work).unwrap();
    assert!(outer.left >= area.left && outer.top >= area.top);
    assert!(outer.right <= area.right && outer.bottom <= area.bottom);
    assert_eq!(app.content_height, measure_content(app, client.right));

    let app = dashboard();
    let shared = Arc::downgrade(&app.shared);
    assert!(
        create_dashboard(
            &wide("NoSuchHardwareInfoTestWindowClass"),
            &wide(""),
            null_mut(),
            Box::new(app),
        )
        .is_null()
    );
    assert!(shared.upgrade().is_none());
}

// The actual caption must be discoverable before committing the hidden child.
#[test]
#[cfg(not(feature = "microsoft-store"))]
fn native_handoff_startup_arms_the_watchdog_and_attaches_the_sampler() {
    fn sample_fixture(hwnd: usize, shared: &Shared, logical_processors: u32) {
        sample_on_worker(
            hwnd,
            shared,
            logical_processors,
            || {
                (
                    Snapshot {
                        cpu_mhz: Some(2400),
                        ..Snapshot::default()
                    },
                    dxcore::Snapshot::default(),
                )
            },
            StorageSnapshot::default,
        );
    }

    let class = wide(WINDOW_CLASS);
    // SAFETY: null requests the currently running executable's module.
    let instance = unsafe { GetModuleHandleW(null()) };
    assert!(register_dashboard(&class, instance));
    let mut app = dashboard();
    app.handoff_child = true;
    let shared = Arc::clone(&app.shared);
    let settings = app.settings;
    let hwnd = create_dashboard(&class, &wide(WINDOW_TITLE), instance, Box::new(app));
    assert!(!hwnd.is_null());
    let window = HiddenWindow(hwnd);
    assert_eq!(find_window_for_process(std::process::id()), Some(hwnd));
    assert_eq!(find_window_for_process(u32::MAX), None);
    let mut child = elevation::current_child_fixture();
    let profile = elevation::UserProfile::current().expect("duplicate the test profile");
    let active = profile.is_elevated().expect("determine test privilege");
    let target = settings.with_active_mode(active).run_as;
    let mut handoff = WindowsHandoff {
        owner: hwnd as usize,
        profile,
        target,
        old_settings: settings,
        child_window: null_mut(),
        saved_candidate: false,
        cancelled: Arc::new(AtomicBool::new(false)),
    };
    assert_eq!(handoff.wait_until_ready(&mut child, Duration::ZERO), Ok(()));
    assert_eq!(handoff.child_window, hwnd);
    handoff.target = settings.with_active_mode(!active).run_as;
    assert_eq!(
        handoff.wait_until_ready(&mut child, Duration::ZERO),
        Err(HandoffError::PrivilegeMismatch)
    );
    handoff.cancelled.store(true, Ordering::Relaxed);
    assert_eq!(
        handoff.wait_until_ready(&mut child, Duration::ZERO),
        Err(HandoffError::Cancelled)
    );
    start_dashboard_worker(hwnd, &shared, 1, sample_fixture).unwrap();
    assert!(app_from_window(hwnd).unwrap().worker.is_some());
    assert!(activate_dashboard(
        hwnd,
        StartupAction::WaitForHiddenCommit,
        settings
    ));
    // SAFETY: the live fixture owns this timer; a successful removal shows
    // startup armed it without requiring the test to wait for its deadline.
    unsafe {
        assert_eq!(IsWindowVisible(hwnd), 0);
        assert_ne!(KillTimer(hwnd, HANDOFF_TIMER_ID), 0);
    }
    let started = Instant::now();
    while window.take_message(WM_APP_SAMPLE).is_none() {
        assert!(started.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(10));
    }
    window.send(WM_APP_SAMPLE, 0, 0);
    assert_eq!(app_from_window(hwnd).unwrap().snapshot.cpu_mhz, Some(2400));
    window.send(WM_TIMER, HANDOFF_TIMER_ID, 0);
    assert!(window.take_message(WM_CLOSE).is_some());
    drop(window);
    assert!(shared.stop.load(Ordering::Relaxed));
}

// Positive and negative: minimizing prevents samples until the worker wakes,
// and a resumed worker publishes the injected snapshot to the window.
#[test]
fn sampler_worker_publishes_only_after_resume() {
    let app = dashboard();
    let shared = Arc::clone(&app.shared);
    let window = HiddenWindow::new(app);
    window.send(WM_SIZE, SIZE_MINIMIZED as WPARAM, 0);
    let (send, receive) = std::sync::mpsc::channel();
    let worker_shared = Arc::clone(&shared);
    let hwnd = window.0 as usize;
    let worker = thread::spawn(move || {
        assert!(worker_shared.paused.load(Ordering::Relaxed));
        send.send(()).unwrap();
        sample_on_worker(
            hwnd,
            &worker_shared,
            1,
            || {
                worker_shared.stop.store(true, Ordering::Relaxed);
                thread::current().unpark();
                (
                    Snapshot {
                        cpu_mhz: Some(2400),
                        ..Snapshot::default()
                    },
                    dxcore::Snapshot::default(),
                )
            },
            StorageSnapshot::default,
        );
    });
    let ready = receive.recv_timeout(Duration::from_secs(5));
    let before = shared.latest.lock().unwrap().is_some();
    window.send(WM_SIZE, 0, 0);
    worker.thread().unpark();
    worker.join().unwrap();
    ready.expect("sampling worker started");
    assert!(!before);
    assert!(window.take_message(WM_APP_SAMPLE).is_some());
    window.send(WM_APP_SAMPLE, 0, 0);
    assert_eq!(
        app_from_window(window.0).unwrap().snapshot.cpu_mhz,
        Some(2400)
    );
}

// Positive: a slow sensor cannot block window messages before the first result.
#[test]
fn dashboard_processes_messages_while_first_sample_is_pending() {
    let mut app = dashboard();
    app.sampling_pending = true;
    let shared = Arc::clone(&app.shared);
    let window = HiddenWindow::new(app);
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let worker_shared = Arc::clone(&shared);
    let hwnd = window.0 as usize;
    let worker = thread::spawn(move || {
        sample_on_worker(
            hwnd,
            &worker_shared,
            1,
            || {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                worker_shared.stop.store(true, Ordering::Relaxed);
                (Snapshot::default(), dxcore::Snapshot::default())
            },
            StorageSnapshot::default,
        );
    });
    started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    window.send(WM_SIZE, 0, 0);
    assert!(app_from_window(window.0).unwrap().sampling_pending);
    assert!(shared.latest.lock().unwrap().is_none());
    release_tx.send(()).unwrap();
    worker.join().unwrap();
    assert!(window.take_message(WM_APP_SAMPLE).is_some());
    window.send(WM_APP_SAMPLE, 0, 0);
    assert!(!app_from_window(window.0).unwrap().sampling_pending);
}

// Positive: Windows applies the proposed DPI bounds and the dashboard
// remeasures its contents using the resulting client width.
#[test]
fn dpi_change_updates_resources_and_remeasures_the_dashboard() {
    let window = HiddenWindow::new(dashboard());
    let suggested = RECT {
        right: 640,
        bottom: 480,
        ..RECT::default()
    };
    // SAFETY: the synchronous message borrows the live rectangle on this
    // thread, the same way Windows passes the recommended bounds.
    unsafe {
        SendMessageW(
            window.0,
            WM_DPICHANGED,
            144 | (144 << 16),
            std::ptr::from_ref(&suggested) as LPARAM,
        )
    };
    let mut client = RECT::default();
    // SAFETY: the window is live on this thread and client is writable.
    assert_ne!(unsafe { GetClientRect(window.0, &mut client) }, 0);
    let app = app_from_window(window.0).unwrap();
    assert_eq!(app.dpi, 144);
    assert!(app.content_height > 0);
    assert_eq!(app.content_height, measure_content(app, client.right));
}

// Positive and negative: only a recognized handoff with the verified
// requested privilege can replace stored preferences at startup.
#[test]
#[cfg(not(feature = "microsoft-store"))]
fn startup_uses_handoff_settings_only_for_a_matching_child() {
    let stored = Settings::default();
    let replacement = Settings {
        run_as: RunAs::StandardUser,
        theme: Theme::Dark,
        ..stored
    };
    let argument = OsString::from(handoff::arguments(HandoffRequest {
        settings: replacement,
        reset: false,
    }));
    let arguments = [argument.clone()];
    assert_eq!(
        startup_settings(&arguments, stored, Some(false)),
        Some((replacement, StartupAction::WaitForHiddenCommit))
    );
    for elevated in [Some(true), None] {
        assert_eq!(startup_settings(&arguments, stored, elevated), None);
    }
    for ordinary in [
        vec![],
        vec![OsString::from("--unrecognized")],
        vec![argument, OsString::from("--extra")],
    ] {
        for (elevated, action) in [
            (Some(true), StartupAction::Show),
            (Some(false), StartupAction::StartHiddenHandoff),
            (None, StartupAction::ShowWithPrivilegeError),
        ] {
            assert_eq!(
                startup_settings(&ordinary, stored, elevated),
                Some((stored, action))
            );
        }
    }
}

#[test]
fn startup_aborts_before_placement_when_profile_or_settings_access_fails() {
    let no_placement = |_| panic!("an unusable profile must prevent further reads");
    assert_eq!(
        prepare_startup(
            Some(true),
            None,
            &[],
            |_| panic!("do not fall back to the elevated process hive"),
            no_placement,
        ),
        Err(StartupFailure::ProfileUnavailable)
    );
    assert_eq!(
        prepare_startup(
            Some(false),
            None,
            &[],
            |token| {
                assert_eq!(token, 0);
                Err(5)
            },
            no_placement,
        ),
        Err(StartupFailure::SettingsRead(5))
    );
}

#[test]
fn startup_uses_the_selected_profile_and_defers_only_the_placement_error() {
    let profile = elevation::UserProfile::current().expect("duplicate the test profile");
    let stored = Settings {
        run_as: RunAs::StandardUser,
        ..Settings::default()
    };
    let read_settings = |token| {
        if cfg!(feature = "microsoft-store") {
            assert_eq!(token, 0);
        } else {
            assert_ne!(token, 0);
        }
        Ok(Settings {
            run_as: RunAs::StandardUser,
            ..Settings::default()
        })
    };
    let read_placement = |token| {
        if cfg!(feature = "microsoft-store") {
            assert_eq!(token, 0);
        } else {
            assert_ne!(token, 0);
        }
        Err(5)
    };
    assert_eq!(
        prepare_startup(
            Some(false),
            Some(&profile),
            &[],
            read_settings,
            read_placement
        ),
        Ok(StartupPlan {
            settings: stored,
            action: StartupAction::Show,
            saved_placement: None,
            placement_load_error: Some(5),
        })
    );
    #[cfg(not(feature = "microsoft-store"))]
    {
        let argument = OsString::from(handoff::arguments(HandoffRequest {
            settings: stored,
            reset: false,
        }));
        assert_eq!(
            prepare_startup(
                Some(true),
                Some(&profile),
                &[argument],
                read_settings,
                |_| Ok(None)
            ),
            Err(StartupFailure::InvalidHandoffPrivilege)
        );
    }
}

// Positive: dispatch a real close message to a hidden dashboard and let
// WM_DESTROY stop the sampler and end the thread's message loop.
#[test]
fn native_message_loop_dispatches_close_and_stops_sampling() {
    let app = dashboard();
    let shared = Arc::clone(&app.shared);
    let window = HiddenWindow::new(app);
    // SAFETY: the window is live on this thread and WM_CLOSE has no pointers.
    assert_ne!(unsafe { PostMessageW(window.0, WM_CLOSE, 0, 0) }, 0);
    assert_eq!(message_loop(), 0);
    assert!(!is_window(window.0));
    assert!(shared.stop.load(Ordering::Relaxed));
}

// Positive and negative: wait for a verified window, never retry terminal
// failures, and never sleep once the deadline has expired.
#[test]
fn handoff_polling_distinguishes_pending_ready_timeout_and_failure() {
    let attempts = Cell::new(0);
    let waits = Cell::new(0);
    let result = poll_handoff(
        || {
            attempts.set(attempts.get() + 1);
            Ok((attempts.get() == 3).then_some(42))
        },
        || false,
        || waits.set(waits.get() + 1),
        HandoffError::TimedOut,
    );
    assert_eq!(result, Ok(42));
    assert_eq!(waits.get(), 2);
    assert_eq!(
        poll_handoff::<()>(
            || Ok(None),
            || true,
            || panic!("deadline has passed"),
            HandoffError::CommitTimedOut,
        ),
        Err(HandoffError::CommitTimedOut),
    );
    assert_eq!(
        poll_handoff::<()>(
            || Err(HandoffError::ChildExited),
            || panic!("terminal error must not be retried"),
            || panic!("terminal error must not be retried"),
            HandoffError::TimedOut,
        ),
        Err(HandoffError::ChildExited),
    );
}

#[test]
fn handoff_readiness_never_looks_for_an_unverified_child_window() {
    for (cancelled, running, elevated, expected) in [
        (true, Ok(true), Some(false), HandoffError::Cancelled),
        (false, Ok(false), Some(false), HandoffError::ChildExited),
        (
            false,
            Err(5),
            Some(false),
            HandoffError::ProcessCheckFailed(5),
        ),
        (false, Ok(true), None, HandoffError::PrivilegeMismatch),
        (false, Ok(true), Some(true), HandoffError::PrivilegeMismatch),
    ] {
        assert_eq!(
            ready_window::<()>(
                RunAs::StandardUser,
                || cancelled,
                || {
                    assert!(!cancelled);
                    running
                },
                || {
                    assert_eq!(running, Ok(true));
                    elevated
                },
                || panic!("window discovery requires a verified child"),
            ),
            Err(expected),
        );
    }

    for window in [None, Some(42)] {
        assert_eq!(
            ready_window(
                RunAs::StandardUser,
                || false,
                || Ok(true),
                || Some(false),
                || window,
            ),
            Ok(window)
        );
    }
}

#[test]
fn handoff_commit_requires_a_visible_window_from_the_verified_process() {
    for (owner, expected) in [
        (None, Ok(None)),
        (Some(42), Ok(Some(()))),
        (Some(9), Err(HandoffError::ChildWindowMismatch)),
    ] {
        assert_eq!(
            committed_window(|| Ok(true), || true, || owner, 42),
            expected
        );
    }

    for (running, exists, expected) in [
        (Ok(false), true, HandoffError::ChildExitedDuringCommit),
        (Err(5), true, HandoffError::ProcessCheckFailed(5)),
        (Ok(true), false, HandoffError::ChildWindowLost),
    ] {
        assert_eq!(
            committed_window(
                || running,
                || {
                    assert_eq!(running, Ok(true));
                    exists
                },
                || panic!("only a live child window can be inspected"),
                42,
            ),
            Err(expected)
        );
    }
}

// Positive and negative: focus is dismissed by outside clicks and
// deactivation, but stale popup notifications must not clear a newer popup.
#[test]
fn dashboard_dismisses_hints_and_ignores_stale_menu_notifications() {
    let window = HiddenWindow::new(dashboard());
    let focus = |popup| {
        let app = app_from_window(window.0).unwrap();
        app.hints.focused = Some(HintTarget::Information(Card::Fans));
        app.hints.open = Some(HintTarget::Information(Card::Fans));
        app.hints.popup = popup;
    };
    focus(Some(Area {
        left: 20,
        top: 90,
        right: 60,
        bottom: 130,
    }));
    window.send(WM_LBUTTONDOWN, 0, 30 | (110 << 16));
    assert_eq!(
        app_from_window(window.0).unwrap().hints.open,
        Some(HintTarget::Information(Card::Fans))
    );
    window.send(WM_LBUTTONDOWN, 0, 80 | (110 << 16));
    assert_eq!(app_from_window(window.0).unwrap().hints.focused, None);
    focus(None);
    window.send(WM_ACTIVATE, WA_INACTIVE as WPARAM, 0);
    assert_eq!(app_from_window(window.0).unwrap().hints.open, None);
    focus(None);
    window.send(WM_CANCELMODE, 0, 0);
    assert_eq!(app_from_window(window.0).unwrap().hints.open, None);

    // The notification compares popup identity without using the popup handle.
    let app = app_from_window(window.0).unwrap();
    app.menu_popup = window.0;
    app.open_menu = Some(BarMenu::About);
    window.send(WM_MENU_CLOSED, 0, 0);
    assert_eq!(
        app_from_window(window.0).unwrap().open_menu,
        Some(BarMenu::About)
    );
    window.send(WM_MENU_CLOSED, 0, window.0 as LPARAM);
    assert_eq!(app_from_window(window.0).unwrap().open_menu, None);
}

// Positive and negative: identical or offscreen live updates do not schedule
// a paint, while visible live updates and structural changes do.
#[test]
fn sampling_invalidates_only_when_a_change_can_be_seen() {
    let mut app = dashboard();
    let mut update = |visible, cpu_mhz, warnings| {
        app.accept_sample(
            Sample {
                snapshot: Snapshot {
                    cpu_mhz: Some(cpu_mhz),
                    warnings,
                    ..Snapshot::default()
                },
                storage: StorageSnapshot::default(),
                dxcore: dxcore::Snapshot::default(),
                process: None,
            },
            |_| visible,
        )
    };
    assert!(!update(false, 1000, vec![]));
    assert!(update(true, 2000, vec![]));
    assert!(!update(true, 2000, vec![]));
    assert!(update(false, 2000, vec!["Fixture warning".into()]));
    assert_eq!(app.snapshot.cpu_mhz, Some(2000));
}

// Positive tests: the first result replaces the loading state and refreshes
// cached rows; later unit changes refresh their displayed temperatures.
#[test]
fn first_sample_and_unit_change_refresh_dashboard_rows() {
    let mut app = dashboard();
    app.sampling_pending = true;
    app.info.gpus.push("Fixture adapter".into());
    app.rows = RefCell::new(fixture_rows(&app.info, &app.snapshot, app.settings.unit));
    let window = HiddenWindow::new(app);
    let app = app_from_window(window.0).unwrap();
    let snapshot = Snapshot {
        cpu_mhz: Some(2400),
        battery_availability: BatteryAvailability::Available,
        batteries: vec![Battery {
            label: "Battery 1".into(),
            charge_percent: Some(50),
            remaining_mwh: Some(20_000),
            design_mwh: Some(50_000),
            full_mwh: Some(40_000),
            cycle_count: Some(10),
            retention_percent: Some(80),
            power_state: BatteryPowerState::Charging,
            rate_mw: Some(10_000),
            temperature_tenth_kelvin: None,
            estimated_minutes: Some(120),
        }],
        temperatures: vec![Temperature {
            id: "gpu".into(),
            label: "Fixture zone".into(),
            group: Group::Gpu,
            celsius: Some(20.0),
        }],
        ..Snapshot::default()
    };
    assert!(app.accept_sample(
        Sample {
            snapshot,
            storage: StorageSnapshot {
                availability: hardware_info::storage::StorageAvailability::Available,
                devices: vec![hardware_info::storage::StorageDevice {
                    label: "Drive 1".into(),
                    handle_opened: true,
                    device_temperature_celsius: Some(44),
                    ..hardware_info::storage::StorageDevice::default()
                }],
            },
            dxcore: dxcore::Snapshot::default(),
            process: None,
        },
        |_| false,
    ));
    assert!(!app.sampling_pending);
    assert!(app.rows_dirty.get());
    assert!(
        !app.rows
            .borrow()
            .cpu
            .iter()
            .any(|row| row.value == "2400 MHz")
    );
    assert!(
        app.dashboard_rows()
            .cpu
            .iter()
            .any(|row| row.value == "2400 MHz")
    );
    assert!(
        app.dashboard_rows()
            .power
            .iter()
            .any(|row| row.value == "50% charge")
    );
    assert!(
        app.dashboard_rows()
            .graphics
            .iter()
            .any(|row| row.value.contains("20.0"))
    );
    assert!(
        app.dashboard_rows()
            .storage
            .iter()
            .any(|row| row.value == "44.0 \u{b0}C")
    );

    let new = Settings {
        unit: TemperatureUnit::Fahrenheit,
        ..app.settings
    };
    apply_settings_with(window.0, app, new, false, |_| Ok(()));
    let app = app_from_window(window.0).unwrap();
    assert!(
        app.dashboard_rows()
            .graphics
            .iter()
            .any(|row| row.value.contains("68.0"))
    );
    assert!(
        app.dashboard_rows()
            .storage
            .iter()
            .any(|row| row.value == "111.2 \u{b0}F")
    );
}

// Negative tests: an empty first result still dismisses loading; a failed
// worker launch does not leave a worker attached or masquerade as success.
#[test]
fn empty_first_sample_and_worker_start_failure_are_explicit() {
    let mut app = dashboard();
    app.sampling_pending = true;
    assert!(app.accept_sample(
        Sample {
            snapshot: Snapshot::default(),
            storage: StorageSnapshot::default(),
            dxcore: dxcore::Snapshot::default(),
            process: None,
        },
        |_| false,
    ));
    assert!(!app.sampling_pending);
    assert!(
        !app.dashboard_rows()
            .cpu
            .iter()
            .any(|row| row.label == "Current clock")
    );

    let window = HiddenWindow::new(app);
    let error =
        attach_dashboard_worker(window.0, Err(std::io::Error::from_raw_os_error(5))).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(5));
    assert!(app_from_window(window.0).unwrap().worker.is_none());
    attach_dashboard_worker(window.0, Ok(thread::spawn(|| {}))).unwrap();
    assert!(app_from_window(window.0).unwrap().worker.is_some());
}
