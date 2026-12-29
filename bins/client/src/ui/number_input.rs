//! Pure modal number-input state (`KUiGetMoney` / `KUiGetString`).

/// Pure numeric input box state: starts at `0` and never holds more than `max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberInput {
    pub amount: i32,
    pub max: i32,
}

impl NumberInput {
    pub fn new(max: i32) -> Self {
        Self { amount: 0, max: max.max(0) }
    }

    /// `OnCheckInput` after a typed digit.
    pub fn push_digit(&mut self, digit: u32) {
        let next = self.amount as i64 * 10 + digit as i64;
        self.amount = next.min(self.max as i64) as i32;
    }

    pub fn backspace(&mut self) {
        self.amount /= 10;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_amount_starts_at_zero_and_stops_at_the_max() {
        let mut m = NumberInput::new(1234);
        assert_eq!(m.amount, 0);
        for d in [0, 5, 6] {
            m.push_digit(d);
        }
        assert_eq!(m.amount, 56);
        m.backspace();
        assert_eq!(m.amount, 5);
        for _ in 0..12 {
            m.push_digit(9);
        }
        assert_eq!(m.amount, 1234);

        let mut none = NumberInput::new(-5);
        none.push_digit(7);
        assert_eq!(none.amount, 0);

        let mut all = NumberInput::new(i32::MAX);
        (0..12).for_each(|_| all.push_digit(9));
        assert_eq!(all.amount, i32::MAX);
    }
}
