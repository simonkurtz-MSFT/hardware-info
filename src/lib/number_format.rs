//! Locale-aware display of numbers, independent of Windows and I/O.

/// Group and decimal separators from the user's Windows regional settings.
///
/// The grouping specification uses Windows' `LOCALE_SGROUPING` convention:
/// sizes are listed from right to left; a final zero repeats the preceding size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberFormat {
    thousands: String,
    decimal: String,
    groups: Vec<usize>,
    repeat: bool,
}

impl NumberFormat {
    /// Validates regional settings returned by Windows.
    ///
    /// Returns `None` for malformed grouping rules or unusable separators.
    pub fn new(thousands: &str, decimal: &str, grouping: &str) -> Option<Self> {
        if decimal.is_empty()
            || grouping.len() > 9
            || decimal
                .chars()
                .any(|c| c.is_control() || c.is_ascii_digit())
            || thousands
                .chars()
                .any(|c| c.is_control() || c.is_ascii_digit())
            || (!thousands.is_empty() && thousands == decimal)
        {
            return None;
        }
        let parts: Option<Vec<usize>> = grouping
            .split(';')
            .map(|part| {
                (part.len() == 1)
                    .then(|| part.as_bytes()[0])
                    .filter(u8::is_ascii_digit)
                    .map(|digit| usize::from(digit - b'0'))
            })
            .collect();
        let mut groups = parts?;
        let repeat = groups.last() == Some(&0);
        if repeat {
            groups.pop();
        }
        if groups.contains(&0) || (repeat && groups.is_empty() && grouping != "0") {
            return None;
        }
        Some(Self {
            thousands: thousands.into(),
            decimal: decimal.into(),
            groups,
            repeat,
        })
    }

    /// An ungrouped, dot-decimal format for explicitly reported failures.
    pub fn invariant() -> Self {
        Self {
            thousands: String::new(),
            decimal: ".".into(),
            groups: Vec::new(),
            repeat: false,
        }
    }

    /// Formats an integer without changing its value.
    pub fn integer(&self, number: impl Into<i128>) -> String {
        self.localize(&number.into().to_string())
    }

    /// Formats a decimal with the requested fixed number of fractional digits.
    pub fn fixed(&self, number: f64, places: usize) -> String {
        self.localize(&format!("{number:.places$}"))
    }

    fn localize(&self, number: &str) -> String {
        let (integer, fraction) = number.split_once('.').unwrap_or((number, ""));
        let (sign, digits) = integer
            .strip_prefix('-')
            .map_or(("", integer), |digits| ("-", digits));
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return number.to_owned();
        }
        let mut groups = Vec::new();
        let mut end = digits.len();
        let mut index = 0;
        while end > 0 {
            let size = self
                .groups
                .get(index)
                .copied()
                .or_else(|| self.repeat.then(|| self.groups.last().copied()).flatten());
            let Some(size) = size else { break };
            if end <= size {
                break;
            }
            groups.push(&digits[end - size..end]);
            end -= size;
            index += 1;
        }
        let mut result = String::from(sign);
        result.push_str(&digits[..end]);
        for group in groups.iter().rev() {
            result.push_str(&self.thousands);
            result.push_str(group);
        }
        if !fraction.is_empty() {
            result.push_str(&self.decimal);
            result.push_str(fraction);
        }
        result
    }
}

#[cfg(test)]
#[path = "tests/number_format.rs"]
mod tests;
