// SPDX-License-Identifier: AGPL-3.0-or-later
//! Domestic billing and tax ledger. All advertiser charges are denominated in
//! the country pack currency. Offshore IP royalties are hard-wired to zero.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TaxError {
    #[error("failed to parse country.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("unknown country pack '{0}'")]
    UnknownCountry(String),
    #[error("business identifier failed {label} validation")]
    InvalidBusinessId { label: String },
    #[error("offshore IP royalty must be 0.0, got {0}")]
    RoyaltyNonZero(f64),
    #[error("amount must be non-negative")]
    NegativeAmount,
    #[error("protocol_id must be fairsocial, got {0}")]
    ProtocolId(String),
    #[error("country '{0}' is missing display_name")]
    MissingDisplayName(String),
    #[error("country '{0}' legal_compliance.statutory_only must be true")]
    StatutoryOnly(String),
    #[error("country '{0}' default_public_action must be restrict_public_visibility")]
    DefaultPublicAction(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct CountryFile {
    pub default: DefaultConfig,
    pub countries: BTreeMap<String, CountryConfig>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DefaultConfig {
    pub protocol_id: String,
    pub protocol_version: String,
    pub license_model: String,
    pub offshore_ip_royalty_rate: f64,
    pub zero_behavioral_telemetry: bool,
    pub client_side_face_cloaking: bool,
    pub zero_ip_log_retention: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CountryConfig {
    pub country_code: String,
    pub country_name: String,
    pub display_name: String,
    #[serde(default)]
    pub local_names: BTreeMap<String, String>,
    pub primary_domain: String,
    pub operating_entity_name: String,
    pub steward_guardian_entity: String,
    pub infrastructure: InfraConfig,
    pub tax_and_billing: TaxConfig,
    pub compliance_and_governance: ComplianceConfig,
    pub legal_compliance: LegalComplianceConfig,
}

impl CountryConfig {
    /// Resolve a localized brand. Falls back to `display_name` when the tag is absent.
    pub fn localized_display_name(&self, language_tag: &str) -> &str {
        if let Some(name) = self.local_names.get(language_tag) {
            return name;
        }
        let prefix = language_tag.split('-').next().unwrap_or(language_tag);
        for (tag, name) in &self.local_names {
            if tag == prefix || tag.starts_with(&format!("{prefix}-")) {
                return name;
            }
        }
        &self.display_name
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct InfraConfig {
    pub data_residency_enforced: bool,
    pub allowed_cloud_regions: Vec<String>,
    pub edge_cdn_regions: Vec<String>,
    pub media_capability_token_ttl_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaxConfig {
    pub currency: String,
    pub corporate_tax_rate_standard: f64,
    pub corporate_tax_rate_base_entity: f64,
    pub indirect_tax_name: String,
    pub indirect_tax_rate: f64,
    pub digital_ad_infrastructure_levy_rate: f64,
    pub business_id_label: String,
    pub business_id_regex: String,
    pub require_verified_business_id_for_ads: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ComplianceConfig {
    pub privacy_framework: String,
    pub online_safety_regulator: String,
    pub takedown_sla_hours: u32,
    pub mandatory_warrant_scrutiny: bool,
    pub warrant_canary_url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LegalComplianceConfig {
    pub statutory_only: bool,
    pub default_public_action: String,
    pub statutory_framework: String,
    pub legal_categories: Vec<String>,
    pub statutory_takedown_categories: Vec<String>,
    pub max_private_e2ee_group_size: u32,
    pub takedown_sla_hours: u32,
    pub public_surface_screening: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InvoiceBreakdown {
    pub country_code: String,
    pub currency: String,
    pub net_amount: f64,
    pub indirect_tax_name: String,
    pub indirect_tax: f64,
    pub digital_ad_levy: f64,
    pub corporate_tax_reserve: f64,
    pub offshore_ip_royalty: f64,
    pub gross_payable: f64,
    pub operating_entity: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaxLedger {
    pub invoices: Vec<InvoiceBreakdown>,
}

impl TaxLedger {
    pub fn record(&mut self, invoice: InvoiceBreakdown) {
        self.invoices.push(invoice);
    }

    pub fn summary(&self) -> LedgerSummary {
        let mut summary = LedgerSummary::default();
        for inv in &self.invoices {
            summary.invoice_count += 1;
            summary.currency = inv.currency.clone();
            summary.net_amount += inv.net_amount;
            summary.indirect_tax += inv.indirect_tax;
            summary.digital_ad_levy += inv.digital_ad_levy;
            summary.corporate_tax_reserve += inv.corporate_tax_reserve;
            summary.offshore_ip_royalty += inv.offshore_ip_royalty;
            summary.gross_payable += inv.gross_payable;
        }
        summary
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LedgerSummary {
    pub invoice_count: u64,
    pub currency: String,
    pub net_amount: f64,
    pub indirect_tax: f64,
    pub digital_ad_levy: f64,
    pub corporate_tax_reserve: f64,
    pub offshore_ip_royalty: f64,
    pub gross_payable: f64,
}

pub fn load_country_file(toml_text: &str) -> Result<CountryFile, TaxError> {
    let file: CountryFile = toml::from_str(toml_text)?;
    if file.default.offshore_ip_royalty_rate != 0.0 {
        return Err(TaxError::RoyaltyNonZero(file.default.offshore_ip_royalty_rate));
    }
    if file.default.protocol_id != "fairsocial" {
        return Err(TaxError::ProtocolId(file.default.protocol_id));
    }
    for (code, cfg) in &file.countries {
        if cfg.display_name.trim().is_empty() {
            return Err(TaxError::MissingDisplayName(code.clone()));
        }
        if !cfg.legal_compliance.statutory_only {
            return Err(TaxError::StatutoryOnly(code.clone()));
        }
        if cfg.legal_compliance.default_public_action != "restrict_public_visibility" {
            return Err(TaxError::DefaultPublicAction(code.clone()));
        }
    }
    Ok(file)
}

pub fn country<'a>(file: &'a CountryFile, code: &str) -> Result<&'a CountryConfig, TaxError> {
    file.countries
        .get(&code.to_ascii_lowercase())
        .ok_or_else(|| TaxError::UnknownCountry(code.to_string()))
}

pub fn validate_business_id(cfg: &CountryConfig, business_id: &str) -> Result<(), TaxError> {
    let re = Regex::new(&cfg.tax_and_billing.business_id_regex).map_err(|_| {
        TaxError::InvalidBusinessId {
            label: cfg.tax_and_billing.business_id_label.clone(),
        }
    })?;
    if !re.is_match(business_id) {
        return Err(TaxError::InvalidBusinessId {
            label: cfg.tax_and_billing.business_id_label.clone(),
        });
    }
    if cfg.country_code == "AU" && !abn_checksum_ok(business_id) {
        return Err(TaxError::InvalidBusinessId {
            label: cfg.tax_and_billing.business_id_label.clone(),
        });
    }
    Ok(())
}

/// Australian Business Number checksum (modulus 89).
pub fn abn_checksum_ok(abn: &str) -> bool {
    if abn.len() != 11 || !abn.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let weights = [10, 1, 3, 5, 7, 9, 11, 13, 15, 17, 19];
    let digits: Vec<i32> = abn.chars().map(|c| c.to_digit(10).unwrap() as i32).collect();
    let mut sum = 0;
    for (i, w) in weights.iter().enumerate() {
        let d = if i == 0 { digits[0] - 1 } else { digits[i] };
        sum += d * w;
    }
    sum % 89 == 0
}

fn round_money(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn quote_ad_invoice(
    file: &CountryFile,
    country_code: &str,
    net_amount: f64,
    business_id: &str,
    base_rate_entity: bool,
) -> Result<InvoiceBreakdown, TaxError> {
    if net_amount < 0.0 {
        return Err(TaxError::NegativeAmount);
    }
    if file.default.offshore_ip_royalty_rate != 0.0 {
        return Err(TaxError::RoyaltyNonZero(file.default.offshore_ip_royalty_rate));
    }
    let cfg = country(file, country_code)?;
    if cfg.tax_and_billing.require_verified_business_id_for_ads {
        validate_business_id(cfg, business_id)?;
    }
    let tax = &cfg.tax_and_billing;
    let indirect = round_money(net_amount * tax.indirect_tax_rate);
    let levy = round_money(net_amount * tax.digital_ad_infrastructure_levy_rate);
    let corp_rate = if base_rate_entity {
        tax.corporate_tax_rate_base_entity
    } else {
        tax.corporate_tax_rate_standard
    };
    // Reserve corporate tax on net profit after levy; royalty is always zero.
    let taxable_profit = (net_amount - levy).max(0.0);
    let corp = round_money(taxable_profit * corp_rate);
    let royalty = 0.0;
    Ok(InvoiceBreakdown {
        country_code: cfg.country_code.clone(),
        currency: tax.currency.clone(),
        net_amount: round_money(net_amount),
        indirect_tax_name: tax.indirect_tax_name.clone(),
        indirect_tax: indirect,
        digital_ad_levy: levy,
        corporate_tax_reserve: corp,
        offshore_ip_royalty: royalty,
        gross_payable: round_money(net_amount + indirect),
        operating_entity: cfg.operating_entity_name.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACK: &str = include_str!("../../../country.toml");

    #[test]
    fn loads_zero_royalty_pack() {
        let file = load_country_file(PACK).unwrap();
        assert_eq!(file.default.offshore_ip_royalty_rate, 0.0);
        assert_eq!(file.default.protocol_id, "fairsocial");
        let au = country(&file, "au").unwrap();
        assert_eq!(au.display_name, "FairSocial Australia");
        assert!(au.legal_compliance.statutory_only);
        assert_eq!(
            au.legal_compliance.default_public_action,
            "restrict_public_visibility"
        );
        assert!(au
            .legal_compliance
            .legal_categories
            .iter()
            .any(|c| c == "hate_speech_incitement"));
        assert_eq!(
            country(&file, "ca").unwrap().localized_display_name("fr-CA"),
            "FairSocial Canada — réseau national"
        );
        assert!(file.countries.contains_key("au"));
        assert!(file.countries.contains_key("uk"));
        assert!(file.countries.contains_key("ca"));
    }

    #[test]
    fn australian_gst_levy_and_zero_royalty() {
        let file = load_country_file(PACK).unwrap();
        // Valid ABN checksum example: 51 824 753 556
        let inv = quote_ad_invoice(&file, "au", 1000.0, "51824753556", true).unwrap();
        assert_eq!(inv.currency, "AUD");
        assert_eq!(inv.indirect_tax, 100.0);
        assert_eq!(inv.digital_ad_levy, 27.5);
        assert_eq!(inv.offshore_ip_royalty, 0.0);
        assert_eq!(inv.gross_payable, 1100.0);
        // (1000 - 27.5) * 0.25 = 243.125 -> 243.13
        assert_eq!(inv.corporate_tax_reserve, 243.13);
    }

    #[test]
    fn rejects_bad_abn_and_uk_vat() {
        let file = load_country_file(PACK).unwrap();
        assert!(quote_ad_invoice(&file, "au", 10.0, "123", true).is_err());
        let uk = quote_ad_invoice(&file, "uk", 100.0, "12345678", false).unwrap();
        assert_eq!(uk.currency, "GBP");
        assert_eq!(uk.indirect_tax, 20.0);
        assert_eq!(uk.offshore_ip_royalty, 0.0);
        let ca = quote_ad_invoice(&file, "ca", 100.0, "123456789RT0001", true).unwrap();
        assert_eq!(ca.currency, "CAD");
        assert_eq!(ca.indirect_tax, 5.0);
    }

    #[test]
    fn ledger_aggregates_without_user_identifiers() {
        let file = load_country_file(PACK).unwrap();
        let mut ledger = TaxLedger::default();
        ledger.record(quote_ad_invoice(&file, "au", 1000.0, "51824753556", true).unwrap());
        ledger.record(quote_ad_invoice(&file, "au", 500.0, "51824753556", true).unwrap());
        let summary = ledger.summary();
        assert_eq!(summary.invoice_count, 2);
        assert_eq!(summary.net_amount, 1500.0);
        assert_eq!(summary.indirect_tax, 150.0);
        assert_eq!(summary.offshore_ip_royalty, 0.0);
        let json = serde_json::to_string(&summary).unwrap();
        assert!(!json.contains("user"));
    }
}
