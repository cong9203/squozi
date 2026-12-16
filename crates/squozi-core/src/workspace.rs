use serde::{Deserialize, Serialize};

/// Default logical width of the Queue pane inside Card 1 (`docs/DESIGN_SYSTEM.md`).
pub const DEFAULT_QUEUE_WIDTH: f32 = 276.0;
/// Minimum logical width of the Queue pane inside Card 1.
pub const MIN_QUEUE_WIDTH: f32 = 228.0;
/// Maximum logical width of the Queue pane inside Card 1.
pub const MAX_QUEUE_WIDTH: f32 = 400.0;

/// Display density mode for the Queue list inside Card 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum QueueViewMode {
    #[default]
    Card,
    Compact,
}

impl QueueViewMode {
    /// Converts from a 0-based segmented control index (`0 = Card`, `1 = Compact`).
    #[must_use]
    pub const fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Compact,
            _ => Self::Card,
        }
    }

    /// Converts to a 0-based segmented control index.
    #[must_use]
    pub const fn to_index(self) -> i32 {
        match self {
            Self::Card => 0,
            Self::Compact => 1,
        }
    }
}

/// Visibility state of the Queue and Preview sub-panes inside Card 1.
///
/// Invariant: Queue and Preview can NEVER both be collapsed simultaneously.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspacePanelState {
    queue_visible: bool,
    preview_visible: bool,
}

impl Default for WorkspacePanelState {
    fn default() -> Self {
        Self::both_visible()
    }
}

impl WorkspacePanelState {
    /// Creates a state with both Queue and Preview visible.
    #[must_use]
    pub const fn both_visible() -> Self {
        Self {
            queue_visible: true,
            preview_visible: true,
        }
    }

    #[must_use]
    pub const fn queue_visible(self) -> bool {
        self.queue_visible
    }

    #[must_use]
    pub const fn preview_visible(self) -> bool {
        self.preview_visible
    }

    /// Toggles Queue visibility. Blocked (returns `false`) if Preview is already hidden.
    pub fn toggle_queue(&mut self) -> bool {
        if self.queue_visible && !self.preview_visible {
            return false;
        }
        self.queue_visible = !self.queue_visible;
        true
    }

    /// Toggles Preview visibility. Blocked (returns `false`) if Queue is already hidden.
    pub fn toggle_preview(&mut self) -> bool {
        if self.preview_visible && !self.queue_visible {
            return false;
        }
        self.preview_visible = !self.preview_visible;
        true
    }

    /// Clamps a requested Queue pane width into the valid `[228px, 400px]` range.
    #[must_use]
    pub fn clamp_queue_width(width: f32) -> f32 {
        if !width.is_finite() {
            return DEFAULT_QUEUE_WIDTH;
        }
        width.clamp(MIN_QUEUE_WIDTH, MAX_QUEUE_WIDTH)
    }
}

/// Computes an aspect-preserving `Fit` zoom scale for an image inside the inner Preview stage card.
///
/// Guards against degenerate, zero, negative, or non-finite inputs so layout math never panics
/// or produces `0` / `NaN`.
#[must_use]
pub fn compute_preview_fit_scale(
    stage_w: f32,
    stage_h: f32,
    img_w: f32,
    img_h: f32,
    pad_x: f32,
    pad_y: f32,
) -> f32 {
    if !stage_w.is_finite()
        || !stage_h.is_finite()
        || !img_w.is_finite()
        || !img_h.is_finite()
        || !pad_x.is_finite()
        || !pad_y.is_finite()
        || img_w <= 0.0
        || img_h <= 0.0
        || stage_w <= 0.0
        || stage_h <= 0.0
    {
        return 0.05;
    }

    let avail_w = (stage_w - pad_x.max(0.0)).max(1.0);
    let avail_h = (stage_h - pad_y.max(0.0)).max(1.0);
    (avail_w / img_w).min(avail_h / img_h).clamp(0.05, 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_state_blocks_collapsing_both_panels() {
        let mut state = WorkspacePanelState::default();
        assert!(state.queue_visible());
        assert!(state.preview_visible());

        // Collapse Preview -> allowed.
        assert!(state.toggle_preview());
        assert!(state.queue_visible());
        assert!(!state.preview_visible());

        // Attempt to collapse Queue while Preview is hidden -> blocked.
        assert!(!state.toggle_queue());
        assert!(state.queue_visible());
        assert!(!state.preview_visible());

        // Restore Preview -> allowed.
        assert!(state.toggle_preview());
        assert!(state.queue_visible());
        assert!(state.preview_visible());

        // Collapse Queue -> allowed.
        assert!(state.toggle_queue());
        assert!(!state.queue_visible());
        assert!(state.preview_visible());

        // Attempt to collapse Preview while Queue is hidden -> blocked.
        assert!(!state.toggle_preview());
        assert!(!state.queue_visible());
        assert!(state.preview_visible());

        // Clamp bounds check.
        assert_eq!(
            WorkspacePanelState::clamp_queue_width(120.0),
            MIN_QUEUE_WIDTH
        );
        assert_eq!(
            WorkspacePanelState::clamp_queue_width(600.0),
            MAX_QUEUE_WIDTH
        );
        assert_eq!(
            WorkspacePanelState::clamp_queue_width(f32::NAN),
            DEFAULT_QUEUE_WIDTH
        );
    }

    #[test]
    fn queue_view_mode_toggle_and_indexing() {
        assert_eq!(QueueViewMode::default(), QueueViewMode::Card);
        assert_eq!(QueueViewMode::Card.to_index(), 0);
        assert_eq!(QueueViewMode::Compact.to_index(), 1);
        assert_eq!(QueueViewMode::from_index(0), QueueViewMode::Card);
        assert_eq!(QueueViewMode::from_index(1), QueueViewMode::Compact);
        assert_eq!(QueueViewMode::from_index(99), QueueViewMode::Card);
    }

    #[test]
    fn preview_fit_scale_math() {
        // Landscape 960x640 inside 560x580 inner stage with (24, 88) inset padding:
        // avail = (536, 492) -> min(536/960, 492/640) = 0.5583...
        let landscape = compute_preview_fit_scale(560.0, 580.0, 960.0, 640.0, 24.0, 88.0);
        assert!((landscape - (536.0 / 960.0)).abs() < 1e-4);
        assert!(landscape * 960.0 <= 536.5);
        assert!(landscape * 640.0 <= 492.5);

        // Portrait 640x960 inside same stage -> height-constrained: 492/960 = 0.5125
        let portrait = compute_preview_fit_scale(560.0, 580.0, 640.0, 960.0, 24.0, 88.0);
        assert!((portrait - (492.0 / 960.0)).abs() < 1e-4);

        // Degenerate / tiny / NaN / zero dimensions clamp cleanly without panicking.
        assert_eq!(
            compute_preview_fit_scale(0.0, 0.0, 960.0, 640.0, 24.0, 88.0),
            0.05
        );
        assert_eq!(
            compute_preview_fit_scale(f32::NAN, 400.0, 960.0, 640.0, 24.0, 88.0),
            0.05
        );
        assert_eq!(
            compute_preview_fit_scale(300.0, 300.0, 0.0, 640.0, 24.0, 88.0),
            0.05
        );
        assert_eq!(
            compute_preview_fit_scale(10.0, 10.0, 960.0, 640.0, 24.0, 88.0),
            0.05
        );
    }
}
