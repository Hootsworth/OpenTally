//! 50,000-row representative performance benchmark verifying:
//! - Parse 50,000 rows < 10s
//! - Normalise 50,000 rows < 10s
//! - Baseline validation < 15s

use chrono::NaiveDate;
use common::{CompanyId, CurrencyCode, ImportJobId, MasterId, SourceRowId};
use grouping::{group_normalized_records, GroupingStrategy};
use ingestion::read_worksheet_in_chunks;
use mapping::MappingSpec;
use master_data::{MasterEntity, MasterKind, MasterSource};
use normalization::normalize_rows;
use std::io::{BufWriter, Write};
use std::time::Instant;
use tempfile::TempDir;
use validation::{validate_vouchers, ValidationContext};

#[test]
fn benchmark_50k_rows_parse_normalize_and_validate() {
    let dir = TempDir::new().unwrap();
    let csv_path = dir.path().join("bench_50k.csv");

    {
        let file = std::fs::File::create(&csv_path).unwrap();
        let mut w = BufWriter::new(file);
        writeln!(
            w,
            "Date,VoucherType,VoucherNumber,PartyLedger,LedgerName,DrCr,Amount,Narration"
        )
        .unwrap();
        // 25,000 balanced 2-row vouchers = 50,000 data rows
        let vtypes = [
            "Sales", "Purchase", "Receipt", "Payment", "Journal", "Contra",
        ];
        for i in 0..25_000usize {
            let vt = vtypes[i % vtypes.len()];
            let day = (i % 28) + 1;
            let party = format!("Party {}", i % 100);
            let vnum = format!("VCH-{i:05}");
            writeln!(
                w,
                "{day:02}/04/2025,{vt},{vnum},{party},{party},Dr,1250.50,Synthetic row {i}"
            )
            .unwrap();
            writeln!(
                w,
                "{day:02}/04/2025,{vt},{vnum},{party},Sales A/c,Cr,1250.50,Synthetic row {i}"
            )
            .unwrap();
        }
        w.flush().unwrap();
    }

    let tpl_json = std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../fixtures/vouchers/sample_mapping_template.json"),
    )
    .unwrap();
    let spec: MappingSpec = serde_json::from_str(&tpl_json).unwrap();

    // 1. Parse 50,000 rows
    let t_parse = Instant::now();
    let mut rows = Vec::with_capacity(50_005);
    let report = read_worksheet_in_chunks(&csv_path, "bench_50k.csv", Some(1), 2000, |chunk| {
        for r in chunk {
            rows.push((SourceRowId::new(), r.clone()));
        }
        Ok(())
    })
    .unwrap();
    let parse_dur = t_parse.elapsed();
    assert_eq!(report.data_rows, 50_000);

    // 2. Normalise 50,000 rows
    let t_norm = Instant::now();
    let normalized = normalize_rows("bench_50k.csv", &rows, &spec);
    let norm_dur = t_norm.elapsed();
    assert_eq!(normalized.len(), 50_000);

    // 3. Group & run baseline validation
    let co = CompanyId::new();
    let mut masters: Vec<MasterEntity> = (0..100)
        .map(|i| MasterEntity {
            id: MasterId::new(),
            company_id: co,
            kind: MasterKind::Ledger,
            name: format!("Party {i}"),
            parent_name: Some("Sundry Debtors".to_owned()),
            source: MasterSource::TallySnapshot,
        })
        .collect();
    masters.push(MasterEntity {
        id: MasterId::new(),
        company_id: co,
        kind: MasterKind::Ledger,
        name: "Sales A/c".to_owned(),
        parent_name: Some("Sales Accounts".to_owned()),
        source: MasterSource::TallySnapshot,
    });
    masters.push(MasterEntity {
        id: MasterId::new(),
        company_id: co,
        kind: MasterKind::Ledger,
        name: "Cash".to_owned(),
        parent_name: Some("Cash-in-Hand".to_owned()),
        source: MasterSource::TallySnapshot,
    });

    let val_ctx = ValidationContext {
        target_company_name: "Benchmark Co".to_owned(),
        fiscal_year_start: NaiveDate::parse_from_str("2025-04-01", "%Y-%m-%d").ok(),
        fiscal_year_end: NaiveDate::parse_from_str("2026-03-31", "%Y-%m-%d").ok(),
        masters,
        historical_vouchers: vec![],
        target_supports_inventory: false,
    };

    let t_val = Instant::now();
    let snap = group_normalized_records(
        co,
        ImportJobId::new(),
        &CurrencyCode::inr(),
        &normalized,
        &GroupingStrategy::default(),
    )
    .unwrap();
    let val_report = validate_vouchers(&snap.vouchers, &val_ctx);
    let val_dur = t_val.elapsed();

    let (parse_limit, norm_limit, val_limit) = if cfg!(debug_assertions) {
        (15.0, 15.0, 30.0)
    } else {
        (3.0, 3.0, 3.0)
    };

    println!(
        "=== 50K BENCHMARK ({} {}, {}) ===\n\
         Data rows: 50,000 | Vouchers: {}\n\
         Parse:     {:.3}s (target <{:.1}s)\n\
         Normalise: {:.3}s (target <{:.1}s)\n\
         Group+Val: {:.3}s (target <{:.1}s)\n\
         Issues:    {} errors, {} warnings",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        snap.vouchers.len(),
        parse_dur.as_secs_f64(),
        parse_limit,
        norm_dur.as_secs_f64(),
        norm_limit,
        val_dur.as_secs_f64(),
        val_limit,
        val_report.error_count,
        val_report.warning_count,
    );

    assert_eq!(snap.vouchers.len(), 25_000);
    assert!(
        parse_dur.as_secs_f64() < parse_limit,
        "Parse exceeded {parse_limit:.1}s target: {:?}",
        parse_dur
    );
    assert!(
        norm_dur.as_secs_f64() < norm_limit,
        "Normalise exceeded {norm_limit:.1}s target: {:?}",
        norm_dur
    );
    assert!(
        val_dur.as_secs_f64() < val_limit,
        "Group+Validation exceeded {val_limit:.1}s target: {:?}",
        val_dur
    );
}
