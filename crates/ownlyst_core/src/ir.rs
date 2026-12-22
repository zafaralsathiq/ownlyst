use crate::gst::{validate_gstin, TaxScheme};
use crate::money::Money;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExtractionMethod {
    TextLayer,
    Ocr,
    LayoutNet,
    User,
}

/// Source-page provenance linking any extracted field back to its bounding box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldProvenance {
    pub source_blob_hash: String,
    pub page: u32,
    /// Normalized [x0, y0, x1, y1] in [0, 1] top-left page coordinates.
    pub bbox: [f32; 4],
    pub confidence: f32,
    pub method: ExtractionMethod,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tracked<T> {
    pub value: T,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<FieldProvenance>,
}

impl<T> Tracked<T> {
    pub fn plain(value: T) -> Self {
        Self {
            value,
            provenance: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Invoice,
    Receipt,
    Quote,
    PurchaseOrder,
    CreditNote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStatus {
    Inbox,
    Draft,
    Issued,
    Paid,
    Void,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Party {
    pub id: String,
    pub name: Tracked<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gstin: Option<Tracked<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_code: Option<String>,
    pub address: Tracked<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineItem {
    pub id: String,
    pub description: Tracked<String>,
    /// Fixed-point quantity in thousandths (e.g. 1500 = 1.5 units).
    pub quantity_milli: i64,
    pub unit_price: Tracked<Money>,
    pub tax: TaxScheme,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentInfo {
    pub uri: String,
    pub format: String, // "upi" | "sepa" | "url"
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxBreakdownLine {
    pub label: String,
    pub amount: Money,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentTotals {
    pub subtotal: Money,
    pub tax_total: Money,
    pub grand_total: Money,
    pub tax_breakdown: Vec<TaxBreakdownLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentIR {
    pub id: String,
    pub revision: u32,
    pub kind: DocumentKind,
    pub status: DocumentStatus,
    pub currency: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_of_supply: Option<String>,
    pub number: Tracked<String>,
    pub issue_date: Tracked<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<Tracked<String>>,
    pub seller: Party,
    pub buyer: Party,
    pub items: Vec<LineItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment: Option<PaymentInfo>,
    #[serde(default)]
    pub source_blob_hashes: Vec<String>,
}

impl DocumentIR {
    /// Validate invariants before saving, issuing, or compiling a document.
    pub fn validate(&self) -> Result<(), String> {
        if self.seller.name.value.trim().is_empty() {
            return Err("Seller name is required.".to_string());
        }
        if self.buyer.name.value.trim().is_empty() {
            return Err("Buyer name is required.".to_string());
        }
        if let Some(gstin) = &self.seller.gstin {
            if !gstin.value.trim().is_empty() {
                validate_gstin(&gstin.value).map_err(|e| format!("Seller {e}"))?;
            }
        }
        if let Some(gstin) = &self.buyer.gstin {
            if !gstin.value.trim().is_empty() {
                validate_gstin(&gstin.value).map_err(|e| format!("Buyer {e}"))?;
            }
        }
        if self.items.is_empty() {
            return Err("A document needs at least one line item.".to_string());
        }
        for (idx, item) in self.items.iter().enumerate() {
            if item.description.value.trim().is_empty() {
                return Err(format!("Line {} has no description.", idx + 1));
            }
            if item.quantity_milli < 0 {
                return Err(format!("Line {} has a negative quantity.", idx + 1));
            }
            if item.unit_price.value.amount_minor < 0 {
                return Err(format!("Line {} has a negative unit price.", idx + 1));
            }
            if item.unit_price.value.currency != self.currency {
                return Err(format!(
                    "Line {} currency ({}) does not match document currency ({}).",
                    idx + 1,
                    item.unit_price.value.currency,
                    self.currency
                ));
            }
        }
        Ok(())
    }

    /// Compute exact minor-unit subtotal, per-component tax breakdown, and grand total.
    pub fn compute_totals(&self) -> Result<DocumentTotals, String> {
        self.validate()?;
        let mut subtotal = Money::zero(&self.currency);
        let mut tax_total = Money::zero(&self.currency);
        let mut buckets: BTreeMap<String, i64> = BTreeMap::new();

        let mut add_tax = |label: String, tax_amount: Money| -> Result<(), String> {
            if tax_amount.amount_minor == 0 {
                return Ok(());
            }
            tax_total = tax_total.checked_add(&tax_amount)?;
            let entry = buckets.entry(label).or_insert(0);
            *entry = entry
                .checked_add(tax_amount.amount_minor)
                .ok_or_else(|| "Tax bucket overflow.".to_string())?;
            Ok(())
        };

        for item in &self.items {
            let line_base = item.unit_price.value.mul_qty_milli(item.quantity_milli)?;
            subtotal = subtotal.checked_add(&line_base)?;

            match &item.tax {
                TaxScheme::GstIndia {
                    cgst_bps,
                    sgst_bps,
                    igst_bps,
                    cess_bps,
                    reverse_charge,
                    ..
                } => {
                    if *reverse_charge {
                        continue;
                    }
                    if *cgst_bps > 0 {
                        add_tax(
                            format!("CGST {}%", format_bps(*cgst_bps)),
                            line_base.mul_bps(*cgst_bps)?,
                        )?;
                    }
                    if *sgst_bps > 0 {
                        add_tax(
                            format!("SGST {}%", format_bps(*sgst_bps)),
                            line_base.mul_bps(*sgst_bps)?,
                        )?;
                    }
                    if *igst_bps > 0 {
                        add_tax(
                            format!("IGST {}%", format_bps(*igst_bps)),
                            line_base.mul_bps(*igst_bps)?,
                        )?;
                    }
                    if *cess_bps > 0 {
                        add_tax(
                            format!("Cess {}%", format_bps(*cess_bps)),
                            line_base.mul_bps(*cess_bps)?,
                        )?;
                    }
                }
                TaxScheme::Flat { rate_bps, label } => {
                    add_tax(label.clone(), line_base.mul_bps(*rate_bps)?)?;
                }
                TaxScheme::Vat {
                    rate_bps,
                    reverse_charge,
                } => {
                    if !reverse_charge {
                        add_tax(
                            format!("VAT {}%", format_bps(*rate_bps)),
                            line_base.mul_bps(*rate_bps)?,
                        )?;
                    }
                }
                TaxScheme::None => {}
            }
        }

        let grand_total = subtotal.checked_add(&tax_total)?;
        let tax_breakdown = buckets
            .into_iter()
            .map(|(label, amount_minor)| TaxBreakdownLine {
                label,
                amount: Money::new(amount_minor, &self.currency),
            })
            .collect();

        Ok(DocumentTotals {
            subtotal,
            tax_total,
            grand_total,
            tax_breakdown,
        })
    }
}

fn format_bps(bps: i64) -> String {
    let whole = bps / 100;
    let frac = (bps % 100).abs();
    if frac == 0 {
        format!("{whole}")
    } else if frac % 10 == 0 {
        format!("{whole}.{}", frac / 10)
    } else {
        format!("{whole}.{frac:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gst::{gstin_check_char, SupplyType};

    fn valid_gstin(prefix: &str) -> String {
        format!("{prefix}{}", gstin_check_char(prefix).unwrap())
    }

    fn sample_gst_invoice(supply: SupplyType) -> DocumentIR {
        DocumentIR {
            id: "doc_1".into(),
            revision: 1,
            kind: DocumentKind::Invoice,
            status: DocumentStatus::Draft,
            currency: "INR".into(),
            place_of_supply: Some(if supply == SupplyType::IntraState {
                "27".into()
            } else {
                "29".into()
            }),
            number: Tracked::plain("INV/26-27/0042".into()),
            issue_date: Tracked::plain("2026-12-22".into()),
            due_date: Some(Tracked::plain("2027-01-21".into())),
            seller: Party {
                id: "seller_1".into(),
                name: Tracked::plain("Northwind Studio LLP".into()),
                gstin: Some(Tracked::plain(valid_gstin("27AABCU9603R1Z"))),
                state_code: Some("27".into()),
                address: Tracked::plain("Mumbai, Maharashtra".into()),
            },
            buyer: Party {
                id: "buyer_1".into(),
                name: Tracked::plain("Acme Retail Pvt Ltd".into()),
                gstin: Some(Tracked::plain(valid_gstin("29AABCA1234F1Z"))),
                state_code: Some("29".into()),
                address: Tracked::plain("Bengaluru, Karnataka".into()),
            },
            items: vec![LineItem {
                id: "item_1".into(),
                description: Tracked::plain("Design system audit".into()),
                quantity_milli: 2_000,
                unit_price: Tracked::plain(Money::inr(500_000)), // ₹5,000.00 each
                tax: TaxScheme::gst_india("998314", 1_800, supply),
            }],
            notes: Some("Payment due within 30 days.".into()),
            payment: None,
            source_blob_hashes: vec![],
        }
    }

    #[test]
    fn computes_intra_state_cgst_sgst_totals() {
        let doc = sample_gst_invoice(SupplyType::IntraState);
        let totals = doc.compute_totals().unwrap();
        assert_eq!(totals.subtotal.amount_minor, 1_000_000); // ₹10,000.00
        assert_eq!(totals.tax_total.amount_minor, 180_000); // ₹1,800.00
        assert_eq!(totals.grand_total.amount_minor, 1_180_000); // ₹11,800.00
        assert_eq!(totals.tax_breakdown.len(), 2);
        assert_eq!(totals.tax_breakdown[0].label, "CGST 9%");
        assert_eq!(totals.tax_breakdown[1].label, "SGST 9%");
    }

    #[test]
    fn computes_inter_state_igst_totals() {
        let doc = sample_gst_invoice(SupplyType::InterState);
        let totals = doc.compute_totals().unwrap();
        assert_eq!(totals.grand_total.amount_minor, 1_180_000);
        assert_eq!(totals.tax_breakdown.len(), 1);
        assert_eq!(totals.tax_breakdown[0].label, "IGST 18%");
    }
}
