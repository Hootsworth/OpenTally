use accounting::{CanonicalVoucher, EntryDirection};
use common::{AppError, Result};
use master_data::{sort_masters_for_import, MasterEntity, MasterKind};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::fmt::Write as _;

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

/// Validates that generated XML is well-formed and free of DTD/entity declarations.
pub fn validate_well_formed_xml(xml: &str) -> Result<()> {
    let upper = xml.to_ascii_uppercase();
    if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
        return Err(AppError::security(
            "ERR_XML_DTD_FORBIDDEN",
            "DTD and ENTITY declarations are forbidden in Tally XML",
        ));
    }
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => {
                return Err(AppError::tally_adapter(
                    "ERR_XML_MALFORMED",
                    format!("Generated XML failed well-formedness check: {e}"),
                ));
            }
        }
    }
    Ok(())
}

/// Serializes topologically ordered masters into official Tally `All Masters` Import XML.
pub fn serialize_masters_xml(company_name: &str, masters: &[MasterEntity]) -> Result<String> {
    if company_name.trim().is_empty() {
        return Err(AppError::validation(
            "ERR_TALLY_COMPANY_EMPTY",
            "Target Tally company name cannot be empty",
        ));
    }
    let ordered = sort_masters_for_import(masters)?;
    let mut out = String::with_capacity(ordered.len() * 256 + 512);
    out.push_str("<ENVELOPE>\n");
    out.push_str("  <HEADER>\n");
    out.push_str("    <VERSION>1</VERSION>\n");
    out.push_str("    <TALLYREQUEST>Import</TALLYREQUEST>\n");
    out.push_str("    <TYPE>Data</TYPE>\n");
    out.push_str("    <ID>All Masters</ID>\n");
    out.push_str("  </HEADER>\n");
    out.push_str("  <BODY>\n");
    out.push_str("    <DESC>\n");
    out.push_str("      <STATICVARIABLES>\n");
    let _ = writeln!(
        out,
        "        <SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>",
        esc(company_name)
    );
    out.push_str("      </STATICVARIABLES>\n");
    out.push_str("    </DESC>\n");
    out.push_str("    <DATA>\n");
    out.push_str("      <TALLYMESSAGE xmlns:UDF=\"TallyUDF\">\n");

    for m in &ordered {
        match m.kind {
            MasterKind::Group => {
                let _ = writeln!(
                    out,
                    "        <GROUP NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                if let Some(parent) = &m.parent_name {
                    let _ = writeln!(out, "          <PARENT>{}</PARENT>", esc(parent));
                }
                out.push_str("        </GROUP>\n");
            }
            MasterKind::Ledger | MasterKind::TaxLedger => {
                let _ = writeln!(
                    out,
                    "        <LEDGER NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                let parent = m.parent_name.as_deref().unwrap_or("Suspense A/c");
                let _ = writeln!(out, "          <PARENT>{}</PARENT>", esc(parent));
                out.push_str("        </LEDGER>\n");
            }
            MasterKind::CostCategory => {
                let _ = writeln!(
                    out,
                    "        <COSTCATEGORY NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                out.push_str("        </COSTCATEGORY>\n");
            }
            MasterKind::CostCentre => {
                let _ = writeln!(
                    out,
                    "        <COSTCENTRE NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                if let Some(parent) = &m.parent_name {
                    let _ = writeln!(out, "          <CATEGORY>{}</CATEGORY>", esc(parent));
                }
                out.push_str("        </COSTCENTRE>\n");
            }
            MasterKind::UnitOfMeasure => {
                let _ = writeln!(
                    out,
                    "        <UNIT NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                out.push_str("        </UNIT>\n");
            }
            MasterKind::StockGroup => {
                let _ = writeln!(
                    out,
                    "        <STOCKGROUP NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                if let Some(parent) = &m.parent_name {
                    let _ = writeln!(out, "          <PARENT>{}</PARENT>", esc(parent));
                }
                out.push_str("        </STOCKGROUP>\n");
            }
            MasterKind::StockItem => {
                let _ = writeln!(
                    out,
                    "        <STOCKITEM NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                if let Some(parent) = &m.parent_name {
                    let _ = writeln!(out, "          <PARENT>{}</PARENT>", esc(parent));
                }
                out.push_str("        </STOCKITEM>\n");
            }
            MasterKind::Godown => {
                let _ = writeln!(
                    out,
                    "        <GODOWN NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                if let Some(parent) = &m.parent_name {
                    let _ = writeln!(out, "          <PARENT>{}</PARENT>", esc(parent));
                }
                out.push_str("        </GODOWN>\n");
            }
            MasterKind::VoucherType => {
                let _ = writeln!(
                    out,
                    "        <VOUCHERTYPE NAME=\"{}\" ACTION=\"Create\">",
                    esc(&m.name)
                );
                let _ = writeln!(out, "          <NAME>{}</NAME>", esc(&m.name));
                if let Some(parent) = &m.parent_name {
                    let _ = writeln!(out, "          <PARENT>{}</PARENT>", esc(parent));
                }
                out.push_str("        </VOUCHERTYPE>\n");
            }
        }
    }

    out.push_str("      </TALLYMESSAGE>\n");
    out.push_str("    </DATA>\n");
    out.push_str("  </BODY>\n");
    out.push_str("</ENVELOPE>\n");

    validate_well_formed_xml(&out)?;
    Ok(out)
}

/// Serializes balanced canonical vouchers into official Tally `Vouchers` Import Data XML.
pub fn serialize_vouchers_xml(company_name: &str, vouchers: &[CanonicalVoucher]) -> Result<String> {
    if company_name.trim().is_empty() {
        return Err(AppError::validation(
            "ERR_TALLY_COMPANY_EMPTY",
            "Target Tally company name cannot be empty",
        ));
    }

    let mut out = String::with_capacity(vouchers.len() * 1024 + 512);
    out.push_str("<ENVELOPE>\n");
    out.push_str("  <HEADER>\n");
    out.push_str("    <TALLYREQUEST>Import Data</TALLYREQUEST>\n");
    out.push_str("  </HEADER>\n");
    out.push_str("  <BODY>\n");
    out.push_str("    <IMPORTDATA>\n");
    out.push_str("      <REQUESTDESC>\n");
    out.push_str("        <REPORTNAME>Vouchers</REPORTNAME>\n");
    out.push_str("        <STATICVARIABLES>\n");
    let _ = writeln!(
        out,
        "          <SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>",
        esc(company_name)
    );
    out.push_str("        </STATICVARIABLES>\n");
    out.push_str("      </REQUESTDESC>\n");
    out.push_str("      <REQUESTDATA>\n");

    for v in vouchers {
        if !v.is_balanced()? {
            return Err(AppError::accounting(
                "ERR_XML_UNBALANCED_VOUCHER",
                format!("Refusing to serialize unbalanced voucher {}", v.id),
            ));
        }

        let guid = format!("openTally-{}", v.id);
        let vtype = v.voucher_type.as_str();
        let date_ymd = v.voucher_date.format("%Y%m%d").to_string();

        out.push_str("        <TALLYMESSAGE xmlns:UDF=\"TallyUDF\">\n");
        let _ = writeln!(
            out,
            "          <VOUCHER REMOTEID=\"{}\" VCHTYPE=\"{}\" ACTION=\"Create\">",
            esc(&guid),
            esc(vtype)
        );
        let _ = writeln!(out, "            <DATE>{date_ymd}</DATE>");
        let _ = writeln!(out, "            <GUID>{}</GUID>", esc(&guid));
        let _ = writeln!(
            out,
            "            <VOUCHERTYPENAME>{}</VOUCHERTYPENAME>",
            esc(vtype)
        );
        if !v.voucher_number.trim().is_empty() {
            let _ = writeln!(
                out,
                "            <VOUCHERNUMBER>{}</VOUCHERNUMBER>",
                esc(&v.voucher_number)
            );
        }
        if !v.reference.trim().is_empty() {
            let _ = writeln!(
                out,
                "            <REFERENCE>{}</REFERENCE>",
                esc(&v.reference)
            );
        }
        if let Some(party) = &v.party_ledger {
            if !party.ledger_name.trim().is_empty() {
                let _ = writeln!(
                    out,
                    "            <PARTYLEDGERNAME>{}</PARTYLEDGERNAME>",
                    esc(&party.ledger_name)
                );
            }
        }
        if !v.narration.trim().is_empty() {
            let _ = writeln!(
                out,
                "            <NARRATION>{}</NARRATION>",
                esc(&v.narration)
            );
        }

        if let Some(tax) = v.tax_details.first() {
            if let Some(gstin) = tax
                .party_gstin
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = writeln!(out, "            <PARTYGSTIN>{}</PARTYGSTIN>", esc(gstin));
            }
            if let Some(pos) = tax
                .place_of_supply
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = writeln!(
                    out,
                    "            <PLACEOFSUPPLY>{}</PLACEOFSUPPLY>",
                    esc(pos)
                );
            }
            if tax.reverse_charge {
                out.push_str(
                    "            <ISREVERSECHARGEAPPLICABLE>Yes</ISREVERSECHARGEAPPLICABLE>\n",
                );
            }
            if let Some(orig_no) = tax
                .original_invoice_number
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = writeln!(
                    out,
                    "            <ORIGINALINVOICENUMBER>{}</ORIGINALINVOICENUMBER>",
                    esc(orig_no)
                );
            }
            if let Some(orig_date) = tax.original_invoice_date {
                let _ = writeln!(
                    out,
                    "            <ORIGINALINVOICEDATE>{}</ORIGINALINVOICEDATE>",
                    orig_date.format("%Y%m%d")
                );
            }
            if let Some(hsn) = tax
                .hsn_sac
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = writeln!(out, "            <HSNCODE>{}</HSNCODE>", esc(hsn));
            }
        }

        if !v.inventory_lines.is_empty() {
            out.push_str("            <ISINVOICE>Yes</ISINVOICE>\n");
        }

        for entry in &v.entries {
            let (is_deemed_positive, sign_prefix) = match entry.direction {
                EntryDirection::Debit => ("Yes", "-"),
                EntryDirection::Credit => ("No", ""),
            };
            let amt_str = format!("{sign_prefix}{}", entry.amount.to_canonical_string());

            out.push_str("            <ALLLEDGERENTRIES.LIST>\n");
            let _ = writeln!(
                out,
                "              <LEDGERNAME>{}</LEDGERNAME>",
                esc(&entry.ledger.ledger_name)
            );
            let _ = writeln!(
                out,
                "              <ISDEEMEDPOSITIVE>{is_deemed_positive}</ISDEEMEDPOSITIVE>"
            );
            let _ = writeln!(out, "              <AMOUNT>{amt_str}</AMOUNT>");

            for bill in &entry.bill_allocations {
                let bill_amt = format!("{sign_prefix}{}", bill.amount.to_canonical_string());
                out.push_str("              <BILLALLOCATIONS.LIST>\n");
                let _ = writeln!(out, "                <NAME>{}</NAME>", esc(&bill.bill_name));
                let _ = writeln!(
                    out,
                    "                <BILLTYPE>{}</BILLTYPE>",
                    esc(bill.bill_type.as_tally_str())
                );
                if let Some(cp) = bill
                    .credit_period
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let _ = writeln!(
                        out,
                        "                <BILLCREDITPERIOD>{}</BILLCREDITPERIOD>",
                        esc(cp)
                    );
                }
                let _ = writeln!(out, "                <AMOUNT>{bill_amt}</AMOUNT>");
                out.push_str("              </BILLALLOCATIONS.LIST>\n");
            }

            if !entry.cost_centre_allocations.is_empty() {
                for cc in &entry.cost_centre_allocations {
                    let cc_amt = format!("{sign_prefix}{}", cc.amount.to_canonical_string());
                    out.push_str("              <CATEGORYALLOCATIONS.LIST>\n");
                    let _ = writeln!(
                        out,
                        "                <CATEGORY>{}</CATEGORY>",
                        esc(&cc.category_name)
                    );
                    out.push_str("                <COSTCENTREALLOCATIONS.LIST>\n");
                    let _ = writeln!(
                        out,
                        "                  <NAME>{}</NAME>",
                        esc(&cc.cost_centre_name)
                    );
                    let _ = writeln!(out, "                  <AMOUNT>{cc_amt}</AMOUNT>");
                    out.push_str("                </COSTCENTREALLOCATIONS.LIST>\n");
                    out.push_str("              </CATEGORYALLOCATIONS.LIST>\n");
                }
            }

            out.push_str("            </ALLLEDGERENTRIES.LIST>\n");
        }

        if !v.inventory_lines.is_empty() {
            let is_purchase = matches!(
                v.voucher_type,
                accounting::VoucherType::Purchase | accounting::VoucherType::DebitNote
            );
            let (item_deemed, item_sign) = if is_purchase {
                ("Yes", "-")
            } else {
                ("No", "")
            };
            for item in &v.inventory_lines {
                let item_amt = format!("{item_sign}{}", item.amount.to_canonical_string());
                let qty_str = format!("{} {}", item.quantity, esc(&item.unit_name));
                let rate_str = format!(
                    "{}/{}",
                    item.rate.to_canonical_string(),
                    esc(&item.unit_name)
                );

                out.push_str("            <ALLINVENTORYENTRIES.LIST>\n");
                let _ = writeln!(
                    out,
                    "              <STOCKITEMNAME>{}</STOCKITEMNAME>",
                    esc(&item.stock_item_name)
                );
                let _ = writeln!(
                    out,
                    "              <ISDEEMEDPOSITIVE>{item_deemed}</ISDEEMEDPOSITIVE>"
                );
                let _ = writeln!(out, "              <RATE>{rate_str}</RATE>");
                if let Some(disc) = item.discount_percent {
                    let _ = writeln!(out, "              <DISCOUNT>{disc}</DISCOUNT>");
                }
                let _ = writeln!(out, "              <ACTUALQTY>{qty_str}</ACTUALQTY>");
                let _ = writeln!(out, "              <BILLEDQTY>{qty_str}</BILLEDQTY>");
                let _ = writeln!(out, "              <AMOUNT>{item_amt}</AMOUNT>");

                if item.godown_name.is_some()
                    || item.batch_name.is_some()
                    || item.expiry_date.is_some()
                {
                    out.push_str("              <BATCHALLOCATIONS.LIST>\n");
                    if let Some(godown) = item
                        .godown_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let _ = writeln!(
                            out,
                            "                <GODOWNNAME>{}</GODOWNNAME>",
                            esc(godown)
                        );
                    }
                    let batch = item
                        .batch_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Primary Batch");
                    let _ = writeln!(out, "                <BATCHNAME>{}</BATCHNAME>", esc(batch));
                    if let Some(mfg) = item.mfg_date {
                        let _ = writeln!(
                            out,
                            "                <MFDON>{}</MFDON>",
                            mfg.format("%Y%m%d")
                        );
                    }
                    if let Some(exp) = item.expiry_date {
                        let _ = writeln!(
                            out,
                            "                <EXPIRYPERIOD>{}</EXPIRYPERIOD>",
                            exp.format("%Y%m%d")
                        );
                    }
                    let _ = writeln!(out, "                <AMOUNT>{item_amt}</AMOUNT>");
                    out.push_str("              </BATCHALLOCATIONS.LIST>\n");
                }

                if let Some(ledger) = item
                    .ledger_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    out.push_str("              <ACCOUNTINGALLOCATIONS.LIST>\n");
                    let _ = writeln!(
                        out,
                        "                <LEDGERNAME>{}</LEDGERNAME>",
                        esc(ledger)
                    );
                    let _ = writeln!(
                        out,
                        "                <ISDEEMEDPOSITIVE>{item_deemed}</ISDEEMEDPOSITIVE>"
                    );
                    let _ = writeln!(out, "                <AMOUNT>{item_amt}</AMOUNT>");
                    out.push_str("              </ACCOUNTINGALLOCATIONS.LIST>\n");
                }

                out.push_str("            </ALLINVENTORYENTRIES.LIST>\n");
            }
        }

        out.push_str("          </VOUCHER>\n");
        out.push_str("        </TALLYMESSAGE>\n");
    }

    out.push_str("      </REQUESTDATA>\n");
    out.push_str("    </IMPORTDATA>\n");
    out.push_str("  </BODY>\n");
    out.push_str("</ENVELOPE>\n");

    validate_well_formed_xml(&out)?;
    Ok(out)
}

