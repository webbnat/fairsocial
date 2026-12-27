// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contextual advertising. Slots are keyed only by explicit `(region, topic)`
//! boards. Impression accounting is aggregate-only: no user identifiers,
//! cookies, network addresses, or behavioral profiles.

use local_billing_tax::{quote_ad_invoice, CountryFile, InvoiceBreakdown, TaxError, TaxLedger};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AdError {
    #[error("bid amount must be positive")]
    InvalidBid,
    #[error("region and topic must be non-empty board labels")]
    InvalidBoard,
    #[error("no eligible bid for board {region}/{topic}")]
    NoBid { region: String, topic: String },
    #[error(transparent)]
    Tax(#[from] TaxError),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Board {
    pub region: String,
    pub topic: String,
}

impl Board {
    pub fn new(region: impl Into<String>, topic: impl Into<String>) -> Result<Self, AdError> {
        let region = region.into();
        let topic = topic.into();
        if region.trim().is_empty() || topic.trim().is_empty() {
            return Err(AdError::InvalidBoard);
        }
        Ok(Self { region, topic })
    }

    fn key(&self) -> String {
        format!("{}::{}", self.region, self.topic)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdBid {
    pub advertiser_business_id: String,
    pub board: Board,
    pub amount: f64,
    pub creative_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuctionResult {
    pub board: Board,
    pub winner_business_id: String,
    pub winning_amount: f64,
    pub creative_text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImpressionLedger {
    /// Aggregate counts keyed by `region::topic`. No user identifiers.
    pub counts: BTreeMap<String, u64>,
}

impl ImpressionLedger {
    pub fn record(&mut self, board: &Board) {
        *self.counts.entry(board.key()).or_insert(0) += 1;
    }

    pub fn count(&self, board: &Board) -> u64 {
        *self.counts.get(&board.key()).unwrap_or(&0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdCandidate {
    pub id: String,
    pub business_name: String,
    pub headline: String,
    pub topics: Vec<String>,
    pub region: String,
    pub click_url: String,
}

#[derive(Debug, Default)]
pub struct AdEngine {
    pub bids: Vec<AdBid>,
    pub catalog: Vec<AdCandidate>,
    pub impressions: ImpressionLedger,
    pub tax_ledger: TaxLedger,
}

impl AdEngine {
    pub fn seed_local_catalog(&mut self) {
        if !self.catalog.is_empty() {
            return;
        }
        self.catalog = vec![
            AdCandidate {
                id: "ad-mandurah-gardens".into(),
                business_name: "Mandurah Native Gardens".into(),
                headline: "Local natives for verge and courtyard plantings".into(),
                topics: vec!["gardening".into(), "community".into()],
                region: "WA-Perth".into(),
                click_url: "https://social.au/local/mandurah-native-gardens".into(),
            },
            AdCandidate {
                id: "ad-touring-tyres".into(),
                business_name: "Peel Touring Tyres".into(),
                headline: "All-terrain tyres fitted in Mandurah this week".into(),
                topics: vec!["4wd".into(), "touring".into()],
                region: "WA-Perth".into(),
                click_url: "https://social.au/local/peel-touring-tyres".into(),
            },
            AdCandidate {
                id: "ad-coastal-kayak".into(),
                business_name: "Mandurah Estuary Kayaks".into(),
                headline: "Sunrise estuary hire with local guides".into(),
                topics: vec!["coastal".into(), "photography".into()],
                region: "WA-Perth".into(),
                click_url: "https://social.au/local/mandurah-estuary-kayaks".into(),
            },
        ];
    }

    pub fn list_candidates(&self) -> Vec<AdCandidate> {
        self.catalog.clone()
    }
}

impl AdEngine {
    pub fn submit_bid(&mut self, bid: AdBid) -> Result<(), AdError> {
        if bid.amount <= 0.0 {
            return Err(AdError::InvalidBid);
        }
        Board::new(&bid.board.region, &bid.board.topic)?;
        self.bids.push(bid);
        Ok(())
    }

    pub fn run_auction(&self, board: &Board) -> Result<AuctionResult, AdError> {
        let winner = self
            .bids
            .iter()
            .filter(|b| b.board.region == board.region && b.board.topic == board.topic)
            .max_by(|a, b| a.amount.partial_cmp(&b.amount).unwrap_or(std::cmp::Ordering::Equal))
            .ok_or_else(|| AdError::NoBid {
                region: board.region.clone(),
                topic: board.topic.clone(),
            })?;
        Ok(AuctionResult {
            board: board.clone(),
            winner_business_id: winner.advertiser_business_id.clone(),
            winning_amount: winner.amount,
            creative_text: winner.creative_text.clone(),
        })
    }

    pub fn serve_and_bill(
        &mut self,
        board: &Board,
        country_file: &CountryFile,
        country_code: &str,
    ) -> Result<(AuctionResult, InvoiceBreakdown), AdError> {
        let result = self.run_auction(board)?;
        self.impressions.record(board);
        let invoice = quote_ad_invoice(
            country_file,
            country_code,
            result.winning_amount,
            &result.winner_business_id,
            true,
        )?;
        self.tax_ledger.record(invoice.clone());
        Ok((result, invoice))
    }
}

/// Public impression report: board labels and counts only.
pub fn public_impression_report(ledger: &ImpressionLedger) -> serde_json::Value {
    serde_json::json!({
        "aggregate_only": true,
        "boards": ledger.counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use local_billing_tax::load_country_file;

    const PACK: &str = include_str!("../../../country.toml");

    #[test]
    fn auction_matches_region_topic_only() {
        let mut engine = AdEngine::default();
        engine
            .submit_bid(AdBid {
                advertiser_business_id: "51824753556".into(),
                board: Board::new("WA-Perth", "Gardening").unwrap(),
                amount: 40.0,
                creative_text: "Mandurah landscaping".into(),
            })
            .unwrap();
        engine
            .submit_bid(AdBid {
                advertiser_business_id: "51824753556".into(),
                board: Board::new("WA-Perth", "Gardening").unwrap(),
                amount: 55.0,
                creative_text: "Perth native gardens".into(),
            })
            .unwrap();
        let board = Board::new("WA-Perth", "Gardening").unwrap();
        let result = engine.run_auction(&board).unwrap();
        assert_eq!(result.winning_amount, 55.0);
        assert_eq!(result.creative_text, "Perth native gardens");
    }

    #[test]
    fn impressions_are_aggregate_and_tax_ledger_is_accurate() {
        let file = load_country_file(PACK).unwrap();
        let mut engine = AdEngine::default();
        engine
            .submit_bid(AdBid {
                advertiser_business_id: "51824753556".into(),
                board: Board::new("WA-Perth", "4WD").unwrap(),
                amount: 1000.0,
                creative_text: "Touring tyres".into(),
            })
            .unwrap();
        let board = Board::new("WA-Perth", "4WD").unwrap();
        let (_result, invoice) = engine.serve_and_bill(&board, &file, "au").unwrap();
        engine.impressions.record(&board);
        assert_eq!(engine.impressions.count(&board), 2);
        assert_eq!(invoice.indirect_tax, 100.0);
        assert_eq!(invoice.offshore_ip_royalty, 0.0);
        let report = public_impression_report(&engine.impressions).to_string();
        assert!(report.contains("WA-Perth::4WD"));
        assert!(!report.contains("alice"));
        let summary = engine.tax_ledger.summary();
        assert_eq!(summary.net_amount, 1000.0);
        assert_eq!(summary.indirect_tax, 100.0);
        assert_eq!(summary.digital_ad_levy, 27.5);
    }
}
