//! Shared modal number-input state (`KUiGetMoney` / `KUiGetString`) used across
//! chest money transfers, server number prompts, and attribute point allocation.

use crate::store_box_layout::MoneyMove;

/// What a [`NumberPrompt`] is asking a number for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberInputKind {
    /// Deposit or withdraw silver with the chest (`KUiGetMoney`).
    StoreMoney(MoneyMove),
    /// The server asks for a number (`Input` of the scripts). It needs no open chest.
    Ask,
    /// Click on a "+" of the status window, with the name of the attribute for `addstat`.
    Stat(&'static str),
}

impl NumberInputKind {
    pub fn needs_chest(self) -> bool {
        matches!(self, NumberInputKind::StoreMoney(_))
    }
}

/// The open number input box: it starts at 0 and never holds more than `max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberPrompt {
    pub kind: NumberInputKind,
    pub amount: i32,
    pub max: i32,
}

impl NumberPrompt {
    pub fn new(kind: NumberInputKind, max: i32) -> Self {
        Self { kind, amount: 0, max: max.max(0) }
    }

    pub fn store_money(kind: MoneyMove, max: i32) -> Self {
        Self::new(NumberInputKind::StoreMoney(kind), max)
    }

    pub fn ask(max: i32) -> Self {
        Self::new(NumberInputKind::Ask, max)
    }

    pub fn stat(stat: &'static str, max: i32) -> Self {
        Self::new(NumberInputKind::Stat(stat), max)
    }

    /// `OnCheckInput` after a typed digit.
    pub fn push_digit(&mut self, digit: u32) {
        let next = self.amount as i64 * 10 + digit as i64;
        self.amount = next.min(self.max as i64) as i32;
    }

    pub fn backspace(&mut self) {
        self.amount /= 10;
    }

    /// The command of "Xác nhận"; nothing for 0 (`KUiStoreBox::OnGetMoney`).
    pub fn command(&self) -> Option<String> {
        let verb = match self.kind {
            NumberInputKind::StoreMoney(MoneyMove::Deposit) => "box_deposit",
            NumberInputKind::StoreMoney(MoneyMove::Withdraw) => "box_withdraw",
            NumberInputKind::Ask => "dlg_number",
            NumberInputKind::Stat(stat) => &format!("addstat {stat}"),
        };
        (self.amount > 0).then(|| format!("{verb} {}", self.amount)).or_else(|| self.cancel_command())
    }

    /// The server waits for an answer only when it asked for the number.
    pub fn cancel_command(&self) -> Option<String> {
        (self.kind == NumberInputKind::Ask).then(|| "dialog_close".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_amount_starts_at_zero_and_stops_at_the_max() {
        let mut m = NumberPrompt::store_money(MoneyMove::Withdraw, 1234);
        assert_eq!((m.amount, m.command()), (0, None));
        for d in [0, 5, 6] {
            m.push_digit(d);
        }
        assert_eq!(m.amount, 56);
        m.backspace();
        assert_eq!(m.command().as_deref(), Some("box_withdraw 5"));
        for _ in 0..12 {
            m.push_digit(9);
        }
        assert_eq!(m.amount, 1234);

        let mut ask = NumberPrompt::ask(100);
        assert_eq!(ask.command().as_deref(), Some("dialog_close"));
        ask.push_digit(7);
        assert_eq!(ask.command().as_deref(), Some("dlg_number 7"));

        let mut stat = NumberPrompt::stat("dex", 30);
        assert_eq!((stat.command(), stat.cancel_command()), (None, None));
        [4, 5].into_iter().for_each(|d| stat.push_digit(d));
        assert_eq!(stat.command().as_deref(), Some("addstat dex 30"));

        let mut none = NumberPrompt::store_money(MoneyMove::Deposit, 0);
        none.push_digit(7);
        assert_eq!(none.command(), None);
        let mut all = NumberPrompt::store_money(MoneyMove::Deposit, i32::MAX);
        (0..12).for_each(|_| all.push_digit(9));
        assert_eq!(all.command(), Some(format!("box_deposit {}", i32::MAX)));
    }
}
