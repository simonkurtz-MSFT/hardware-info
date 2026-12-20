use super::*;

fn bounds(x: i32, y: i32, width: i32, height: i32) -> Bounds {
    Bounds {
        x,
        y,
        width,
        height,
    }
}

fn area(left: i32, top: i32, right: i32, bottom: i32) -> WorkArea {
    WorkArea {
        left,
        top,
        right,
        bottom,
    }
}

fn saved(x: i32, y: i32, width: i32, height: i32, dpi: u32) -> SavedPlacement {
    SavedPlacement {
        bounds: bounds(x, y, width, height),
        dpi,
    }
}

#[test]
fn malformed_or_missing_placement_is_not_restored() {
    assert!(!saved(0, 0, 0, 500, 96).is_valid());
    assert!(!saved(0, 0, 500, 400, 0).is_valid());
    assert!(
        fit_to_work_area(saved(0, 0, 500, 400, 96), area(0, 0, 0, 1000), 96, 380, 320).is_none()
    );
}

#[test]
fn off_screen_bounds_are_moved_inside_the_selected_work_area() {
    let restored = fit_to_work_area(
        saved(-2000, 3000, 900, 700, 96),
        area(0, 0, 1600, 900),
        96,
        380,
        320,
    )
    .unwrap();
    assert_eq!(restored, bounds(0, 200, 900, 700));
}

#[test]
fn removed_monitor_uses_nearest_remaining_work_area() {
    let monitor = nearest_work_area(
        bounds(-1800, 100, 1000, 700),
        &[area(0, 0, 1600, 900), area(1600, 0, 2800, 900)],
    )
    .unwrap();
    assert_eq!(monitor, area(0, 0, 1600, 900));
    let restored =
        fit_to_work_area(saved(-1800, 100, 1000, 700, 96), monitor, 96, 380, 320).unwrap();
    assert_eq!(restored, bounds(0, 100, 1000, 700));
}

#[test]
fn display_dpi_scales_both_dimensions_uniformly() {
    let restored = fit_to_work_area(
        saved(100, 100, 800, 600, 96),
        area(0, 0, 2400, 1600),
        144,
        570,
        480,
    )
    .unwrap();
    assert_eq!(restored, bounds(100, 100, 1200, 900));
}

#[test]
fn smaller_work_area_shrinks_bounds_but_keeps_minimum_when_possible() {
    let restored = fit_to_work_area(
        saved(100, 100, 1200, 900, 96),
        area(0, 0, 700, 500),
        96,
        380,
        320,
    )
    .unwrap();
    assert_eq!(restored, bounds(0, 0, 700, 500));

    let smaller = fit_to_work_area(
        saved(100, 100, 1200, 900, 96),
        area(0, 0, 300, 240),
        96,
        380,
        320,
    )
    .unwrap();
    assert_eq!(smaller, bounds(0, 0, 300, 240));
}

#[test]
fn the_work_area_with_the_greatest_overlap_wins() {
    let selected = nearest_work_area(
        bounds(700, 100, 900, 700),
        &[area(0, 0, 1000, 900), area(1000, 0, 2200, 900)],
    )
    .unwrap();
    assert_eq!(selected, area(1000, 0, 2200, 900));
}

#[test]
fn minimized_maximized_or_hidden_windows_are_not_saved() {
    assert!(should_save(true, false, false));
    assert!(!should_save(false, false, false));
    assert!(!should_save(true, true, false));
    assert!(!should_save(true, false, true));
}
