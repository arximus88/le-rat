//! A slider: a value between a minimum and a maximum, moved in steps.
//! Right and Up add a step, Left and Down take one away, Page Up and Page
//! Down move a big step, and Home and End jump to the ends. Values are
//! whole numbers at each step from the minimum, plus the maximum.

use crate::part::Part;
use crate::Key;
use ui::element::{BuildError, Element};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slider {
    min: i64,
    max: i64,
    step: i64,
    value: i64,
    disabled: bool,
}

impl Slider {
    /// A slider over `min..=max` moving by `step` (at least 1), with Page
    /// Up and Page Down moving ten steps, starting at `value` snapped into
    /// the range. A `max` below `min` is taken as `min`.
    pub fn new(min: i64, max: i64, step: i64, value: i64) -> Slider {
        let step = step.max(1);
        let mut slider =
            Slider { min, max: max.max(min), step, value: min, disabled: false };
        slider.set(value);
        slider
    }

    /// The same slider, disabled: keys do nothing.
    pub fn disabled(mut self, disabled: bool) -> Slider {
        self.disabled = disabled;
        self
    }

    pub fn value(&self) -> i64 {
        self.value
    }

    /// Sets the value, clamped into the range and snapped to the nearest
    /// stop (halves round up): stops are each step from the minimum, and
    /// the maximum. Returns the value kept.
    pub fn set(&mut self, value: i64) -> i64 {
        // Worked in i128 so the full i64 range cannot overflow.
        let (min, max, step) = (i128::from(self.min), i128::from(self.max), i128::from(self.step));
        let offset = i128::from(value.clamp(self.min, self.max)) - min;
        let below = offset - offset % step;
        // Above the last step on the grid, the maximum is the next stop.
        let above = (below + step).min(max - min);
        let nearer = if above - offset <= offset - below { above } else { below };
        self.value = i64::try_from(min + nearer).unwrap_or(self.max);
        self.value
    }

    /// Move by a number of stops, including a partial step to the maximum.
    fn step_by(&self, delta: i128) -> i64 {
        let (min, max, step) = (i128::from(self.min), i128::from(self.max), i128::from(self.step));
        let offset = i128::from(self.value) - min;
        // Round up so an off-grid maximum is counted as its own stop.
        let index = (offset + step - 1) / step;
        let next = min + (index + delta).max(0) * step;
        i64::try_from(next.min(max)).unwrap_or(self.max)
    }

    /// A key on the slider. Returns whether the value changed.
    pub fn key(&mut self, key: Key) -> bool {
        if self.disabled {
            return false;
        }
        let before = self.value;
        let to = match key {
            Key::Right | Key::Up => self.step_by(1),
            Key::Left | Key::Down => self.step_by(-1),
            Key::PageUp => self.step_by(10),
            Key::PageDown => self.step_by(-10),
            Key::Home => self.min,
            Key::End => self.max,
            _ => return false,
        };
        self.value = to;
        self.value != before
    }

    /// The slider, named `label`. `value_text`, when given, is what a
    /// screen reader says for the value ("40%", "Medium").
    pub fn view(&self, label: &str, value_text: Option<&str>) -> Result<Element, BuildError> {
        Part::new("div", "slider")
            .attr("role", "slider")
            .attr("tabindex", if self.disabled { "-1" } else { "0" })
            .attr("aria-label", label)
            .attr("aria-valuemin", self.min.to_string())
            .attr("aria-valuemax", self.max.to_string())
            .attr("aria-valuenow", self.value.to_string())
            .attr("aria-orientation", "horizontal")
            .attr_if(value_text.is_some(), "aria-valuetext", value_text.unwrap_or(""))
            .attr_if(self.disabled, "aria-disabled", "true")
            .build()
    }
}
