//! Display decisions for the window, kept free of any drawing code.

use crate::settings::TemperatureUnit;

/// A rectangle in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    /// Whether the point lies inside, counting the left and top edges but not
    /// the right and bottom ones, as Windows does.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
    }
}

pub const MARGIN: i32 = 16;

/// Leave room below the last card or warning when scrolling, but never
/// introduce a scrollbar just to reveal empty space.
pub fn scroll_limit(bottom: i32, viewport: i32, margin: i32) -> i32 {
    if bottom <= viewport {
        0
    } else {
        bottom - viewport + margin
    }
}

/// Card stacks share a scrollbar. On narrow screens both stacks use the same cursor.
pub struct Columns {
    pub width: i32,
    left: i32,
    gap: i32,
    next: [i32; 2],
    split: bool,
}

impl Columns {
    pub fn new(width: i32, top: i32, scale: impl Fn(i32) -> i32) -> Self {
        let left = scale(MARGIN);
        let gap = scale(12);
        let available = (width - 2 * left).max(1);
        let split = available >= 2 * scale(380) + gap;
        Self {
            width: if split {
                (available - gap) / 2
            } else {
                available
            },
            left,
            gap,
            next: [top; 2],
            split,
        }
    }

    pub fn place(&mut self, card: Card, height: i32) -> Area {
        let right = match card {
            Card::System | Card::Temperatures | Card::Fans => false,
            Card::Processor | Card::Memory | Card::Mainboard => true,
            Card::App => self.next[1] < self.next[0],
        };
        let index = usize::from(self.split && right);
        let left = self.left + index as i32 * (self.width + self.gap);
        let top = self.next[index];
        let bottom = top + height;
        self.next[index] = bottom + self.gap;
        Area {
            left,
            top,
            right: left + self.width,
            bottom,
        }
    }

