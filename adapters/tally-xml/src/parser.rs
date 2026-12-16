use common::{AppError, CompanyId, MasterId, Result};
use master_data::{MasterEntity, MasterKind, MasterSource};
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use sha2::{Digest, Sha256};
use tally_adapter::{ImportResponseSummary, ResponseOutcomeKind};

/// Decodes UTF-8 or UTF-16LE/BE (BOM-aware) bytes returned by Tally XML HTTP server.
pub fn decode_tally_bytes(raw: &[u8]) -> Result<String> {
    if raw.starts_with(&[0xFF, 0xFE]) {
        // UTF-16LE
        let payload = &raw[2..];
        if !payload.len().is_multiple_of(2) {
            return Err(AppError::tally_adapter(
                "ERR_XML_TRUNCATED_UTF16",
                "Odd byte length in UTF-16LE Tally response",
            ));
        }
        let u16s: Vec<u16> = payload
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16(&u16s).map_err(|_| {
            AppError::tally_adapter(
                "ERR_XML_UTF16LE",
                "Invalid UTF-16LE sequence in Tally response",
            )
        })
    } else if raw.starts_with(&[0xFE, 0xFF]) {
        // UTF-16BE
        let payload = &raw[2..];
        if !payload.len().is_multiple_of(2) {
            return Err(AppError::tally_adapter(
                "ERR_XML_TRUNCATED_UTF16",
                "Odd byte length in UTF-16BE Tally response",
            ));
        }
        let u16s: Vec<u16> = payload
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16(&u16s).map_err(|_| {
            AppError::tally_adapter(
                "ERR_XML_UTF16BE",
                "Invalid UTF-16BE sequence in Tally response",
            )
        })
    } else {
        let trimmed = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
        String::from_utf8(trimmed.to_vec()).map_err(|_| {
            AppError::tally_adapter("ERR_XML_UTF8", "Invalid UTF-8 sequence in Tally response")
        })
    }
}

fn check_xxe_safety(xml: &str) -> Result<()> {
    let upper = xml.to_ascii_uppercase();
    if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
        return Err(AppError::security(
            "ERR_XML_XXE_FORBIDDEN",
            "Rejected XML containing DOCTYPE or ENTITY declarations",
        ));
    }
    Ok(())
}

