//! Headless CLI (`opentally`) for CI pipelines, CA firms, and automated spreadsheet
//! inspection, validation, Tally XML/JSON/Audit-Pack export, two-way DayBook diff,
//! and encrypted SQLite backup verification.

use accounting::{CanonicalVoucher, EntryDirection, LedgerReference, VoucherEntry, VoucherType};
use common::{CompanyId, CurrencyCode, ImportJobId, SourceRowId, VoucherEntryId};
use file_export::{export_ca_audit_pack, export_to_file, ExportFormat, ExportScope};
use grouping::{group_normalized_records, GroupingStrategy};
use ingestion::{inspect_workbook, read_worksheet_in_chunks, ParsedRow, RowStatus};
use mapping::{
    builtin_presets, evaluate_narration_rules, match_presets_against_headers,
    parse_portable_template, FieldMapping, FieldSource, MappingPreset, MappingSpec, NarrationRule,
    PresetCategory, TargetField,
};
use normalization::{normalize_rows, NormalizedField, NormalizedRecord};
use persistence::{BackupService, Database};
use reconciliation::{compute_two_way_diff, RemoteVoucherSnapshot};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tally_adapter::TallyReleaseProfile;
use tally_xml::parse_daybook_vouchers_xml;
use validation::{validate_vouchers, ValidationContext, ValidationReport};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const EXIT_OK: u8 = 0;
const EXIT_ERROR: u8 = 1;
const EXIT_DISCREPANCY: u8 = 2;

#[derive(Serialize)]
struct PipelineOutput {
    file: String,
    worksheet: String,
    rows_parsed: usize,
    vouchers_grouped: usize,
    validation: ValidationReport,
}

fn print_help() {
    println!(
        "openTally CLI v{VERSION} — local-first headless accounting workbench\n\n\
USAGE:\n  \
  opentally <COMMAND> [OPTIONS]\n\n\
COMMANDS:\n  \
  presets [--json]\n  \
  inspect <FILE> [--json]\n  \
  validate <FILE> (--preset <ID> | --template <PATH>) [--company <NAME>] [--sheet <NAME>] [--json]\n  \
  export <FILE> (--preset <ID> | --template <PATH>) --format <xml|json|csv|audit-pack> --out <PATH> [--company <NAME>] [--sheet <NAME>] [--json]\n  \
  diff <FILE> (--preset <ID> | --template <PATH>) --tally-xml <DAYBOOK.XML> [--company <NAME>] [--sheet <NAME>] [--json]\n  \
  backup create --db <SQLITE> --out <PATH> [--passphrase <PASS>] [--json]\n  \
  backup verify --file <PATH> [--passphrase <PASS>] [--json]\n\n\
EXIT CODES:\n  \
  0 = success, zero errors / zero diff discrepancies\n  \
  2 = validation errors or two-way diff discrepancies detected\n  \
  1 = CLI usage, I/O, parse, or cryptographic error"
    );
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2).find_map(|w| {
        if w[0] == flag {
            Some(w[1].as_str())
        } else {
            None
        }
    })
}

fn positional_after_subcmd(args: &[String]) -> Option<&str> {
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            i += 1;
        } else if a.starts_with("--") {
            i += 2;
        } else {
            return Some(a.as_str());
        }
    }
    None
}

fn load_spec_and_rules(
    headers: &[String],
    sheet_name: &str,
    header_row: Option<usize>,
    preset_id: Option<&str>,
    template_path: Option<&str>,
) -> Result<
    (
        MappingSpec,
        Vec<NarrationRule>,
        GroupingStrategy,
        Option<String>,
    ),
    String,
