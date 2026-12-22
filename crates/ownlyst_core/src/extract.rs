//! Deterministic `PageGraph -> Draft DocumentIR` extractor for India GST invoices.
//!
//! Pure Rust with zero regex crate overhead so the WASM binary stays minimal.
//! Every extracted field carries `FieldProvenance` pointing back to its source
//! page and normalized bounding box `[x0, y0, x1, y1]`.

use crate::gst::{determine_supply_type, gstin_state_code, validate_gstin, SupplyType, TaxScheme};
use crate::ir::{
    DocumentIR, DocumentKind, DocumentStatus, ExtractionMethod, FieldProvenance, LineItem, Party,
    Tracked,
};
use crate::money::Money;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct PageGraphSpan {
    pub index: usize,
    pub text: String,
    pub bbox: [f32; 4],
    #[serde(default)]
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PageGraphCell {
    pub text: String,
    #[serde(default)]
    pub bbox: Option<[f32; 4]>,
    #[serde(default, rename = "spanIndices")]
    pub span_indices: Vec<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PageGraphBlock {
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub header: Option<Vec<PageGraphCell>>,
    #[serde(default)]
    pub rows: Option<Vec<Vec<PageGraphCell>>>,
    #[serde(default)]
    pub bbox: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PageGraphPage {
    pub page: u32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub spans: Vec<PageGraphSpan>,
    #[serde(default)]
    pub blocks: Vec<PageGraphBlock>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractionResult {
    pub draft: DocumentIR,
    pub warnings: Vec<String>,
    pub extracted_fields: u32,
}

fn make_provenance(
    blob_hash: &str,
    page: u32,
    bbox: [f32; 4],
    confidence: Option<f32>,
) -> FieldProvenance {
    FieldProvenance {
        source_blob_hash: blob_hash.to_string(),
        page,
        bbox,
        confidence: confidence.unwrap_or(1.0),
        method: if confidence.is_some() {
            ExtractionMethod::Ocr
        } else {
            ExtractionMethod::TextLayer
        },
    }
}

fn find_gstin_candidates(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    if bytes.len() < 15 {
        return found;
    }
    for i in 0..=bytes.len() - 15 {
        let slice = &text[i..i + 15];
        if !slice.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        // Ensure token boundaries so we don't slice inside a longer alphanumeric run.
        let left_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let right_ok = i + 15 == bytes.len() || !bytes[i + 15].is_ascii_alphanumeric();
        if left_ok && right_ok && validate_gstin(slice).is_ok() {
            let upper = slice.to_ascii_uppercase();
            if !found.contains(&upper) {
                found.push(upper);
            }
        }
    }
    found
}

fn extract_after_label<'a>(text: &'a str, labels: &[&str]) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    for label in labels {
        if let Some(pos) = lower.find(label) {
            let rest = text[pos + label.len()..].trim_start_matches([':', '#', ' ', '\t', '-']);
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn extract_iso_date(text: &str) -> Option<String> {
    let tokens: Vec<&str> = text
        .split(|c: char| !(c.is_ascii_digit() || c == '-' || c == '/'))
        .filter(|t| t.len() >= 8 && t.len() <= 10)
        .collect();
    for token in tokens {
        let parts: Vec<&str> = token.split(['-', '/']).collect();
        if parts.len() != 3 {
            continue;
        }
        if parts[0].len() == 4 && parts[1].len() <= 2 && parts[2].len() <= 2 {
            if let (Ok(y), Ok(m), Ok(d)) = (
                parts[0].parse::<u32>(),
                parts[1].parse::<u32>(),
                parts[2].parse::<u32>(),
            ) {
                if (1990..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
                    return Some(format!("{y:04}-{m:02}-{d:02}"));
                }
            }
        } else if parts[2].len() == 4 && parts[0].len() <= 2 && parts[1].len() <= 2 {
            if let (Ok(d), Ok(m), Ok(y)) = (
                parts[0].parse::<u32>(),
                parts[1].parse::<u32>(),
                parts[2].parse::<u32>(),
            ) {
                if (1990..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
                    return Some(format!("{y:04}-{m:02}-{d:02}"));
                }
            }
        }
    }
    None
}

/// Parse a currency-ish string (e.g. `"₹1,250.50"`, `"1250"`) into integer paise.
fn parse_paise(raw: &str) -> Option<i64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let val: f64 = cleaned.parse().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    Some((val * 100.0).round() as i64)
}

/// Parse a quantity string (e.g. `"2"`, `"1.5"`) into milli-units (`1500`).
fn parse_qty_milli(raw: &str) -> Option<i64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let val: f64 = cleaned.parse().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    Some((val * 1000.0).round() as i64)
}

/// Parse a GST slab string (e.g. `"18%"`, `"9"` -> 900 bps).
fn parse_bps(raw: &str) -> Option<i64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let val: f64 = cleaned.parse().ok()?;
    if !val.is_finite() || !(0.0..=100.0).contains(&val) {
        return None;
    }
    Some((val * 100.0).round() as i64)
}

struct TableCols {
    desc: Option<usize>,
    hsn: Option<usize>,
    qty: Option<usize>,
    rate: Option<usize>,
    tax: Option<usize>,
}

fn match_header_cols(header: &[PageGraphCell]) -> TableCols {
    let mut cols = TableCols {
        desc: None,
        hsn: None,
        qty: None,
        rate: None,
        tax: None,
    };
    for (idx, cell) in header.iter().enumerate() {
        let lower = cell.text.to_ascii_lowercase();
        if cols.desc.is_none()
            && (lower.contains("description") || lower.contains("item") || lower.contains("particular"))
        {
            cols.desc = Some(idx);
        } else if cols.hsn.is_none() && (lower.contains("hsn") || lower.contains("sac")) {
            cols.hsn = Some(idx);
        } else if cols.qty.is_none() && (lower.contains("qty") || lower.contains("quantity")) {
            cols.qty = Some(idx);
        } else if cols.rate.is_none()
            && (lower.contains("rate") || lower.contains("price") || lower.contains("unit"))
        {
            cols.rate = Some(idx);
        } else if cols.tax.is_none() && (lower.contains("gst") || lower.contains("tax")) {
            cols.tax = Some(idx);
        }
    }
    cols
}

/// Deterministically extract a draft India GST `DocumentIR` from parsed `PageGraph` pages.
pub fn extract_draft_from_page_graph(
    pages: &[PageGraphPage],
    source_blob_hash: &str,
) -> ExtractionResult {
    let mut warnings = Vec::new();
    let mut extracted_fields = 0u32;

    let mut gstins: Vec<(String, FieldProvenance)> = Vec::new();
    let mut inv_number: Option<Tracked<String>> = None;
    let mut issue_date: Option<Tracked<String>> = None;
    let mut due_date: Option<Tracked<String>> = None;
    let mut items: Vec<LineItem> = Vec::new();

    for page in pages {
        for (i, span) in page.spans.iter().enumerate() {
            let prov = make_provenance(source_blob_hash, page.page, span.bbox, span.confidence);

            // 1. GSTINs (checksum-validated).
            for g in find_gstin_candidates(&span.text) {
                if !gstins.iter().any(|(existing, _)| existing == &g) {
                    gstins.push((g, prov.clone()));
                }
            }

            // 2. Invoice number.
            if inv_number.is_none() {
                let candidate = extract_after_label(
                    &span.text,
                    &["invoice no", "inv no", "invoice #", "bill no", "invoice number"],
                );
                if let Some(rest) = candidate {
                    if let Some(token) = rest.split_whitespace().next() {
                        if token.len() >= 2 && token.bytes().any(|b| b.is_ascii_alphanumeric()) {
                            inv_number = Some(Tracked {
                                value: token.to_string(),
                                provenance: Some(prov.clone()),
                            });
                            extracted_fields += 1;
                        }
                    }
                } else if span.text.to_ascii_lowercase().contains("invoice no")
                    || span.text.to_ascii_lowercase().contains("bill no")
                {
                    if let Some(next) = page.spans.get(i + 1) {
                        let token = next.text.trim();
                        if token.len() >= 2 && token.bytes().any(|b| b.is_ascii_alphanumeric()) {
                            inv_number = Some(Tracked {
                                value: token.to_string(),
                                provenance: Some(make_provenance(
                                    source_blob_hash,
                                    page.page,
                                    next.bbox,
                                    next.confidence,
                                )),
                            });
                            extracted_fields += 1;
                        }
                    }
                }
            }

            // 3. Issue date vs Due date.
            let lower = span.text.to_ascii_lowercase();
            if let Some(iso) = extract_iso_date(&span.text) {
                if lower.contains("due") && due_date.is_none() {
                    due_date = Some(Tracked {
                        value: iso,
                        provenance: Some(prov.clone()),
                    });
                    extracted_fields += 1;
                } else if issue_date.is_none() {
                    issue_date = Some(Tracked {
                        value: iso,
                        provenance: Some(prov.clone()),
                    });
                    extracted_fields += 1;
                }
            }
        }

        // 4. Line items from detected tables.
        for block in &page.blocks {
            if block.kind != "table" && block.kind != "merged_table" {
                continue;
            }
            let Some(header) = block.header.as_deref() else {
                continue;
            };
            let cols = match_header_cols(header);
            if cols.desc.is_none() && cols.rate.is_none() {
                continue;
            }
            let Some(rows) = block.rows.as_deref() else {
                continue;
            };
            for row in rows {
                let desc_cell = cols.desc.and_then(|c| row.get(c));
                let desc_text = desc_cell.map(|c| c.text.trim()).unwrap_or("");
                if desc_text.is_empty() {
                    continue;
                }
                let hsn = cols
                    .hsn
                    .and_then(|c| row.get(c))
                    .map(|c| c.text.trim().to_string())
                    .unwrap_or_default();
                let qty_milli = cols
                    .qty
                    .and_then(|c| row.get(c))
                    .and_then(|c| parse_qty_milli(&c.text))
                    .unwrap_or(1_000);
                let rate_cell = cols.rate.and_then(|c| row.get(c));
                let rate_paise = rate_cell
                    .and_then(|c| parse_paise(&c.text))
                    .unwrap_or(0);
                let slab_bps = cols
                    .tax
                    .and_then(|c| row.get(c))
                    .and_then(|c| parse_bps(&c.text))
                    .unwrap_or(0);

                let desc_prov = desc_cell
                    .and_then(|c| c.bbox)
                    .or(block.bbox)
                    .map(|bbox| make_provenance(source_blob_hash, page.page, bbox, Some(0.9)));
                let rate_prov = rate_cell
                    .and_then(|c| c.bbox)
                    .or(block.bbox)
                    .map(|bbox| make_provenance(source_blob_hash, page.page, bbox, Some(0.9)));

                items.push(LineItem {
                    id: format!("line_{}", items.len() + 1),
                    description: Tracked {
                        value: desc_text.to_string(),
                        provenance: desc_prov,
                    },
                    quantity_milli: qty_milli,
                    unit_price: Tracked {
                        value: Money::inr(rate_paise),
                        provenance: rate_prov,
                    },
                    tax: TaxScheme::gst_india(hsn, slab_bps, SupplyType::IntraState),
                });
                extracted_fields += 1;
            }
        }
    }

    let seller_gstin = gstins.first().map(|(g, p)| {
        extracted_fields += 1;
        Tracked {
            value: g.clone(),
            provenance: Some(p.clone()),
        }
    });
    let buyer_gstin = gstins.get(1).map(|(g, p)| {
        extracted_fields += 1;
        Tracked {
            value: g.clone(),
            provenance: Some(p.clone()),
        }
    });

    let seller_state = seller_gstin
        .as_ref()
        .and_then(|t| gstin_state_code(&t.value))
        .map(ToString::to_string);
    let buyer_state = buyer_gstin
        .as_ref()
        .and_then(|t| gstin_state_code(&t.value))
        .map(ToString::to_string);

    let supply_type = match (seller_state.as_deref(), buyer_state.as_deref()) {
        (Some(s), Some(b)) => determine_supply_type(s, b),
        _ => SupplyType::IntraState,
    };

    // Re-apply resolved supply type across all extracted GST line items.
    for item in &mut items {
        if let TaxScheme::GstIndia {
            hsn_sac, slab_bps, ..
        } = &item.tax
        {
            item.tax = TaxScheme::gst_india(hsn_sac.clone(), *slab_bps, supply_type);
        }
    }

    if seller_gstin.is_none() {
        warnings.push("No valid 15-character seller GSTIN detected.".to_string());
    }
    if inv_number.is_none() {
        warnings.push("Invoice number was not found; please fill it in.".to_string());
    }
    if items.is_empty() {
        warnings.push("No structured line-item table detected.".to_string());
    }

    let draft = DocumentIR {
        id: format!("draft_{source_blob_hash}"),
        revision: 1,
        kind: DocumentKind::Invoice,
        status: DocumentStatus::Inbox,
        currency: Money::INR.to_string(),
        place_of_supply: buyer_state.clone().or_else(|| seller_state.clone()),
        number: inv_number.unwrap_or_else(|| Tracked::plain(String::new())),
        issue_date: issue_date.unwrap_or_else(|| Tracked::plain(String::new())),
        due_date,
        seller: Party {
            id: "seller_extracted".to_string(),
            name: Tracked::plain(String::new()),
            gstin: seller_gstin,
            state_code: seller_state,
            address: Tracked::plain(String::new()),
        },
        buyer: Party {
            id: "buyer_extracted".to_string(),
            name: Tracked::plain(String::new()),
            gstin: buyer_gstin,
            state_code: buyer_state,
            address: Tracked::plain(String::new()),
        },
        items,
        notes: None,
        payment: None,
        source_blob_hashes: vec![source_blob_hash.to_string()],
    };

    ExtractionResult {
        draft,
        warnings,
        extracted_fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gst::gstin_check_char;

    fn valid_gstin(prefix: &str) -> String {
        format!("{prefix}{}", gstin_check_char(prefix).unwrap())
    }

    #[test]
    fn extracts_gst_invoice_with_provenance_and_inter_state_split() {
        let seller_g = valid_gstin("27AABCU9603R1Z");
        let buyer_g = valid_gstin("29AABCA1234F1Z");

        let pages = vec![PageGraphPage {
            page: 1,
            width: 595.0,
            height: 842.0,
            spans: vec![
                PageGraphSpan {
                    index: 0,
                    text: format!("Seller GSTIN: {seller_g}"),
                    bbox: [0.05, 0.05, 0.45, 0.08],
                    confidence: Some(0.98),
                },
                PageGraphSpan {
                    index: 1,
                    text: format!("Buyer GSTIN: {buyer_g}"),
                    bbox: [0.05, 0.12, 0.45, 0.15],
                    confidence: Some(0.96),
                },
                PageGraphSpan {
                    index: 2,
                    text: "Invoice No: INV/26-27/0099".to_string(),
                    bbox: [0.6, 0.05, 0.9, 0.08],
                    confidence: Some(0.99),
                },
                PageGraphSpan {
                    index: 3,
                    text: "Invoice Date: 22/12/2026".to_string(),
                    bbox: [0.6, 0.09, 0.9, 0.12],
                    confidence: Some(0.97),
                },
            ],
            blocks: vec![PageGraphBlock {
                kind: "table".to_string(),
                text: None,
                bbox: Some([0.05, 0.25, 0.95, 0.45]),
                header: Some(vec![
                    PageGraphCell {
                        text: "Description".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "HSN/SAC".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "Qty".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "Rate".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "GST %".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                ]),
                rows: Some(vec![vec![
                    PageGraphCell {
                        text: "Design audit".into(),
                        bbox: Some([0.05, 0.30, 0.40, 0.34]),
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "998314".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "2".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "₹5,000.00".into(),
                        bbox: Some([0.65, 0.30, 0.80, 0.34]),
                        span_indices: vec![],
                    },
                    PageGraphCell {
                        text: "18%".into(),
                        bbox: None,
                        span_indices: vec![],
                    },
                ]]),
            }],
        }];

        let res = extract_draft_from_page_graph(&pages, "sha256_abc");
        assert_eq!(res.draft.number.value, "INV/26-27/0099");
        assert_eq!(res.draft.issue_date.value, "2026-12-22");
        assert_eq!(res.draft.seller.gstin.as_ref().unwrap().value, seller_g);
        assert_eq!(res.draft.buyer.gstin.as_ref().unwrap().value, buyer_g);
        assert_eq!(res.draft.items.len(), 1);
        assert_eq!(res.draft.items[0].unit_price.value.amount_minor, 500_000);
        assert!(res.draft.items[0].description.provenance.is_some());

        // Seller 27 vs Buyer 29 => IGST 18%.
        match &res.draft.items[0].tax {
            TaxScheme::GstIndia {
                cgst_bps,
                sgst_bps,
                igst_bps,
                ..
            } => assert_eq!((*cgst_bps, *sgst_bps, *igst_bps), (0, 0, 1_800)),
            _ => panic!("expected GstIndia"),
        }
        assert!(res.warnings.is_empty());
    }
}