/// Parses both TallyPrime `<IMPORTRESULT>` and legacy `<RESPONSE>` blocks safely.
/// Truncated, malformed, HTML, or empty responses return `ResponseOutcomeKind::Uncertain`.
pub fn parse_import_response_xml(
    raw_bytes: &[u8],
    http_status: Option<u16>,
) -> Result<ImportResponseSummary> {
    let mut hasher = Sha256::new();
    hasher.update(raw_bytes);
    let raw_sha256 = hex::encode(hasher.finalize());

    let xml = match decode_tally_bytes(raw_bytes) {
        Ok(s) => s,
        Err(e) => {
            return Ok(ImportResponseSummary {
                http_status,
                outcome_kind: ResponseOutcomeKind::Uncertain,
                created: 0,
                altered: 0,
                deleted: 0,
                combined: 0,
                ignored: 0,
                errors: 0,
                cancelled: 0,
                exceptions: 0,
                last_vch_id: None,
                last_mid: None,
                line_errors: vec![e.message().to_owned()],
                raw_sha256,
                notes: "Failed to decode Tally response bytes; outcome uncertain".to_owned(),
            });
        }
    };

    check_xxe_safety(&xml)?;

    if xml.trim().is_empty() || xml.to_ascii_lowercase().contains("<html") {
        return Ok(ImportResponseSummary {
            http_status,
            outcome_kind: ResponseOutcomeKind::Uncertain,
            created: 0,
            altered: 0,
            deleted: 0,
            combined: 0,
            ignored: 0,
            errors: 0,
            cancelled: 0,
            exceptions: 0,
            last_vch_id: None,
            last_mid: None,
            line_errors: Vec::new(),
            raw_sha256,
            notes: "Empty or HTML response received instead of Tally XML; outcome uncertain"
                .to_owned(),
        });
    }

    let mut reader = Reader::from_str(&xml);
    let mut stack: Vec<String> = Vec::new();
    let mut current_text = String::new();

    let mut saw_result_block = false;
    let mut created = 0usize;
    let mut altered = 0usize;
    let mut deleted = 0usize;
    let mut combined = 0usize;
    let mut ignored = 0usize;
    let mut errors = 0usize;
    let mut cancelled = 0usize;
    let mut exceptions = 0usize;
    let mut last_vch_id = None;
    let mut last_mid = None;
    let mut line_errors = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = e.name().as_ref().to_ascii_uppercase();
                if tag == "IMPORTRESULT" || tag == "RESPONSE" {
                    saw_result_block = true;
                }
                stack.push(tag);
                current_text.clear();
            }
            Ok(Event::Text(e)) => {
                let raw = e.xml_content(XmlVersion::Implicit1_0);
                if let Ok(t) = unescape(&raw) {
                    current_text.push_str(&t);
                } else {
                    current_text.push_str(&raw);
                }
            }
            Ok(Event::End(_)) => {
                if let Some(tag) = stack.pop() {
                    let val = current_text.trim();
                    match tag.as_str() {
                        "CREATED" => created += val.parse::<usize>().unwrap_or(0),
                        "ALTERED" => altered += val.parse::<usize>().unwrap_or(0),
                        "DELETED" => deleted += val.parse::<usize>().unwrap_or(0),
                        "COMBINED" => combined += val.parse::<usize>().unwrap_or(0),
                        "IGNORED" => ignored += val.parse::<usize>().unwrap_or(0),
                        "ERRORS" => errors += val.parse::<usize>().unwrap_or(0),
                        "CANCELLED" => cancelled += val.parse::<usize>().unwrap_or(0),
                        "EXCEPTIONS" => exceptions += val.parse::<usize>().unwrap_or(0),
                        "LASTVCHID" if !val.is_empty() => last_vch_id = Some(val.to_owned()),
                        "LASTMID" if !val.is_empty() => last_mid = Some(val.to_owned()),
                        "LINEERROR" if !val.is_empty() => {
                            saw_result_block = true;
                            line_errors.push(val.to_owned());
                        }
                        _ => {}
                    }
                    current_text.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Ok(ImportResponseSummary {
                    http_status,
                    outcome_kind: ResponseOutcomeKind::Uncertain,
                    created,
                    altered,
                    deleted,
                    combined,
                    ignored,
                    errors,
                    cancelled,
                    exceptions,
                    last_vch_id,
                    last_mid,
                    line_errors: vec![format!("Malformed/truncated XML: {e}")],
                    raw_sha256,
                    notes: "XML parse failed mid-stream; outcome uncertain".to_owned(),
                });
            }
            _ => {}
        }
    }

    let outcome_kind = if !saw_result_block || !stack.is_empty() {
        ResponseOutcomeKind::Uncertain
    } else if errors > 0 || exceptions > 0 || !line_errors.is_empty() || ignored > 0 {
        ResponseOutcomeKind::PartialOrErrors
    } else {
        ResponseOutcomeKind::Clear
    };

    Ok(ImportResponseSummary {
        http_status,
        outcome_kind,
        created,
        altered,
        deleted,
        combined,
        ignored,
        errors,
        cancelled,
        exceptions,
        last_vch_id,
        last_mid,
        line_errors,
        raw_sha256,
        notes: if !stack.is_empty() {
            "Truncated XML response (unclosed tags at EOF); outcome uncertain".to_owned()
        } else if saw_result_block {
            "Parsed Tally XML response".to_owned()
        } else {
            "Response lacked <IMPORTRESULT> or <RESPONSE> counters; outcome uncertain".to_owned()
        },
    })
}