> {
    if let Some(tpl) = template_path {
        let raw = std::fs::read_to_string(tpl)
            .map_err(|e| format!("Failed reading template '{tpl}': {e}"))?;
        let (spec, rules) = if let Ok(pkg) = parse_portable_template(&raw) {
            (pkg.spec, pkg.narration_rules)
        } else {
            let spec: MappingSpec = serde_json::from_str(&raw)
                .map_err(|e| format!("Invalid template JSON '{tpl}': {e}"))?;
            (spec, Vec::new())
        };
        let strategy = strategy_from_name(&spec.grouping_strategy, &spec.grouping_keys);
        return Ok((spec, rules, strategy, None));
    }

    let pid =
        preset_id.ok_or_else(|| "Specify either --preset <id> or --template <path>".to_owned())?;
    let ranked = match_presets_against_headers(headers);
    let m = ranked
        .into_iter()
        .find(|m| m.preset.id == pid)
        .ok_or_else(|| format!("Unknown preset id '{pid}'"))?;
    let p: &MappingPreset = &m.preset;

    let mut field_mappings = Vec::with_capacity(m.matched_columns.len() + 1);
    for (col_idx, target) in &m.matched_columns {
        let col_name = headers
            .get(*col_idx)
            .cloned()
            .unwrap_or_else(|| format!("Column {}", col_idx + 1));
        field_mappings.push(FieldMapping {
            target: *target,
            source: FieldSource::Column {
                col_index: *col_idx,
                col_name,
            },
            transforms: vec![],
            default_value: None,
            required: false,
        });
    }
    let bank_ledger = if p.category == PresetCategory::BankStatement {
        let bank_name = format!("{} A/c", p.name);
        field_mappings.push(FieldMapping {
            target: TargetField::LedgerName,
            source: FieldSource::Constant(bank_name.clone()),
            transforms: vec![],
            default_value: None,
            required: false,
        });
        Some(bank_name)
    } else {
        None
    };

    let strategy_name = p.grouping_strategy.clone();
    let spec = MappingSpec {
        worksheet_name: sheet_name.to_owned(),
        header_row_1based: header_row.or(Some(1)),
        headerless: header_row.is_none(),
        date_locale: p.date_locale,
        number_locale: p.number_locale,
        default_currency: "INR".to_owned(),
        default_voucher_type: p.default_voucher_type.clone(),
        voucher_type_rules: vec![],
        field_mappings,
        grouping_strategy: strategy_name.clone(),
        grouping_keys: vec![],
    };
    let strategy = strategy_from_name(&strategy_name, &spec.grouping_keys);
    Ok((spec, p.narration_rules.clone(), strategy, bank_ledger))
}

fn strategy_from_name(name: &str, keys: &[TargetField]) -> GroupingStrategy {
    match name {
        "ManualPerRow" | "SingleRow" | "SingleRowPerVoucher" => GroupingStrategy::ManualPerRow,
        "Sequential" => GroupingStrategy::Sequential {
            anchor_fields: if keys.is_empty() {
                vec![TargetField::VoucherNumber]
            } else {
                keys.to_vec()
            },
        },
        "ExactKey" => GroupingStrategy::ExactKey {
            field: keys.first().copied().unwrap_or(TargetField::VoucherNumber),
        },
        _ => GroupingStrategy::CompositeKey {
            fields: if keys.is_empty() {
                vec![TargetField::VoucherNumber, TargetField::VoucherDate]
            } else {
                keys.to_vec()
            },
        },
    }
}

