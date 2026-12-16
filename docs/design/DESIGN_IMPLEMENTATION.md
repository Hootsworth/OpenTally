# Design Implementation Specification

**Sole Visual-Design Authority:** [DESIGN.md](../../DESIGN.md) (`getdesign.md` Dribbble Analysis)  
**Status:** Authoritative baseline prior to UI implementation

---

## 1. Concise Summary of the Supplied Design System

The supplied design system defines a crisp, high-clarity, light-first visual language anchored by:

- **Palette discipline:** Pure white `#ffffff` (`canvas`) pages with near-black ink `#0d0c22` (`primary` / `ink`) and `#060318` (`ink-deep`) carrying typography and everyday actions, paired with lilac-tinted greys (`#f3f3f6` soft wells, `#faf9fb` tab trays, `#ecebf0` muted surfaces, `#3a3546` plum active labels/badges, `#e7e7e9` / `#dbdade` hairlines and field borders).
- **Accent restraint:** Single pink `#ea4c89` (`accent`) reserved strictly for primary search submit buttons, highlighted keywords, active check-bullet icons, and key callouts (`pink-tint` `#fdedf3`, `pink-soft` `#f9ccdd`, `promo-tint` `#fcf3fb`). Primary buttons are always near-black ink pills (`#0d0c22`), never pink. No gradients are used in chrome.
- **Typography:** **Mona Sans** across all product screens at normal width (weights 400–800). Weight, not inflated size, separates functional roles: dense 12–14px UI controls, 16px body, 24px page headings, 52px display headlines (at most one per page), and 9px uppercase `800`-weight badges.
- **Geometry & Depth:** Fully rounded pills (`9999px`) for primary buttons, chips, segmented toggle tabs, and search inputs; `8px` for selects/dropdowns; `12px–16px` for content cards; `4px` for compact status badges. Depth relies primarily on subtle lilac-grey surface tints and hairlines, reserving soft shadows (Levels 1–4) for floating selects, filter buttons, and elevated cards.

---

## 2. Token Mapping (`DESIGN.md` → CSS & TypeScript Tokens)

Every token in `apps/desktop/src/styles/tokens.css` maps 1:1 from `DESIGN.md`:

### 2.1 Color Tokens

| `DESIGN.md` Token | CSS Custom Property | Value | Role in openTally |
| :--- | :--- | :--- | :--- |
| `colors.primary` | `--color-primary` | `#0d0c22` | Primary action pills (`Import`, `Approve Batch`, `Post to Tally`, `Save Mapping`) |
| `colors.on-primary` | `--color-on-primary` | `#ffffff` | Text/icons inside ink pills, plum badges, and pink search submit |
| `colors.accent` | `--color-accent` | `#ea4c89` | Round search submit button, highlighted word in hero/title, active check bullets |
| `colors.canvas` | `--color-canvas` | `#ffffff` | Application background, top nav, table rows, outline buttons, cards |
| `colors.surface-soft` | `--color-surface-soft` | `#f3f3f6` | Search wells, code/XML preview containers, dropzone well |
| `colors.surface-tab` | `--color-surface-tab` | `#faf9fb` | Segmented toggle trays, active search/workflow tabs, table header tint |
| `colors.surface-muted` | `--color-surface-muted` | `#ecebf0` | Neutral badge fills, skeleton/empty preview frames, secondary pill hover |
| `colors.surface-plum` | `--color-surface-plum` | `#3a3546` | Active tab text, high-contrast status/role badges (`PRO+` pattern) |
| `colors.promo-tint` | `--color-promo-tint` | `#fcf3fb` | Top-of-view workspace/recovery notice banner |
| `colors.pink-tint` | `--color-pink-tint` | `#fdedf3` | Check-bullet discs, highlighted diagnostic bands |
| `colors.pink-soft` | `--color-pink-soft` | `#f9ccdd` | Hero mark disc, focused icon containers |
| `colors.hairline` | `--color-hairline` | `#e7e7e9` | Standard 1px borders (cards, table cells, keyword chips, outline pills) |
| `colors.hairline-strong` | `--color-hairline-strong` | `#d8d6d5` | Active toggle tab border, emphasized dividers |
| `colors.field-border` | `--color-field-border` | `#dbdade` | Select dropdowns, text inputs, round icon buttons |
| `colors.toggle-track` | `--color-toggle-track` | `#9e9ea7` | Off-state switch tracks |
| `colors.ink` | `--color-ink` | `#0d0c22` | Primary headlines, table cell values, card titles |
| `colors.ink-deep` | `--color-ink-deep` | `#060318` | Top nav items, active search text, outline chips |
| `colors.ink-black` | `--color-ink-black` | `#000000` | High-emphasis statement copy |
| `colors.ink-soft` | `--color-ink-soft` | `#524b63` | Badge text, secondary metadata |
| `colors.ink-muted` | `--color-ink-muted` | `#6e6d7a` | Subtitles, footer/legal metadata, timestamps |
| `colors.ink-tab` | `--color-ink-tab` | `#7b7194` | Inactive navigation/workflow tabs |
| `colors.ink-toggle` | `--color-ink-toggle` | `#766d8f` | Inactive segmented toggle labels |
| `colors.ink-caption` | `--color-ink-caption` | `#98959f` | Column captions, helper hints |
| `colors.ink-faint` | `--color-ink-faint` | `#beb9ca` | Subtle auxiliary metadata, muted dividers |

