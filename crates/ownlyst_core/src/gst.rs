use crate::money::Money;
use serde::{Deserialize, Serialize};

/// Whether a GST supply is intra-state (CGST + SGST) or inter-state (IGST).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplyType {
    IntraState,
    InterState,
}

/// Primary tax scheme on each line item. India GST is the default v1 regime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaxScheme {
    GstIndia {
        hsn_sac: String,
        /// Total GST slab in basis points (e.g. 500 = 5%, 1200 = 12%, 1800 = 18%, 2800 = 28%).
        slab_bps: i64,
        cgst_bps: i64,
        sgst_bps: i64,
        igst_bps: i64,
        #[serde(default)]
        cess_bps: i64,
        #[serde(default)]
        reverse_charge: bool,
    },
    Flat {
        rate_bps: i64,
        label: String,
    },
    Vat {
        rate_bps: i64,
        #[serde(default)]
        reverse_charge: bool,
    },
    None,
}

impl TaxScheme {
    /// Construct an India GST tax scheme with exact CGST/SGST or IGST split.
    pub fn gst_india(hsn_sac: impl Into<String>, slab_bps: i64, supply: SupplyType) -> Self {
        let (cgst_bps, sgst_bps, igst_bps) = match supply {
            SupplyType::IntraState => {
                let half = slab_bps / 2;
                (half, slab_bps - half, 0)
            }
            SupplyType::InterState => (0, 0, slab_bps),
        };
        Self::GstIndia {
            hsn_sac: hsn_sac.into(),
            slab_bps,
            cgst_bps,
            sgst_bps,
            igst_bps,
            cess_bps: 0,
            reverse_charge: false,
        }
    }
}

const GSTIN_ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

fn char_to_code(ch: u8) -> Option<u32> {
    GSTIN_ALPHABET.iter().position(|&c| c == ch).map(|p| p as u32)
}

/// Extract the 2-digit GST state code prefix if the GSTIN starts with ASCII digits.
pub fn gstin_state_code(gstin: &str) -> Option<&str> {
    let trimmed = gstin.trim();
    if trimmed.len() >= 2 && trimmed.as_bytes()[..2].iter().all(|b| b.is_ascii_digit()) {
        Some(&trimmed[..2])
    } else {
        None
    }
}

/// Derive intra-state vs inter-state supply from seller state code and place of supply.
pub fn determine_supply_type(seller_state_code: &str, place_of_supply: &str) -> SupplyType {
    if seller_state_code.trim() == place_of_supply.trim() {
        SupplyType::IntraState
    } else {
        SupplyType::InterState
    }
}

/// Compute the official mod-36 GSTIN check character for a 14-character prefix.
pub fn gstin_check_char(prefix14: &str) -> Option<char> {
    let upper = prefix14.trim().to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() != 14 {
        return None;
    }
    let mut sum = 0u32;
    for (idx, &b) in bytes.iter().enumerate() {
        let code = char_to_code(b)?;
        let factor = if idx % 2 == 0 { 1 } else { 2 };
        let product = code * factor;
        sum += (product / 36) + (product % 36);
    }
    let check_code = (36 - (sum % 36)) % 36;
    Some(GSTIN_ALPHABET[check_code as usize] as char)
}

/// Validate a 15-character Indian GSTIN (structure + mod-36 check digit).
pub fn validate_gstin(gstin: &str) -> Result<(), String> {
    let upper = gstin.trim().to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() != 15 {
        return Err("GSTIN must be exactly 15 characters.".to_string());
    }
    // Format: 2 digits (state) + 5 letters + 4 digits + 1 letter (PAN) + 1 alnum (entity) + 'Z' + 1 check
    if !bytes[0..2].iter().all(|b| b.is_ascii_digit())
        || !bytes[2..7].iter().all(|b| b.is_ascii_uppercase())
        || !bytes[7..11].iter().all(|b| b.is_ascii_digit())
        || !bytes[11].is_ascii_uppercase()
        || !bytes[12].is_ascii_alphanumeric()
        || bytes[13] != b'Z'
        || !bytes[14].is_ascii_alphanumeric()
    {
        return Err("GSTIN does not match the official 15-character pattern.".to_string());
    }
    let expected = gstin_check_char(&upper[..14])
        .ok_or_else(|| "GSTIN contains invalid characters.".to_string())?;
    let actual = bytes[14] as char;
    if expected != actual {
        return Err(format!(
            "GSTIN check digit mismatch: expected '{expected}', got '{actual}'."
        ));
    }
    Ok(())
}

/// Build an RFC-3986 percent-encoded `upi://pay` URI for instant India GST invoice QR codes.
pub fn upi_payment_uri(
    vpa: &str,
    payee_name: &str,
    note: &str,
    amount: &Money,
) -> Result<String, String> {
    let vpa = vpa.trim();
    if !vpa.contains('@') || vpa.len() < 5 {
        return Err("Invalid UPI VPA (expected format name@bank).".to_string());
    }
    if amount.currency != Money::INR {
        return Err("UPI payments require INR currency.".to_string());
    }
    if amount.amount_minor <= 0 {
        return Err("UPI payment amount must be positive.".to_string());
    }
    Ok(format!(
        "upi://pay?pa={}&pn={}&tn={}&am={}&cu=INR",
        encode_query_value(vpa),
        encode_query_value(payee_name.trim()),
        encode_query_value(note.trim()),
        amount.to_plain_decimal()
    ))
}

fn encode_query_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'@' => {
                out.push(byte as char);
            }
            _ => {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_real_gstin_checksum() {
        // Compute a syntactically valid GSTIN with exact mod-36 check digit.
        let prefix = "27AABCU9603R1Z";
        let check = gstin_check_char(prefix).unwrap();
        let valid = format!("{prefix}{check}");
        assert!(validate_gstin(&valid).is_ok());
        assert_eq!(gstin_state_code(&valid), Some("27"));

        let bad_char = if check == '0' { '1' } else { '0' };
        let invalid = format!("{prefix}{bad_char}");
        assert!(validate_gstin(&invalid).is_err());
    }

    #[test]
    fn splits_intra_vs_inter_state_gst() {
        assert_eq!(determine_supply_type("27", "27"), SupplyType::IntraState);
        assert_eq!(determine_supply_type("27", "29"), SupplyType::InterState);

        match TaxScheme::gst_india("998314", 1_800, SupplyType::IntraState) {
            TaxScheme::GstIndia {
                cgst_bps,
                sgst_bps,
                igst_bps,
                ..
            } => {
                assert_eq!((cgst_bps, sgst_bps, igst_bps), (900, 900, 0));
            }
            _ => panic!("expected GstIndia"),
        }

        match TaxScheme::gst_india("998314", 1_800, SupplyType::InterState) {
            TaxScheme::GstIndia {
                cgst_bps,
                sgst_bps,
                igst_bps,
                ..
            } => {
                assert_eq!((cgst_bps, sgst_bps, igst_bps), (0, 0, 1_800));
            }
            _ => panic!("expected GstIndia"),
        }
    }

    #[test]
    fn builds_upi_uri() {
        let uri = upi_payment_uri(
            "studio@icici",
            "Northwind Studio",
            "INV-2026-0042",
            &Money::inr(118_000),
        )
        .unwrap();
        assert_eq!(
            uri,
            "upi://pay?pa=studio@icici&pn=Northwind%20Studio&tn=INV-2026-0042&am=1180.00&cu=INR"
        );
    }
}