fn apply_bank_narration_rules_to_vouchers(
    vouchers: Vec<CanonicalVoucher>,
    rules: &[NarrationRule],
    bank_ledger: Option<&str>,
) -> Vec<CanonicalVoucher> {
    if rules.is_empty() {
        return vouchers;
    }
    let bank_name = bank_ledger.unwrap_or("Bank Account");
    vouchers
        .into_iter()
        .map(|mut v| {
            if v.entries.is_empty() {
                return v;
            }
            let is_debit_outflow = v.entries[0].direction == EntryDirection::Debit;
            if let Some(hit) = evaluate_narration_rules(&v.narration, is_debit_outflow, rules) {
                if let Some(vt) = VoucherType::parse(&hit.voucher_type) {
                    v.voucher_type = vt;
                }
                v.party_ledger = Some(LedgerReference::unresolved(&hit.ledger_name));
                if v.entries.len() == 1 {
                    let amt = v.entries[0].amount.clone();
                    let counterparty_dir = v.entries[0].direction;
                    v.entries[0].ledger = LedgerReference::unresolved(&hit.ledger_name);
                    v.entries[0].is_party_line = true;
                    v.entries.push(VoucherEntry {
                        id: VoucherEntryId::new(),
                        ledger: LedgerReference::unresolved(bank_name),
                        direction: counterparty_dir.opposite(),
                        amount: amt,
                        is_party_line: false,
                        bill_allocations: vec![],
                        cost_centre_allocations: vec![],
                        source_row_ids: v.provenance.source_row_ids.clone(),
                    });
                }
                if !v.grouping_explanation.contains(&hit.rule_name) {
                    v.grouping_explanation
                        .push_str(&format!(" | Narration rule: {}", hit.rule_name));
                }
            }
            v
        })
        .collect()
}

fn run_file_pipeline(
    file: &Path,
    sheet_opt: Option<&str>,
    preset_id: Option<&str>,
    template_path: Option<&str>,
    company_name: &str,
) -> Result<(String, usize, Vec<CanonicalVoucher>, ValidationReport), String> {
    let inspection = inspect_workbook(file).map_err(|e| format!("Inspect failed: {e}"))?;
    let sheet = match sheet_opt {
        Some(name) => inspection
            .worksheets
            .iter()
            .find(|w| w.sheet_name == name)
            .ok_or_else(|| format!("Worksheet '{name}' not found"))?,
        None => inspection
            .worksheets
            .first()
            .ok_or_else(|| "Workbook has no worksheets".to_owned())?,
    };

    let (spec, rules, strategy, bank_ledger) = load_spec_and_rules(
        &sheet.preview_headers,
        &sheet.sheet_name,
        sheet.detected_header_row,
        preset_id,
        template_path,
    )?;

    let mut rows: Vec<(SourceRowId, ParsedRow)> = Vec::new();
    let report = read_worksheet_in_chunks(
        file,
        &sheet.sheet_name,
        spec.header_row_1based,
        1000,
        |chunk| {
            for r in chunk {
                if r.status == RowStatus::Data || r.status == RowStatus::Malformed {
                    rows.push((SourceRowId::new(), r.clone()));
                }
            }
            Ok(())
        },
    )
    .map_err(|e| format!("Read worksheet failed: {e}"))?;

    let mut normalized: Vec<NormalizedRecord> = normalize_rows(&sheet.sheet_name, &rows, &spec);

    // Filter out pure opening-balance statement summary rows (0 debit and 0 credit, no inventory)
    if preset_id.is_some() && !rules.is_empty() {
        normalized.retain(|rec| {
            rec.get(TargetField::DebitAmount).is_some()
                || rec.get(TargetField::CreditAmount).is_some()
                || rec.get(TargetField::Amount).is_some()
        });
    }

    if let Some(ref bank) = bank_ledger {
        for rec in &mut normalized {
            rec.fields
                .entry(TargetField::LedgerName)
                .or_insert_with(|| NormalizedField {
                    target: TargetField::LedgerName,
                    value: bank.clone(),
                    source_cell: None,
                });
        }
    }

    let company_id = CompanyId::new();
    let job_id = ImportJobId::new();
    let cur = CurrencyCode::inr();
    let snap = group_normalized_records(company_id, job_id, &cur, &normalized, &strategy)
        .map_err(|e| format!("Grouping failed: {e}"))?;
    let vouchers =
        apply_bank_narration_rules_to_vouchers(snap.vouchers, &rules, bank_ledger.as_deref());

    let ctx = ValidationContext {
        target_company_name: company_name.to_owned(),
        fiscal_year_start: None,
        fiscal_year_end: None,
        masters: vec![],
        historical_vouchers: vec![],
        target_supports_inventory: true,
    };
    let val_report = validate_vouchers(&vouchers, &ctx);
    Ok((
        sheet.sheet_name.clone(),
        report.data_rows,
        vouchers,
        val_report,
    ))
}