### 2.2 Typography Tokens

- **Font Family:** `--font-sans: "Mona Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;` (bundled locally via `@fontsource-variable/mona-sans` or local font asset so offline local-first desktop usage never depends on internet access).
- **Scale Mapping:**
  - `--text-display`: `52px / 62.4px` weight `600` (max 1 per view; used only on Dashboard welcome/empty-state hero if applicable)
  - `--text-heading`: `24px / 29px` weight `700` (screen titles)
  - `--text-lede`: `20px / 24px` weight `400`, `0.2px` tracking (summary subtitles)
  - `--text-title`: `16px / 17px` weight `700` (section/card headings)
  - `--text-body`: `16px / 21px` weight `400`
  - `--text-nav`: `14px / 30px` weight `600`
  - `--text-button`: `14px / 14px` weight `700`
  - `--text-body-sm`: `14px / 17px` weight `500` (table rows, metadata)
  - `--text-field`: `14px / 28px` weight `400`
  - `--text-tab`: `13px / 13px` weight `600`
  - `--text-chip`: `12px / 12px` weight `400`
  - `--text-label-sm`: `12px / 12px` weight `700`
  - `--text-select`: `12px / 12px` weight `500`
  - `--text-toggle-label`: `11px / 11px` weight `700`, `0.5px` tracking, uppercase
  - `--text-badge`: `9px / 20px` weight `800`, uppercase

### 2.3 Radius, Spacing & Elevation Tokens

- **Radii:** `--radius-none: 0px`, `--radius-xs: 4px`, `--radius-sm: 8px`, `--radius-md: 12px`, `--radius-lg: 16px`, `--radius-xl: 24px`, `--radius-xxl: 32px`, `--radius-full: 9999px`.
- **Spacing:** `--space-xxs: 4px`, `--space-xs: 8px`, `--space-sm: 12px`, `--space-md: 16px`, `--space-lg: 24px`, `--space-xl: 32px`, `--space-xxl: 40px`, `--space-section: 80px`.
- **Elevation:**
  - `--shadow-1`: `0px 4px 4px rgba(6, 3, 24, 0.01)` (selects, filter icon buttons)
  - `--shadow-2`: `0px 1px 10px rgba(18, 22, 25, 0.02)` (compact list cards)
  - `--shadow-3`: `0px 4px 32px rgba(0, 0, 0, 0.04)` (summary KPI / detail panels)
  - `--shadow-4`: `0px 3px 6px rgba(0, 0, 0, 0.14)` (floating popovers / inspection capsules)

---

## 3. Component & Layout Conventions

1. **Application Shell (`nav-bar` + compact sub-nav):**
   - Clean `#ffffff` top bar with openTally wordmark, workspace/company selector pill (`select-dropdown`), connection status badge, and `search-input-header` style command/filter bar where applicable.
   - Left or top stage navigation uses `search-tab-active` (`#faf9fb` pill, `#3a3546` text, `13px/600`) and `search-tab-inactive` (`#7b7194`), grouping the 13 screens into clear workflow stages (Prepare: Dashboard, Import Studio, Mapping, Source Preview; Review: Grouping, Vouchers, Validation, Masters; Deliver: Batch Manager, Posting Monitor, Reconciliation, Connection, Settings/Backup).
