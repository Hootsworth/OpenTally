use crate::matcher::normalize_master_key;
use crate::model::{MasterEntity, MasterKind};
use common::{AppError, Result};
use std::collections::{HashMap, HashSet, VecDeque};

fn kind_priority(kind: MasterKind) -> u8 {
    match kind {
        MasterKind::Group => 0,
        MasterKind::CostCategory => 1,
        MasterKind::UnitOfMeasure => 2,
        MasterKind::StockGroup => 3,
        MasterKind::Godown => 4,
        MasterKind::VoucherType => 5,
        MasterKind::CostCentre => 6,
        MasterKind::Ledger => 7,
        MasterKind::TaxLedger => 8,
        MasterKind::StockItem => 9,
    }
}

/// Topologically orders masters so parent groups/categories/units precede dependent items.
/// Rejects cyclic parent chains explicitly.
pub fn sort_masters_for_import(masters: &[MasterEntity]) -> Result<Vec<MasterEntity>> {
    let mut name_to_indices: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, m) in masters.iter().enumerate() {
        name_to_indices
            .entry(normalize_master_key(&m.name))
            .or_default()
            .push(idx);
    }

    let n = masters.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indegree: Vec<usize> = vec![0; n];

    for (idx, m) in masters.iter().enumerate() {
        if let Some(parent) = &m.parent_name {
            let pkey = normalize_master_key(parent);
            if let Some(parent_indices) = name_to_indices.get(&pkey) {
                for &p_idx in parent_indices {
                    if p_idx != idx {
                        adj[p_idx].push(idx);
                        indegree[idx] += 1;
                    }
                }
            }
        }
    }

    let mut ready: Vec<usize> = (0..n).filter(|&i| indegree[i] == 0).collect();
    ready.sort_by_key(|&i| (kind_priority(masters[i].kind), masters[i].name.clone()));
    let mut queue: VecDeque<usize> = ready.into();

    let mut sorted = Vec::with_capacity(n);
    let mut visited = HashSet::new();

    while let Some(u) = queue.pop_front() {
        if !visited.insert(u) {
            continue;
        }
        sorted.push(masters[u].clone());
        let mut newly_ready = Vec::new();
        for &v in &adj[u] {
            indegree[v] -= 1;
            if indegree[v] == 0 {
                newly_ready.push(v);
            }
        }
        newly_ready.sort_by_key(|&i| (kind_priority(masters[i].kind), masters[i].name.clone()));
        for v in newly_ready {
            queue.push_back(v);
        }
    }

    if sorted.len() != n {
        return Err(AppError::validation(
            "ERR_MASTER_DEPENDENCY_CYCLE",
            "Cyclic parent dependency detected in master records",
        ));
    }

    Ok(sorted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matcher::{match_master_name, MatchOutcome};
    use crate::model::MasterSource;
    use common::{CompanyId, MasterId};

    #[test]
    fn sorts_parent_groups_before_child_groups_and_ledgers() {
        let co = CompanyId::new();
        let ledger = MasterEntity {
            id: MasterId::new(),
            company_id: co,
            kind: MasterKind::Ledger,
            name: "Acme Traders".to_owned(),
            parent_name: Some("North Debtors".to_owned()),
            source: MasterSource::ProposedCreation,
        };
        let sub_group = MasterEntity {
            id: MasterId::new(),
            company_id: co,
            kind: MasterKind::Group,
            name: "North Debtors".to_owned(),
            parent_name: Some("Sundry Debtors".to_owned()),
            source: MasterSource::ProposedCreation,
        };
        let root_group = MasterEntity {
            id: MasterId::new(),
            company_id: co,
            kind: MasterKind::Group,
            name: "Sundry Debtors".to_owned(),
            parent_name: None,
            source: MasterSource::TallySnapshot,
        };

        let ordered = sort_masters_for_import(&[ledger, sub_group, root_group]).unwrap();
        assert_eq!(ordered[0].name, "Sundry Debtors");
        assert_eq!(ordered[1].name, "North Debtors");
        assert_eq!(ordered[2].name, "Acme Traders");
    }

    #[test]
    fn fuzzy_matching_is_advisory_not_exact() {
        let co = CompanyId::new();
        let catalog = vec![MasterEntity {
            id: MasterId::new(),
            company_id: co,
            kind: MasterKind::Ledger,
            name: "HDFC Bank Current A/c".to_owned(),
            parent_name: Some("Bank Accounts".to_owned()),
            source: MasterSource::TallySnapshot,
        }];

        match match_master_name(MasterKind::Ledger, "HDFC Bank Curret A/c", &catalog) {
            MatchOutcome::FuzzyCandidates(cands) => {
                assert_eq!(cands.len(), 1);
                assert!(cands[0].score_bps >= 8000);
            }
            other => panic!("Expected advisory fuzzy candidate, got {other:?}"),
        }
    }
}