fn cmd_presets(args: &[String]) -> u8 {
    let list = builtin_presets();
    if has_flag(args, "--json") {
        println!("{}", serde_json::to_string_pretty(&list).unwrap());
    } else {
        for p in &list {
            println!("{:<22} | {:?} | {}", p.id, p.category, p.name);
        }
    }
    EXIT_OK
}

fn cmd_inspect(args: &[String]) -> u8 {
    let Some(file) = positional_after_subcmd(args) else {
        eprintln!("Usage: opentally inspect <FILE> [--json]");
        return EXIT_ERROR;
    };
    match inspect_workbook(file) {
        Ok(ins) => {
            if has_flag(args, "--json") {
                println!("{}", serde_json::to_string_pretty(&ins).unwrap());
            } else {
                println!(
                    "File: {} ({:?}, {} bytes)",
                    ins.file_name, ins.format, ins.byte_size
                );
                for ws in &ins.worksheets {
                    println!(
                        "  Sheet '{}' — {} rows x {} cols, headers={:?}",
                        ws.sheet_name, ws.total_rows, ws.total_cols, ws.preview_headers
                    );
                }
            }
            EXIT_OK
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_ERROR
        }
    }
}

fn cmd_validate(args: &[String]) -> u8 {
    let Some(file) = positional_after_subcmd(args) else {
        eprintln!("Usage: opentally validate <FILE> (--preset <ID> | --template <PATH>) [--json]");
        return EXIT_ERROR;
    };
    let company = flag_value(args, "--company").unwrap_or("Default Company");
    let sheet = flag_value(args, "--sheet");
    let preset = flag_value(args, "--preset");
    let template = flag_value(args, "--template");

    match run_file_pipeline(Path::new(file), sheet, preset, template, company) {
        Ok((ws_name, rows_parsed, vouchers, validation)) => {
            let err_count = validation.error_count;
            let out = PipelineOutput {
                file: file.to_owned(),
                worksheet: ws_name,
                rows_parsed,
                vouchers_grouped: vouchers.len(),
                validation,
            };
            if has_flag(args, "--json") {
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                println!(
                    "Validated '{}' ({}) — rows={}, vouchers={}, errors={}, warnings={}",
                    out.file,
                    out.worksheet,
                    out.rows_parsed,
                    out.vouchers_grouped,
                    out.validation.error_count,
                    out.validation.warning_count
                );
            }
            if err_count > 0 {
                EXIT_DISCREPANCY
            } else {
                EXIT_OK
            }
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_ERROR
        }
    }
}

