# Tally Compatibility Matrix

> **Honesty Rule (`DOD.md` §7 & §12):** Compatibility claims require tested fixtures AND controlled live Tally test evidence. Deterministic mock/golden-fixture tests prove payload formatting and parser behavior only — never live Tally compatibility. Any release not tested against a running Tally instance is explicitly marked **`not verified`**.

## Compatibility Matrix

| Tally Product & Release | OS | Interface | Supported Operations (Designed / Fixture-Tested) | Payload Fixture Version | Tested Company Config | Known Limitations | Last Test Date | Live Test Status |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **TallyPrime 7.x** *(latest)* | Windows | XML (File + HTTP :9000), Native JSON (capability-gated) | Master XML import/export, Voucher XML import (Sales, Purchase, Payment, Receipt, Journal, Contra), JSON export/import schema (v1 fixture) | `v1` | Standard Indian GST / non-GST company (target) | Live TallyPrime 7.x instance not present in macOS build environment | 2026-12-16 | **`not verified`** *(golden fixtures & mock HTTP only)* |
| **TallyPrime 1.x – 6.x** | Windows | XML (File + HTTP :9000) | Master XML import/export, Voucher XML import, `IMPORTRESULT` parsing, TDL `List of Companies` / `List of Accounts` | `v1` | Standard company | Native JSON unavailable (`UnsupportedCapability`); XML-only | 2026-12-16 | **`not verified`** *(golden fixtures & mock HTTP only)* |
| **Tally.ERP 9 (6.x)** | Windows | XML (File + HTTP :9000) | Master XML import/export, Voucher XML import, legacy `<RESPONSE>` + `<IMPORTRESULT>` parsing | `v1` | Legacy company | Native JSON unavailable; certain newer GST tags ignored/unsupported depending on 6.x patch | 2026-12-16 | **`not verified`** *(golden fixtures & mock HTTP only)* |

## Verified Protocol Details (From Official Tally Specifications)

1. **Voucher Import XML:** `<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>Vouchers</REPORTNAME><STATICVARIABLES><SVCURRENTCOMPANY>...</SVCURRENTCOMPANY></STATICVARIABLES></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF="TallyUDF">...</TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>`.
2. **Master Import XML:** `<HEADER><VERSION>1</VERSION><TALLYREQUEST>Import</TALLYREQUEST><TYPE>Data</TYPE><ID>All Masters</ID></HEADER>` with `<GROUP>`, `<LEDGER>`, `<COSTCENTRE>`, `<UNIT>`, `<STOCKGROUP>`, `<STOCKITEM>` elements ordered by dependency.
3. **Debit / Credit Convention:**
   - Debit entry: `<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>`, negative `<AMOUNT>` (e.g., `-1000.00`).
   - Credit entry: `<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>`, positive `<AMOUNT>` (e.g., `1000.00`).
   - Sum of `<AMOUNT>` across voucher entries must equal `0`.
4. **Date Format:** `YYYYMMDD`.
5. **Response Formats:** Both `<IMPORTRESULT>` (TallyPrime) and `<RESPONSE>` (legacy/simplified) counters (`CREATED`, `ALTERED`, `DELETED`, `COMBINED`, `IGNORED`, `ERRORS`, `CANCELLED`, `EXCEPTIONS`, `LINEERROR`, `LASTVCHID`, `LASTMID`) are parsed; UTF-8 and UTF-16 BOM responses supported.
6. **JSON Support:** Introduced natively in TallyPrime Release 7.0. Older releases reject JSON or lack native JSON endpoints, so `adapters/tally-json` strictly gates operations on `CapabilitySet.supports_native_json`.