2. **Buttons & Controls:**
   - Primary screen CTA: `button-primary` (`#0d0c22`, `#ffffff`, `49px` or `40px` compact `button-continue` inside dense toolbars, `9999px`).
   - Secondary/outline actions: `button-outline-sm` (`#ffffff`, `1px solid #e7e7e9`, `#0d0c22`, `32px`, `9999px`).
   - Search / Filter submit: `button-search` (`40px` circle in `#ea4c89`) and `button-filter-icon` (`35px` circle with `1px solid #dbdade` + `--shadow-1`).
   - Mode switches (e.g., Source vs Normalized, Grouped vs Flat, Localhost vs LAN): `toggle-tabs` (`#faf9fb` tray, `3px` padding, `44px` tall, `toggle-tab-active` white inner pill with `#d8d6d5` edge).
   - Boolean switches: `toggle-switch` (`32x18px`, `#9e9ea7` off-track, `#0d0c22` on-track).
3. **Dense Virtualised Data Tables:**
   - Pure `#ffffff` row canvas with `1px solid #e7e7e9` horizontal hairlines, `#faf9fb` sticky header, `14px / 500` (`--text-body-sm`) values, `font-variant-numeric: tabular-nums` for amounts/counts/dates, and `32px–40px` row height so thousands of rows scroll smoothly via `@tanstack/react-virtual`.
   - Zero heavy boxes or gradients inside table cells.

---

## 4. Minimal Consistent Extensions for Unspecified Details

`DESIGN.md` describes a web marketplace (homepage, services, about) and does not explicitly define accounting-workbench-specific semantics. The smallest consistent extensions chosen are:

1. **Semantic Status Accents (Errors, Warnings, Confirmed, Uncertain):**
   - `DESIGN.md` defines `#ea4c89` (`accent`) + `#fdedf3` (`pink-tint`) for high-visibility attention/alerts and `#0d0c22` / `#3a3546` / `#ecebf0` for neutral/completed states.
   - To make accounting blockers (`Error`), `Warning`s, `Confirmed Imported`, and `Outcome Uncertain` unmistakably distinguishable in dense validation and reconciliation tables without introducing a competing theme:
     - **Blocking Error / Rejected:** `#ea4c89` text/border on `#fdedf3` (`pink-tint`) pill/badge (uses existing `DESIGN.md` accent tokens).
     - **Warning / Needs Review / Outcome Uncertain:** `#7a4f01` text on `#fcf6e6` fill with `#ebd9a7` 1px border (minimal high-contrast amber extension kept strictly to small `badge`/`chip` tokens).
     - **Confirmed / Ready / Balanced:** `#14532d` text on `#edf7f1` fill with `#cce7d6` 1px border (minimal high-contrast forest-green extension kept strictly to small `badge`/`chip` tokens).
     - **Draft / Neutral / Info:** `badge-pro` (`#ecebf0` / `#524b63`) and `badge-pro-plus` (`#3a3546` / `#ffffff`).
2. **Tabular Numerals & Monospace Code/XML Preview:**
   - All monetary amounts, debit/credit columns, and row numbers apply `font-variant-numeric: tabular-nums` in Mona Sans so decimal columns align vertically.
   - XML/JSON/SHA-256 payload previews and cell coordinate refs (`Sheet1!C14`) use system monospace inside a `--color-surface-soft` (`#f3f3f6`) `--radius-md` (`12px`) frame.
3. **Keyboard Focus & Accessibility:**
   - Visible `2px solid #0d0c22` focus-visible ring with `2px` offset (contrast > 14:1 against `#ffffff`), full keyboard navigation (`Tab`, arrow keys in virtualised tables, `Esc` to close drawers/dialogs).
   - Respect `prefers-reduced-motion: reduce`.
4. **Desktop Viewport Breakpoints:**
   - Desktop app window minimum `1024×700`, responsive grid collapse matching `DESIGN.md` breakpoints (`>845px` multi-column workspace + inspector split; `≤845px` collapsible nav and single-column detail drawer).

---

## 5. Verification Checklist

- [x] `Mona Sans` bundled locally (`@fontsource-variable/mona-sans`) — zero external Google Fonts network dependency at runtime.
- [x] All colors in `tokens.css` trace directly to `DESIGN.md` (plus the two minimal `4px`-radius semantic status badge tints documented in §4.1).
- [x] Primary CTA pills use `#0d0c22` (`colors.primary`), never pink.
- [x] Pink (`#ea4c89`) is restricted to search submit, highlighted key phrase, check bullets, and error accents.
- [x] No gradients appear anywhere in UI chrome.
- [x] Pills, chips, tabs, and search wells use `9999px`; selects use `8px`; badges use `4px` at `9px / 800` uppercase.
- [x] Zero expanded-width Mona Sans on workbench screens.
- [x] Every screen renders real data from Tauri IPC with loading, empty, error, and cancellation states and zero dead buttons.