fn cmd_export(args: &[String]) -> u8 {
    let Some(file) = positional_after_subcmd(args) else {
        eprintln!("Usage: opentally export <FILE> (--preset <ID> | --template <PATH>) --format <xml|json|csv|audit-pack> --out <PATH>");
        return EXIT_ERROR;
    };
    let Some(fmt) = flag_value(args, "--format") else {
        eprintln!("Missing --format <xml|json|csv|audit-pack>");
        return EXIT_ERROR;
    };
    let Some(out_path) = flag_value(args, "--out") else {
        eprintln!("Missing --out <PATH>");
        return EXIT_ERROR;
    };
    let company = flag_value(args, "--company").unwrap_or("Default Company");
    let sheet = flag_value(args, "--sheet");
    let preset = flag_value(args, "--preset");
    let template = flag_value(args, "--template");

    let (_, _, vouchers, validation) =
        match run_file_pipeline(Path::new(file), sheet, preset, template, company) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Error: {e}");
                return EXIT_ERROR;
            }
        };

    if fmt == "audit-pack" {
        match export_ca_audit_pack(
            out_path,
            company,
            "cli-batch",
            file,
            &[],
            &vouchers,
            "[]",
            "[]",
            TallyReleaseProfile::TallyPrime1To6,
        ) {
            Ok(res) => {
                if has_flag(args, "--json") {
                    println!("{}", serde_json::to_string_pretty(&res).unwrap());
                } else {
                    println!(
                        "Exported CA Audit Pack '{}' ({} bytes, sha256={})",
                        res.zip_path, res.zip_byte_size, res.zip_sha256
                    );
                }
                return if validation.error_count > 0 {
                    EXIT_DISCREPANCY
                } else {
                    EXIT_OK
                };
            }
            Err(e) => {
                eprintln!("Error: {e}");
                return EXIT_ERROR;
            }
        }
    }

    let format = match fmt {
        "xml" => ExportFormat::TallyXml,
        "json" => ExportFormat::TallyJson,
        "csv" => ExportFormat::AuditCsv,
        other => {
            eprintln!("Unsupported format '{other}'");
            return EXIT_ERROR;
        }
    };
    let profile = if matches!(format, ExportFormat::TallyJson) {
        TallyReleaseProfile::TallyPrime7Plus
    } else {
        TallyReleaseProfile::TallyPrime1To6
    };

    match export_to_file(
        out_path,
        company,
        &[],
        &vouchers,
        format,
        &ExportScope::VouchersOnly,
        profile,
    ) {
        Ok(res) => {
            if has_flag(args, "--json") {
                println!("{}", serde_json::to_string_pretty(&res).unwrap());
            } else {
                println!(
                    "Exported {} records to '{}' (sha256={})",
                    res.record_count, res.file_path, res.sha256
                );
            }
            if validation.error_count > 0 {
                EXIT_DISCREPANCY
            } else {
                EXIT_OK
            }
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_ERROR
        }
    }
}

fn cmd_diff(args: &[String]) -> u8 {
    let Some(file) = positional_after_subcmd(args) else {
        eprintln!("Usage: opentally diff <FILE> (--preset <ID> | --template <PATH>) --tally-xml <DAYBOOK.XML> [--json]");
        return EXIT_ERROR;
    };
    let Some(xml_path) = flag_value(args, "--tally-xml") else {
        eprintln!("Missing --tally-xml <DAYBOOK.XML>");
        return EXIT_ERROR;
    };
    let company = flag_value(args, "--company").unwrap_or("Default Company");
    let sheet = flag_value(args, "--sheet");
    let preset = flag_value(args, "--preset");
    let template = flag_value(args, "--template");

    let (_, _, vouchers, _) =
        match run_file_pipeline(Path::new(file), sheet, preset, template, company) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Error: {e}");
                return EXIT_ERROR;
            }
        };

    let raw_xml = match std::fs::read(xml_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Failed reading DayBook XML '{xml_path}': {e}");
            return EXIT_ERROR;
        }
    };
    let daybook = match parse_daybook_vouchers_xml(&raw_xml) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed parsing DayBook XML: {e}");
            return EXIT_ERROR;
        }
    };

    let remote: Vec<RemoteVoucherSnapshot> = daybook
        .into_iter()
        .map(|d| RemoteVoucherSnapshot {
            voucher_type: d.voucher_type,
            voucher_number: d.voucher_number,
            voucher_date: d.voucher_date,
            party_ledger_name: d.party_ledger_name,
            guid: d.guid,
            total_debit: d.total_debit,
            total_credit: d.total_credit,
        })
        .collect();

    let report = compute_two_way_diff(&vouchers, &remote);
    if has_flag(args, "--json") {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!(
            "Two-Way Diff: local={}, tally={}, matched={}, mismatch={}, missing_in_tally={}, extra_in_tally={}",
            report.total_local,
            report.total_remote,
            report.matched_count,
            report.mismatch_count,
            report.missing_in_tally_count,
            report.extra_in_tally_count
        );
    }

    if report.mismatch_count > 0
        || report.missing_in_tally_count > 0
        || report.extra_in_tally_count > 0
    {
        EXIT_DISCREPANCY
    } else {
        EXIT_OK
    }
}

