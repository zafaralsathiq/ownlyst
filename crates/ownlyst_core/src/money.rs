use serde::{Deserialize, Serialize};

/// Exact integer minor units (e.g. paise for INR, cents for USD).
/// Never use floating-point arithmetic for monetary values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    /// Serialized as a JSON number for ergonomics in Rust; large values stay well
    /// within IEEE-754 safe integers (±9e15 paise ≈ ±₹90 trillion).
    pub amount_minor: i64,
    pub currency: String,
}

impl Money {
    pub const INR: &'static str = "INR";

    pub fn new(amount_minor: i64, currency: impl Into<String>) -> Self {
        Self {
            amount_minor,
            currency: currency.into(),
        }
    }

    pub fn inr(paise: i64) -> Self {
        Self::new(paise, Self::INR)
    }

    pub fn zero(currency: impl Into<String>) -> Self {
        Self::new(0, currency)
    }

    pub fn checked_add(&self, other: &Self) -> Result<Self, String> {
        if self.currency != other.currency {
            return Err(format!(
                "Cannot add mismatched currencies: {} and {}",
                self.currency, other.currency
            ));
        }
        self.amount_minor
            .checked_add(other.amount_minor)
            .map(|amount_minor| Self::new(amount_minor, self.currency.clone()))
            .ok_or_else(|| "Monetary overflow during addition.".to_string())
    }

    /// Multiply by `quantity_milli / 1000` (e.g. 1500 = 1.5 units) with half-up rounding.
    pub fn mul_qty_milli(&self, quantity_milli: i64) -> Result<Self, String> {
        let numerator = (self.amount_minor as i128) * (quantity_milli as i128);
        let rounded = div_round_half_up(numerator, 1_000)?;
        Ok(Self::new(rounded, self.currency.clone()))
    }

    /// Multiply by basis points (`bps / 10_000`, e.g. 1800 = 18%) with half-up rounding.
    pub fn mul_bps(&self, bps: i64) -> Result<Self, String> {
        let numerator = (self.amount_minor as i128) * (bps as i128);
        let rounded = div_round_half_up(numerator, 10_000)?;
        Ok(Self::new(rounded, self.currency.clone()))
    }

    /// Plain decimal string without currency symbol or grouping (e.g. `"1234.50"`),
    /// suitable for UPI URIs and machine-readable exports.
    pub fn to_plain_decimal(&self) -> String {
        let sign = if self.amount_minor < 0 { "-" } else { "" };
        let abs = self.amount_minor.unsigned_abs();
        let whole = abs / 100;
        let frac = abs % 100;
        format!("{sign}{whole}.{frac:02}")
    }

    /// Human-readable Indian/international formatted amount.
    pub fn format_display(&self) -> String {
        let sign = if self.amount_minor < 0 { "-" } else { "" };
        let abs = self.amount_minor.unsigned_abs();
        let whole = abs / 100;
        let frac = abs % 100;
        if self.currency == Self::INR {
            let grouped = group_indian_digits(whole);
            format!("{sign}₹{grouped}.{frac:02}")
        } else {
            let grouped = group_thousands(whole);
            format!("{sign}{} {grouped}.{frac:02}", self.currency)
        }
    }
}

fn div_round_half_up(numerator: i128, denominator: i128) -> Result<i64, String> {
    if denominator <= 0 {
        return Err("Denominator must be positive.".to_string());
    }
    let sign = if numerator < 0 { -1 } else { 1 };
    let abs_num = numerator.unsigned_abs();
    let denom = denominator as u128;
    let quotient = abs_num / denom;
    let remainder = abs_num % denom;
    let rounded = if remainder * 2 >= denom {
        quotient + 1
    } else {
        quotient
    };
    let signed = (rounded as i128) * sign;
    i64::try_from(signed).map_err(|_| "Monetary overflow after rounding.".to_string())
}

/// Indian numbering system grouping: last 3 digits, then groups of 2 (`12,34,567`).
fn group_indian_digits(value: u64) -> String {
    let digits = value.to_string();
    let len = digits.len();
    if len <= 3 {
        return digits;
    }
    let (prefix, last3) = digits.split_at(len - 3);
    let mut out = String::with_capacity(len + len / 2);
    let rem = prefix.len() % 2;
    if rem == 1 {
        out.push_str(&prefix[..1]);
        if prefix.len() > 1 {
            out.push(',');
        }
    }
    for (i, ch) in prefix[rem..].chars().enumerate() {
        if i > 0 && i % 2 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.push(',');
    out.push_str(last3);
    out
}

fn group_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_exact_gst_and_indian_format() {
        let unit = Money::inr(45_000); // ₹450.00
        let base = unit.mul_qty_milli(1_500).unwrap(); // ₹675.00
        assert_eq!(base.amount_minor, 67_500);
        let gst_18 = base.mul_bps(1_800).unwrap(); // ₹121.50
        assert_eq!(gst_18.amount_minor, 12_150);
        let total = base.checked_add(&gst_18).unwrap();
        assert_eq!(total.format_display(), "₹796.50");
        assert_eq!(Money::inr(12_345_678).format_display(), "₹1,23,456.78");
        assert_eq!(Money::inr(1_234_567_890).format_display(), "₹1,23,45,678.90");
    }

    #[test]
    fn rounds_half_up_on_odd_paise() {
        // ₹1.00 * 500 bps (5%) = 5 paise; ₹0.01 * 5000 bps (50%) = 0.5 -> 1 paisa
        assert_eq!(Money::inr(1).mul_bps(5_000).unwrap().amount_minor, 1);
        assert_eq!(Money::inr(1).mul_bps(4_999).unwrap().amount_minor, 0);
    }

    #[test]
    fn rejects_mismatched_currency_add() {
        let err = Money::inr(100)
            .checked_add(&Money::new(100, "USD"))
            .unwrap_err();
        assert!(err.contains("mismatched currencies"));
    }
}