#[must_use]
pub fn build_list_companies_xml() -> String {
    r#"<ENVELOPE>
  <HEADER>
    <VERSION>1</VERSION>
    <TALLYREQUEST>Export</TALLYREQUEST>
    <TYPE>Data</TYPE>
    <ID>List of Companies</ID>
  </HEADER>
  <BODY>
    <DESC>
      <STATICVARIABLES>
        <SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>
      </STATICVARIABLES>
      <TDL>
        <TDLMESSAGE>
          <COLLECTION NAME="OpenTallyCompanies" ISMODIFY="No">
            <TYPE>Company</TYPE>
            <FETCH>Name, StartingFrom, BooksFrom</FETCH>
          </COLLECTION>
        </TDLMESSAGE>
      </TDL>
    </DESC>
  </BODY>
</ENVELOPE>"#
        .to_owned()
}

#[must_use]
pub fn build_list_ledgers_xml(company_name: &str) -> String {
    format!(
        r#"<ENVELOPE>
  <HEADER>
    <VERSION>1</VERSION>
    <TALLYREQUEST>Export</TALLYREQUEST>
    <TYPE>Data</TYPE>
    <ID>List of Accounts</ID>
  </HEADER>
  <BODY>
    <DESC>
      <STATICVARIABLES>
        <SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>
        <SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>
      </STATICVARIABLES>
      <TDL>
        <TDLMESSAGE>
          <COLLECTION NAME="OpenTallyLedgers" ISMODIFY="No">
            <TYPE>Ledger</TYPE>
            <FETCH>Name, Parent</FETCH>
          </COLLECTION>
        </TDLMESSAGE>
      </TDL>
    </DESC>
  </BODY>
</ENVELOPE>"#,
        esc(company_name)
    )
}

#[must_use]
pub fn build_verify_vouchers_xml(company_name: &str) -> String {
    format!(
        r#"<ENVELOPE>
  <HEADER>
    <VERSION>1</VERSION>
    <TALLYREQUEST>Export</TALLYREQUEST>
    <TYPE>Collection</TYPE>
    <ID>OpenTallyVerifyVouchers</ID>
  </HEADER>
  <BODY>
    <DESC>
      <STATICVARIABLES>
        <SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>
        <SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>
      </STATICVARIABLES>
      <TDL>
        <TDLMESSAGE>
          <COLLECTION NAME="OpenTallyVerifyVouchers" ISMODIFY="No">
            <TYPE>Voucher</TYPE>
            <FETCH>Guid, RemoteId, VoucherNumber, Date</FETCH>
          </COLLECTION>
        </TDLMESSAGE>
      </TDL>
    </DESC>
  </BODY>
</ENVELOPE>"#,
        esc(company_name)
    )
}