fn cmd_backup(args: &[String]) -> u8 {
    let Some(sub) = args.first().map(String::as_str) else {
        eprintln!("Usage: opentally backup <create|verify> ...");
        return EXIT_ERROR;
    };
    let json = has_flag(args, "--json");
    match sub {
        "create" => {
            let Some(db_path) = flag_value(args, "--db") else {
                eprintln!("Missing --db <SQLITE>");
                return EXIT_ERROR;
            };
            let Some(out_path) = flag_value(args, "--out") else {
                eprintln!("Missing --out <PATH>");
                return EXIT_ERROR;
            };
            let db = match Database::open(PathBuf::from(db_path)) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("Error opening DB: {e}");
                    return EXIT_ERROR;
                }
            };
            if let Some(pass) = flag_value(args, "--passphrase") {
                match BackupService::create_encrypted_backup(&db, out_path, pass) {
                    Ok(m) => {
                        if json {
                            println!("{}", serde_json::to_string_pretty(&m).unwrap());
                        } else {
                            println!(
                                "Encrypted backup written to '{}' (sha256={})",
                                m.backup_path.display(),
                                m.ciphertext_sha256
                            );
                        }
                        EXIT_OK
                    }
                    Err(e) => {
                        eprintln!("Error: {e}");
                        EXIT_ERROR
                    }
                }
            } else {
                match BackupService::create_backup(&db, out_path) {
                    Ok(m) => {
                        if json {
                            println!("{}", serde_json::to_string_pretty(&m).unwrap());
                        } else {
                            println!(
                                "Backup written to '{}' (sha256={})",
                                m.backup_path.display(),
                                m.sha256
                            );
                        }
                        EXIT_OK
                    }
                    Err(e) => {
                        eprintln!("Error: {e}");
                        EXIT_ERROR
                    }
                }
            }
        }
        "verify" => {
            let Some(file) = flag_value(args, "--file") else {
                eprintln!("Missing --file <PATH>");
                return EXIT_ERROR;
            };
            let res = if let Some(pass) = flag_value(args, "--passphrase") {
                BackupService::verify_encrypted_backup(file, pass)
            } else {
                BackupService::verify_sqlite_integrity(file).map(|()| true)
            };
            match res {
                Ok(true) => {
                    if json {
                        println!("{{\"verified\":true}}");
                    } else {
                        println!("Backup '{}' verified successfully.", file);
                    }
                    EXIT_OK
                }
                Ok(false) => EXIT_ERROR,
                Err(e) => {
                    eprintln!("Verification failed: {e}");
                    EXIT_ERROR
                }
            }
        }
        other => {
            eprintln!("Unknown backup subcommand '{other}'");
            EXIT_ERROR
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || has_flag(&args, "--help") || has_flag(&args, "-h") {
        print_help();
        return ExitCode::from(EXIT_OK);
    }
    if has_flag(&args, "--version") || has_flag(&args, "-V") {
        println!("opentally {VERSION}");
        return ExitCode::from(EXIT_OK);
    }

    let code = match args[0].as_str() {
        "presets" => cmd_presets(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "validate" => cmd_validate(&args[1..]),
        "export" => cmd_export(&args[1..]),
        "diff" => cmd_diff(&args[1..]),
        "backup" => cmd_backup(&args[1..]),
        other => {
            eprintln!("Unknown command '{other}'. Run with --help for usage.");
            EXIT_ERROR
        }
    };
    ExitCode::from(code)
}
