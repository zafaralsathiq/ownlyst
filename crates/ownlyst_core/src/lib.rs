//! Ownlyst Core Kernel — pure Rust domain model shared by native and WASM builds.
//!
//! Owns canonical `DocumentIR`, exact minor-unit `Money`, India GST tax logic
//! (GSTIN check-digit validation, Place of Supply CGST/SGST vs. IGST split),
//! and `upi://pay` payment URI generation.

pub mod extract;
pub mod gst;
pub mod ir;
pub mod money;
pub mod vault;

pub use extract::{
    extract_draft_from_page_graph, ExtractionResult, PageGraphBlock, PageGraphCell, PageGraphPage,
    PageGraphSpan,
};
pub use gst::{
    determine_supply_type, gstin_check_char, gstin_state_code, upi_payment_uri, validate_gstin,
    SupplyType, TaxScheme,
};
pub use ir::{
    DocumentIR, DocumentKind, DocumentStatus, DocumentTotals, ExtractionMethod, FieldProvenance,
    LineItem, Party, PaymentInfo, TaxBreakdownLine, Tracked,
};
pub use money::Money;
pub use vault::{GstPeriodSummary, LedgerRow, VAULT_MIGRATION_V1_SQL, VAULT_SCHEMA_VERSION};

#[cfg(feature = "wasm")]
mod wasm {
    use super::{
        extract_draft_from_page_graph, upi_payment_uri, validate_gstin, DocumentIR, Money,
        PageGraphPage,
    };
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn validate_gstin_js(gstin: &str) -> Result<(), JsValue> {
        validate_gstin(gstin).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn compute_document_totals_json(doc_json: &str) -> Result<String, JsValue> {
        let doc: DocumentIR =
            serde_json::from_str(doc_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let totals = doc.compute_totals().map_err(|e| JsValue::from_str(&e))?;
        serde_json::to_string(&totals).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen]
    pub fn validate_document_json(doc_json: &str) -> Result<(), JsValue> {
        let doc: DocumentIR =
            serde_json::from_str(doc_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        doc.validate().map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn build_upi_uri_js(
        vpa: &str,
        payee_name: &str,
        note: &str,
        amount_paise: i64,
    ) -> Result<String, JsValue> {
        upi_payment_uri(vpa, payee_name, note, &Money::inr(amount_paise))
            .map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn extract_draft_from_page_graph_json(
        page_graph_json: &str,
        source_blob_hash: &str,
    ) -> Result<String, JsValue> {
        let pages: Vec<PageGraphPage> =
            serde_json::from_str(page_graph_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let result = extract_draft_from_page_graph(&pages, source_blob_hash);
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