    pub fn bottom(&self) -> i32 {
        self.next[0].max(self.next[1]) - self.gap
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    System,
    Temperatures,
    Fans,
    Processor,
    Memory,
    Mainboard,
    App,
}

impl Card {
    pub fn title(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Temperatures => "Temperatures",
            Self::Fans => "Fans",
            Self::Processor => "Processor",
            Self::Memory => "Memory",
            Self::Mainboard => "Mainboard and BIOS",
            Self::App => "This app",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Hint {
    pub card: Card,
    pub button: Area,
    pub text: &'static str,
}

#[derive(Default)]
pub struct Hints {
    pub buttons: Vec<Hint>,
    pub focused: Option<Card>,
    pub open: Option<Card>,
    pub popup: Option<Area>,
    // Keep the last hover after Escape so pointer jitter cannot reopen the note.
    hovered: Option<Card>,
}

impl Hints {
    pub fn dismiss(&mut self) -> bool {
        let visible = self.open.is_some() || self.focused.is_some();
        self.open = None;
        self.popup = None;
        self.focused = None;
        visible
    }

    /// None means the pointer has left the dashboard, including for the menu bar.
    pub fn hover(&mut self, point: Option<(i32, i32)>) -> bool {
        let hit = if let Some((x, y)) = point {
            if self.popup.is_some_and(|rect| rect.contains(x, y)) {
                return false;
            }
            self.buttons
                .iter()
                .find(|h| h.button.contains(x, y))
                .map(|h| h.card)
        } else {
            None
        };
        if hit == self.hovered {
            return false;
        }
        self.hovered = hit;
        if hit.is_none() && self.focused.is_some() {
            return false;
        }
        let changed = self.dismiss();
        self.open = hit;
        changed || hit.is_some()
    }

    pub fn tab(&mut self, backwards: bool) -> Option<Area> {
        let count = self.buttons.len();
        if count == 0 {
            return None;
        }
        let current = self.focused.or(self.open);
        let index = self.buttons.iter().position(|h| Some(h.card) == current);
        let next = match (index, backwards) {
            (Some(i), true) => (i + count - 1) % count,
            (Some(i), false) => (i + 1) % count,
            (None, true) => count - 1,
            (None, false) => 0,
        };
        self.dismiss();
        self.focused = Some(self.buttons[next].card);
        Some(self.buttons[next].button)
    }
}

/// Prefer above the icon to keep the reading visible. Touch the button's
/// padded hit area so the pointer can move onto the note without closing it.
pub fn hint_area(button: Area, bounds: Area, width: i32, measure: impl Fn(i32) -> i32) -> Area {
    let mut width = width.min(bounds.right - bounds.left);
    let mut height = measure(width);
    let mut right = button.right.min(bounds.right).max(bounds.left + width);
    let above = button.top - height;
    let top = if above >= bounds.top {
        above
    } else if button.bottom + height <= bounds.bottom {
        button.bottom
    } else {
        right = button.left;
        width = width.min(right - bounds.left);
        height = measure(width);
        (button.top + button.bottom - height) / 2
    };
    let top = top.min(bounds.bottom - height).max(bounds.top);
    Area {
        left: right - width,
        top,
        right,
        bottom: top + height,
    }
}

/// Where the top-left corner of a `width` by `height` window goes so that it is
/// centered on `screen`, moved only as far as needed to stay inside `work` (the
/// screen minus the taskbar) so it never opens underneath it. A window larger
/// than `work` keeps its top-left corner visible.
pub fn centered_origin(screen: Area, work: Area, width: i32, height: i32) -> (i32, i32) {
    let x = screen.left + (screen.right - screen.left - width) / 2;
    let y = screen.top + (screen.bottom - screen.top - height) / 2;
    (
        x.min(work.right - width).max(work.left),
        y.min(work.bottom - height).max(work.top),
    )
}

/// Formats a Celsius reading in the chosen unit, or `n/a` when there is none.
pub fn format_temperature(celsius: Option<f64>, unit: TemperatureUnit) -> String {
    match celsius {
        Some(value) => format!("{:.1} {}", unit.convert_celsius(value), unit.symbol()),
        None => "n/a".to_string(),
    }
}

/// How hot a temperature is, for color coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Cool,
    Warm,
    Hot,
}

const WARM_FROM_C: f64 = 60.0;
const HOT_FROM_C: f64 = 80.0;
/// A full bar represents this temperature.
const BAR_FULL_C: f64 = 100.0;

pub fn heat(celsius: f64) -> Heat {
    if celsius >= HOT_FROM_C {
        Heat::Hot
    } else if celsius >= WARM_FROM_C {
        Heat::Warm
    } else {
        Heat::Cool
    }
}

/// Fraction of the bar to fill, from 0.0 to 1.0.
pub fn bar_fraction(celsius: f64) -> f64 {
    (celsius / BAR_FULL_C).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_share_a_cursor_only_below_the_scaled_breakpoint() {
        for dpi in [96, 144, 192] {
            let scale = |v: i32| v * dpi / 96;
            for wide in [false, true] {
                let mut columns = Columns::new(scale(804) - i32::from(!wide), -20, scale);
                let sensors = columns.place(Card::Temperatures, 300);
                let cpu = columns.place(Card::Processor, 50);
                let app = columns.place(Card::App, 70);
                if wide {
                    assert_eq!(sensors.top, cpu.top);
                    assert!(cpu.left > sensors.right);
                    assert_eq!(app.left, cpu.left);
                    assert_eq!(columns.bottom(), sensors.bottom);
                } else {
                    assert!(cpu.top > sensors.bottom);
                    assert_eq!(sensors.left, cpu.left);
                    assert_eq!(columns.bottom(), app.bottom);
                }
                assert!(app.top > cpu.bottom);
            }
        }
    }

    #[test]
    fn only_clipped_content_requires_scrolling() {
        for margin in [16, 20, 32] {
            assert_eq!(scroll_limit(997, 1000, margin), 0);
            assert_eq!(scroll_limit(1000, 1000, margin), 0);
            for bottom in [1001, 2800] {
                assert_eq!(bottom - scroll_limit(bottom, 1000, margin), 1000 - margin);
            }
        }
    }

    fn hints() -> Hints {
        let button = Area {
            left: 20,
            top: 50,
            right: 50,
            bottom: 80,
        };
        Hints {
            buttons: vec![
                Hint {
                    card: Card::Fans,
                    button,
                    text: "RPM",
                },
                Hint {
                    card: Card::App,
                    button: Area {
                        top: 150,
                        bottom: 180,
                        ..button
                    },
                    text: "RAM",
                },
            ],
            ..Hints::default()
        }
    }

    #[test]
    fn hover_opens_and_switches_notes_without_repainting_on_every_move() {
        let mut hints = hints();
        assert!(hints.hover(Some((20, 50))));
        assert_eq!(hints.open, Some(Card::Fans));
        hints.popup = Some(Area {
            left: 10,
            top: 80,
            right: 50,
            bottom: 120,
        });
        assert!(!hints.hover(Some((30, 79))));
        assert!(!hints.hover(Some((30, 80))));
        assert_eq!(hints.open, Some(Card::Fans));
        assert!(hints.hover(Some((30, 160))));
        assert_eq!(hints.open, Some(Card::App));
        assert!(hints.hover(Some((50, 160))));
        assert_eq!(hints.open, None);
        assert!(hints.hover(Some((30, 160))));
        assert!(hints.hover(None));
        assert_eq!(hints.open, None);
    }

    #[test]
    fn escape_stays_dismissed_until_reentry_and_pointer_exit_respects_keyboard_focus() {
        let mut hints = hints();
        hints.hover(Some((30, 60)));
        hints.dismiss();
        assert!(!hints.hover(Some((31, 60))));
        assert_eq!(hints.open, None);
        hints.hover(None);
        assert!(hints.hover(Some((31, 60))));
        assert_eq!(hints.tab(true), Some(hints.buttons[1].button));
        assert_eq!(hints.tab(false), Some(hints.buttons[0].button));
        hints.open = hints.focused;
        assert!(!hints.hover(None));
        assert_eq!(hints.open, Some(Card::Fans));
        assert_eq!(hints.focused, Some(Card::Fans));
    }

    #[test]
    fn popups_touch_the_hover_target_and_stay_inside_the_scrolled_viewport() {
        let bounds = Area {
            left: 8,
            top: 36,
            right: 340,
            bottom: 270,
        };
        for top in [20, 130, 255] {
            let button = Area {
                left: 295,
                top,
                right: 325,
                bottom: top + 30,
            };
            let popup = hint_area(
                button,
                bounds,
                356,
                |width| if width < 332 { 145 } else { 120 },
            );
            assert!(popup.top >= bounds.top && popup.bottom <= bounds.bottom);
            assert!(popup.left >= bounds.left && popup.right <= bounds.right);
            if top == 130 {
                assert_eq!(popup.right, button.left);
                assert_eq!(popup.bottom - popup.top, 145);
            }
            if top == 20 {
                assert_eq!(popup.top, button.bottom);
            }
            if top == 255 {
                assert_eq!(popup.bottom, button.top);
            }
        }
    }

    #[test]
    fn centers_on_the_screen_not_on_the_area_above_the_taskbar() {
        let screen = Area {
            left: 0,
            top: 0,
            right: 2880,
            bottom: 1920,
        };
        let work = Area {
            bottom: 1848,
            ..screen
        };
        // Equal gaps above and below on the screen; the window ends above the
        // taskbar, so nothing needs to move.
        assert_eq!(centered_origin(screen, work, 828, 1663), (1026, 128));
    }

    #[test]
    fn stays_clear_of_the_taskbar_when_centering_would_overlap_it() {
        let screen = Area {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let taskbar_below = Area {
            bottom: 1040,
            ..screen
        };
        // Centered, and it ends exactly at the taskbar, so nothing moves.
        assert_eq!(centered_origin(screen, taskbar_below, 800, 1000), (560, 40));
        // Centered would be y = 25 and end at 1055, under the taskbar: moved up.
        assert_eq!(centered_origin(screen, taskbar_below, 800, 1030), (560, 10));

        let taskbar_above = Area { top: 40, ..screen };
        // Centered would start at y = 25, under a taskbar along the top: moved down.
        assert_eq!(centered_origin(screen, taskbar_above, 800, 1030), (560, 40));
    }

    #[test]
    fn an_area_contains_its_left_and_top_edges_but_not_the_right_and_bottom() {
        let area = Area {
            left: 10,
            top: 20,
            right: 30,
            bottom: 40,
        };
        assert!(area.contains(10, 20));
        assert!(area.contains(29, 39));
        assert!(!area.contains(30, 39));
        assert!(!area.contains(29, 40));
        assert!(!area.contains(9, 25));
    }

    #[test]
    fn a_window_larger_than_the_work_area_keeps_its_corner_visible() {
        let screen = Area {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 800,
        };
        assert_eq!(centered_origin(screen, screen, 1200, 900), (0, 0));
    }

    #[test]
    fn formats_temperatures_in_the_chosen_unit_and_missing_readings() {
        assert_eq!(
            format_temperature(Some(54.7), TemperatureUnit::Celsius),
            "54.7 \u{b0}C"
        );
        assert_eq!(
            format_temperature(Some(54.7), TemperatureUnit::Fahrenheit),
            "130.5 \u{b0}F"
        );
        assert_eq!(format_temperature(None, TemperatureUnit::Celsius), "n/a");
        assert_eq!(format_temperature(None, TemperatureUnit::Fahrenheit), "n/a");
    }

    #[test]
    fn heat_changes_exactly_at_the_thresholds() {
        assert_eq!(heat(59.9), Heat::Cool);
        assert_eq!(heat(WARM_FROM_C), Heat::Warm);
        assert_eq!(heat(79.9), Heat::Warm);
        assert_eq!(heat(HOT_FROM_C), Heat::Hot);
    }

    #[test]
    fn bar_fraction_is_clamped() {
        assert_eq!(bar_fraction(-5.0), 0.0);
        assert_eq!(bar_fraction(50.0), 0.5);
        assert_eq!(bar_fraction(250.0), 1.0);
    }
}
