#let inv = json.decode(sys.inputs.invoice)
#let cur = inv.currency_symbol
#let has-notes = inv.notes != none and inv.notes != ""

#set page(
  paper: "a4",
  fill: white,
  margin: (x: 16mm, top: 14mm, bottom: 16mm),
  footer: [
    #set text(size: 7pt, fill: rgb("#6b7280"))
    #grid(
      columns: (1fr, auto),
      [Computer-generated Tax Invoice · Ownlyst],
      [#inv.invoice_number],
    )
  ],
)
#set text(font: ("Sora", "Inter"), size: 9pt, fill: rgb("#111827"), lang: "en")
#set par(leading: 0.58em)

#let ink = rgb("#111827")
#let muted = rgb("#6b7280")
#let rule = rgb("#d1d5db")
#let accent = rgb("#1e40af")
#let tint = rgb("#f1f5f9")

// Indian numbering system: last 3 digits, then pairs of 2 (12,34,567).
#let group-pairs(digits) = {
  let len = digits.len()
  if len <= 2 {
    digits
  } else {
    group-pairs(digits.slice(0, len - 2)) + "," + digits.slice(len - 2)
  }
}

#let group-indian(digits) = {
  let len = digits.len()
  if len <= 3 {
    digits
  } else {
    group-pairs(digits.slice(0, len - 3)) + "," + digits.slice(len - 3)
  }
}

#let fixed(value) = {
  let rounded = calc.round(value, digits: 2)
  let parts = str(rounded).split(".")
  let whole = group-indian(parts.at(0))
  let decimals = if parts.len() > 1 { parts.at(1) } else { "" }
  if decimals.len() == 0 {
    whole + ".00"
  } else if decimals.len() == 1 {
    whole + "." + decimals + "0"
  } else {
    whole + "." + decimals
  }
}

#let money(value) = cur + fixed(value)

// ---------------------------------------------------------------- header
#grid(
  columns: (1fr, auto),
  column-gutter: 12mm,
  [
    #text(size: 15pt, weight: "bold")[#inv.seller_name] \
    #v(1mm)
    #if inv.seller_tax_id != none [
      #text(size: 8pt, weight: "bold", fill: accent)[GSTIN: #inv.seller_tax_id] \
    ]
    #text(size: 8pt, fill: muted)[#inv.seller_address]
  ],
  align(right)[
    #text(size: 20pt, weight: "bold", tracking: 0.04em, fill: accent)[TAX INVOICE] \
    #v(2mm)
    #grid(
      columns: (auto, auto),
      column-gutter: 5mm,
      row-gutter: 1.2mm,
      align: (left, right),
      text(size: 8pt, fill: muted)[Invoice No],
      text(size: 8pt, weight: "bold")[#inv.invoice_number],
      text(size: 8pt, fill: muted)[Invoice Date],
      text(size: 8pt)[#inv.issue_date],
      text(size: 8pt, fill: muted)[Due Date],
      text(size: 8pt)[#inv.due_date],
    )
  ],
)

#v(5mm)
#line(length: 100%, stroke: 0.8pt + accent)
#v(5mm)

// ------------------------------------------------------------ bill to + QR
#grid(
  columns: (1fr, auto),
  column-gutter: 10mm,
  align: (left, right),
  [
    #text(size: 7.5pt, weight: "bold", tracking: 0.08em, fill: muted)[RECIPIENT / BILL TO] \
    #v(1.5mm)
    #text(size: 11pt, weight: "bold")[#inv.buyer_name] \
    #if inv.buyer_tax_id != none [
      #text(size: 8pt, weight: "bold", fill: ink)[GSTIN: #inv.buyer_tax_id] \
    ]
    #text(size: 8pt, fill: muted)[#inv.buyer_address]
  ],
  if inv.has_qr {
    stack(
      dir: ttb,
      spacing: 1.5mm,
      image("qr.svg", width: 22mm),
      align(center, text(size: 6.5pt, fill: muted)[Scan to Pay (UPI)]),
    )
  },
)

#v(7mm)

// ------------------------------------------------------------- line items
#let summary = {
  let taxable = 0.0
  let total-tax = 0.0
  let rows = ()
  for item in inv.items {
    let base = item.quantity * item.unit_price
    let tax = base * item.tax_rate / 100.0
    taxable += base
    total-tax += tax
    rows.push((
      [#item.description],
      [#if item.hsn_sac != none { item.hsn_sac } else { "—" }],
      [#fixed(item.quantity)],
      [#money(item.unit_price)],
      [#money(base)],
      [#fixed(item.tax_rate)%],
      [#money(base + tax)],
    ))
  }
  (rows: rows, taxable: taxable, tax: total-tax)
}

#show table.cell: set block(breakable: false)

#table(
  columns: (1fr, 19mm, 13mm, 22mm, 22mm, 14mm, 24mm),
  inset: (x: 2mm, y: 2.4mm),
  stroke: 0.4pt + rule,
  align: (left, left, right, right, right, right, right),
  fill: (column, row) => if calc.rem(row, 2) == 1 { tint } else { white },
  table.header(
    ..(
      "Description",
      "HSN/SAC",
      "Qty",
      "Rate",
      "Taxable",
      "GST",
      "Total",
    ).map(label => table.cell(
      fill: ink,
      inset: (x: 2mm, y: 2.4mm),
      text(size: 7.2pt, weight: "bold", fill: white, tracking: 0.04em, upper(label)),
    )),
  ),
  ..summary.rows.flatten(),
)

#v(6mm)

// ------------------------------------------------------- tax breakdown
#block(breakable: false)[
  #grid(
    columns: (1fr, auto),
    column-gutter: 10mm,
    [
      #if has-notes [
        #text(size: 7.5pt, weight: "bold", tracking: 0.08em, fill: muted)[TERMS & NOTES] \
        #v(1.2mm)
        #text(size: 8pt, fill: muted)[#inv.notes]
      ]
    ],
    align(right)[
      #box(width: 66mm)[
        #grid(
          columns: (1fr, auto),
          column-gutter: 8mm,
          row-gutter: 2mm,
          align: (left, right),
          [Taxable Value], [#money(summary.taxable)],
          [CGST (50% of GST)], [#money(summary.tax / 2.0)],
          [SGST (50% of GST)], [#money(summary.tax / 2.0)],
          grid.hline(start: 0, end: 2, stroke: 0.7pt + rule),
          [*Grand Total*], [*#money(summary.taxable + summary.tax)*],
        )
      ]
    ],
  )
]
