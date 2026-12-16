use crate::model::{MasterEntity, MasterKind, MasterSource};
use common::{AppError, CompanyId, MasterId, Result};
use serde::{Deserialize, Serialize};
use strsim::jaro_winkler;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FuzzyCandidate {
    pub master: MasterEntity,
    /// Similarity score in basis points (0..=10000).
    pub score_bps: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcome {
    /// Case-and-whitespace-collapsed exact match (still traceable).
    Exact(MasterEntity),
    /// Multiple exact normalized matches found — manual selection required.
    Ambiguous(Vec<MasterEntity>),
    /// Advisory fuzzy candidates above threshold — requires explicit user approval.
    FuzzyCandidates(Vec<FuzzyCandidate>),
    /// No match found in catalog — requires manual mapping or proposed creation.
    Missing,
}

#[must_use]
pub fn normalize_master_key(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Matches a source master name against known masters.
/// Fuzzy matches are strictly advisory (`FuzzyCandidates`) and never auto-applied.
#[must_use]
pub fn match_master_name(kind: MasterKind, query: &str, catalog: &[MasterEntity]) -> MatchOutcome {
    let q_norm = normalize_master_key(query);
    if q_norm.is_empty() {
        return MatchOutcome::Missing;
    }

    let same_kind: Vec<&MasterEntity> = catalog.iter().filter(|m| m.kind == kind).collect();

    let exact: Vec<MasterEntity> = same_kind
        .iter()
        .filter(|m| normalize_master_key(&m.name) == q_norm)
        .map(|m| (*m).clone())
        .collect();

    if exact.len() == 1 {
        return MatchOutcome::Exact(exact.into_iter().next().unwrap());
    }
    if exact.len() > 1 {
        return MatchOutcome::Ambiguous(exact);
    }

    let mut fuzzy: Vec<FuzzyCandidate> = same_kind
        .iter()
        .filter_map(|m| {
            let m_norm = normalize_master_key(&m.name);
            let sim = jaro_winkler(&q_norm, &m_norm);
            let bps = (sim * 10_000.0).round() as u16;
            if bps >= 8000 {
                Some(FuzzyCandidate {
                    master: (*m).clone(),
                    score_bps: bps,
                })
            } else {
                None
            }
        })
        .collect();

    fuzzy.sort_by_key(|b| std::cmp::Reverse(b.score_bps));
    fuzzy.truncate(5);

    if fuzzy.is_empty() {
        MatchOutcome::Missing
    } else {
        MatchOutcome::FuzzyCandidates(fuzzy)
    }
}

/// Imports user-provided master records from CSV (`kind,name,parent_name`).
pub fn import_masters_from_csv(
    company_id: CompanyId,
    csv_bytes: &[u8],
) -> Result<Vec<MasterEntity>> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(csv_bytes);
    let mut out = Vec::new();
    for (idx, rec_res) in rdr.records().enumerate() {
        let rec = rec_res.map_err(|e| {
            AppError::ingestion(
                "ERR_MASTER_CSV_ROW",
                format!("Malformed master CSV row {}: {e}", idx + 2),
            )
        })?;
        let kind_str = rec.get(0).unwrap_or("").trim();
        let name = rec.get(1).unwrap_or("").trim();
        let parent = rec
            .get(2)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        if kind_str.is_empty() && name.is_empty() {
            continue;
        }
        let kind = MasterKind::parse(kind_str).ok_or_else(|| {
            AppError::validation(
                "ERR_MASTER_KIND",
                format!("Unknown master kind '{kind_str}' at CSV row {}", idx + 2),
            )
        })?;
        if name.is_empty() {
            return Err(AppError::validation(
                "ERR_MASTER_NAME_EMPTY",
                format!("Master name empty at CSV row {}", idx + 2),
            ));
        }
        out.push(MasterEntity {
            id: MasterId::new(),
            company_id,
            kind,
            name: name.to_owned(),
            parent_name: parent,
            source: MasterSource::UserList,
        });
    }
    Ok(out)
}
