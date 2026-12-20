//! Pure window-placement validation and monitor/work-area fitting.

const MAX_SAVED_DIMENSION: i32 = 32_768;
const MIN_SUPPORTED_DPI: u32 = 48;
const MAX_SUPPORTED_DPI: u32 = 768;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedPlacement {
    pub bounds: Bounds,
    pub dpi: u32,
}

impl Bounds {
    pub fn from_edges(left: i32, top: i32, right: i32, bottom: i32) -> Option<Self> {
        let width = i64::from(right) - i64::from(left);
        let height = i64::from(bottom) - i64::from(top);
        let bounds = Self {
            x: left,
            y: top,
            width: i32::try_from(width).ok()?,
            height: i32::try_from(height).ok()?,
        };
        bounds.is_valid().then_some(bounds)
    }

    pub fn is_valid(self) -> bool {
        (1..=MAX_SAVED_DIMENSION).contains(&self.width)
            && (1..=MAX_SAVED_DIMENSION).contains(&self.height)
    }

    pub fn right(self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    pub fn bottom(self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }
}

impl WorkArea {
    pub fn is_valid(self) -> bool {
        self.right > self.left && self.bottom > self.top
    }

    fn width(self) -> Option<i32> {
        i32::try_from(i64::from(self.right) - i64::from(self.left))
            .ok()
            .filter(|width| *width > 0)
    }

    fn height(self) -> Option<i32> {
        i32::try_from(i64::from(self.bottom) - i64::from(self.top))
            .ok()
            .filter(|height| *height > 0)
    }
}

impl SavedPlacement {
    pub fn is_valid(self) -> bool {
        self.bounds.is_valid() && (MIN_SUPPORTED_DPI..=MAX_SUPPORTED_DPI).contains(&self.dpi)
    }
}

/// Chooses the monitor work area with the greatest overlap, or the nearest
/// work area when the saved rectangle is entirely off-screen.
pub fn nearest_work_area(bounds: Bounds, areas: &[WorkArea]) -> Option<WorkArea> {
    if !bounds.is_valid() {
        return None;
    }

    let mut best: Option<(WorkArea, i64, u128)> = None;
    for area in areas
        .iter()
        .copied()
        .filter(|area| area.is_valid() && area.width().is_some() && area.height().is_some())
    {
        let overlap_width = (bounds.right().min(i64::from(area.right))
            - i64::from(bounds.x).max(i64::from(area.left)))
        .max(0);
        let overlap_height = (bounds.bottom().min(i64::from(area.bottom))
            - i64::from(bounds.y).max(i64::from(area.top)))
        .max(0);
        let overlap = overlap_width * overlap_height;
        let horizontal_gap = (i64::from(bounds.x) - i64::from(area.right))
            .max(i64::from(area.left) - bounds.right())
            .max(0);
        let vertical_gap = (i64::from(bounds.y) - i64::from(area.bottom))
            .max(i64::from(area.top) - bounds.bottom())
            .max(0);
        let distance = (horizontal_gap as u128).pow(2) + (vertical_gap as u128).pow(2);

        match best {
            None => best = Some((area, overlap, distance)),
            Some((_, best_overlap, best_distance))
                if overlap > best_overlap
                    || (overlap == best_overlap && overlap == 0 && distance < best_distance) =>
            {
                best = Some((area, overlap, distance));
            }
            _ => {}
        }
    }
    best.map(|(area, _, _)| area)
}

/// Rescales the saved size uniformly for the current DPI, then fits the entire
/// window in the selected usable work area while preserving the minimum size
/// whenever that area can accommodate it.
pub fn fit_to_work_area(
    saved: SavedPlacement,
    area: WorkArea,
    current_dpi: u32,
    minimum_width: i32,
    minimum_height: i32,
) -> Option<Bounds> {
    if !saved.is_valid()
        || !area.is_valid()
        || !(MIN_SUPPORTED_DPI..=MAX_SUPPORTED_DPI).contains(&current_dpi)
    {
        return None;
    }

    let area_width = area.width()?;
    let area_height = area.height()?;
    let minimum_width = minimum_width.max(1).min(area_width);
    let minimum_height = minimum_height.max(1).min(area_height);
    let width = scale_dimension(saved.bounds.width, current_dpi, saved.dpi)?
        .clamp(minimum_width, area_width);
    let height = scale_dimension(saved.bounds.height, current_dpi, saved.dpi)?
        .clamp(minimum_height, area_height);
    let max_x = i64::from(area.right) - i64::from(width);
    let max_y = i64::from(area.bottom) - i64::from(height);

    Some(Bounds {
        x: i64::from(saved.bounds.x)
            .clamp(i64::from(area.left), max_x)
            .try_into()
            .ok()?,
        y: i64::from(saved.bounds.y)
            .clamp(i64::from(area.top), max_y)
            .try_into()
            .ok()?,
        width,
        height,
    })
}

pub fn should_save(visible: bool, minimized: bool, maximized: bool) -> bool {
    visible && !minimized && !maximized
}

fn scale_dimension(value: i32, to_dpi: u32, from_dpi: u32) -> Option<i32> {
    let scaled =
        (i64::from(value) * i64::from(to_dpi) + i64::from(from_dpi) / 2) / i64::from(from_dpi);
    i32::try_from(scaled)
        .ok()
        .map(|scaled| scaled.clamp(1, MAX_SAVED_DIMENSION))
}

#[cfg(test)]
#[path = "tests/placement.rs"]
mod tests;