/// Parses `<COMPANY>` names from a Tally `List of Companies` XML export.
pub fn parse_companies_xml(raw_bytes: &[u8]) -> Result<Vec<String>> {
    let xml = decode_tally_bytes(raw_bytes)?;
    check_xxe_safety(&xml)?;

    let mut reader = Reader::from_str(&xml);
    let mut in_company = false;
    let mut in_name = false;
    let mut text = String::new();
    let mut companies = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = e.name().as_ref().to_ascii_uppercase();
                if tag == "COMPANY" {
                    in_company = true;
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case("NAME") {
                            if let Ok(v) = attr.normalized_value(XmlVersion::Implicit1_0) {
                                let t = v.trim();
                                if !t.is_empty() && !companies.contains(&t.to_owned()) {
                                    companies.push(t.to_owned());
                                }
                            }
                        }
                    }
                } else if in_company && tag == "NAME" {
                    in_name = true;
                    text.clear();
                }
            }
            Ok(Event::Text(e)) if in_name => {
                let raw = e.xml_content(XmlVersion::Implicit1_0);
                if let Ok(t) = unescape(&raw) {
                    text.push_str(&t);
                } else {
                    text.push_str(&raw);
                }
            }
            Ok(Event::End(e)) => {
                let tag = e.name().as_ref().to_ascii_uppercase();
                if tag == "NAME" && in_name {
                    let t = text.trim();
                    if !t.is_empty() && !companies.contains(&t.to_owned()) {
                        companies.push(t.to_owned());
                    }
                    in_name = false;
                    text.clear();
                } else if tag == "COMPANY" {
                    in_company = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(AppError::tally_adapter(
                    "ERR_TALLY_COMPANY_XML",
                    format!("Failed parsing Tally companies XML: {e}"),
                ));
            }
            _ => {}
        }
    }
    Ok(companies)
}

/// Parses `<LEDGER>` and `<GROUP>` masters from a Tally `List of Accounts` XML export.
pub fn parse_masters_xml(company_id: CompanyId, raw_bytes: &[u8]) -> Result<Vec<MasterEntity>> {
    let xml = decode_tally_bytes(raw_bytes)?;
    check_xxe_safety(&xml)?;

    let mut reader = Reader::from_str(&xml);
    let mut current_kind: Option<MasterKind> = None;
    let mut current_name: Option<String> = None;
    let mut current_parent: Option<String> = None;
    let mut active_field: Option<String> = None;
    let mut text = String::new();
    let mut out = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = e.name().as_ref().to_ascii_uppercase();
                if current_kind.is_none() && (tag == "LEDGER" || tag == "GROUP") {
                    current_kind = Some(if tag == "LEDGER" {
                        MasterKind::Ledger
                    } else {
                        MasterKind::Group
                    });
                    current_name = None;
                    current_parent = None;
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case("NAME") {
                            if let Ok(v) = attr.normalized_value(XmlVersion::Implicit1_0) {
                                let t = v.trim();
                                if !t.is_empty() {
                                    current_name = Some(t.to_owned());
                                }
                            }
                        }
                    }
                } else if current_kind.is_some() && (tag == "NAME" || tag == "PARENT") {
                    active_field = Some(tag);
                    text.clear();
                }
            }
            Ok(Event::Text(e)) if active_field.is_some() => {
                let raw = e.xml_content(XmlVersion::Implicit1_0);
                if let Ok(t) = unescape(&raw) {
                    text.push_str(&t);
                } else {
                    text.push_str(&raw);
                }
            }
            Ok(Event::End(e)) => {
                let tag = e.name().as_ref().to_ascii_uppercase();
                if active_field.as_deref() == Some(tag.as_str()) {
                    let t = text.trim();
                    if !t.is_empty() {
                        if tag == "NAME" && current_name.is_none() {
                            current_name = Some(t.to_owned());
                        } else if tag == "PARENT" {
                            current_parent = Some(t.to_owned());
                        }
                    }
                    active_field = None;
                    text.clear();
                } else if (tag == "LEDGER" && current_kind == Some(MasterKind::Ledger))
                    || (tag == "GROUP" && current_kind == Some(MasterKind::Group))
                {
                    if let (Some(kind), Some(name)) = (current_kind, current_name.take()) {
                        out.push(MasterEntity {
                            id: MasterId::new(),
                            company_id,
                            kind,
                            name,
                            parent_name: current_parent.take(),
                            source: MasterSource::TallySnapshot,
                        });
                    }
                    current_kind = None;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(AppError::tally_adapter(
                    "ERR_TALLY_MASTER_XML",
                    format!("Failed parsing Tally masters XML: {e}"),
                ));
            }
            _ => {}
        }
    }

    Ok(out)
}
