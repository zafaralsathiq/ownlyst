#let inv = json.decode(sys.inputs.invoice)
#let cur = inv.currency_symbol

#set page(
  width: 80mm,
  height: auto,
  fill: white,
  margin: (x: 5mm, y: 6mm),
)
#set text(font: ("Inter", "Sora"), size: 8pt, fill: rgb("#111827"), lang: "en")
#set par(leading: 0.5em)

#let fixed(value) = {
  let rounded = calc.round(value, digits: 2)
  let parts = str(rounded).split(".")
  let whole = parts.at(0)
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

#align(center)[
  #text(size: 11pt, weight: "bold")[#inv.seller_name] \
  #if inv.seller_tax_id != none [
    #text(size: 7pt)[GSTIN: #inv.seller_tax_id] \
  ]
  #text(size: 7pt, fill: rgb("#4b5563"))[#inv.seller_address]
]

#v(2mm)
#line(length: 100%, stroke: (dash: "dashed", thickness: 0.5pt))
#v(2mm)

#grid(
  columns: (1fr, auto),
  row-gutter: 1mm,
  text(size: 7.5pt)[Bill: *#inv.invoice_number*],
  text(size: 7.5pt)[#inv.issue_date],
  text(size: 7.5pt)[Customer: #inv.buyer_name],
  [],
)

#v(2mm)
#line(length: 100%, stroke: (dash: "dashed", thickness: 0.5pt))
#v(2mm)

#let summary = {
  let subtotal = 0.0
  let tax-total = 0.0
  for item in inv.items {
    let base = item.quantity * item.unit_price
    let tax = base * item.tax_rate / 100.0
    subtotal += base
    tax-total += tax
  }
  (subtotal: subtotal, tax: tax-total)
}

#for item in inv.items [
  #let base = item.quantity * item.unit_price
  #let tax = base * item.tax_rate / 100.0
  #grid(
    columns: (1fr, auto),
    column-gutter: 3mm,
    [
      #text(weight: "bold")[#item.description] \
      #text(size: 7pt, fill: rgb("#4b5563"))[
        #fixed(item.quantity) × #money(item.unit_price) · GST #fixed(item.tax_rate)%
      ]
    ],
    align(right + bottom, [#money(base + tax)]),
  )
  #v(1.5mm)
]

#line(length: 100%, stroke: (dash: "dashed", thickness: 0.5pt))
#v(2mm)

#grid(
  columns: (1fr, auto),
  row-gutter: 1.5mm,
  [Subtotal], align(right, [#money(summary.subtotal)]),
  [Total Tax], align(right, [#money(summary.tax)]),
  grid.hline(start: 0, end: 2, stroke: 0.6pt),
  [*TOTAL*], align(right, [*#money(summary.subtotal + summary.tax)*]),
)

#if inv.has_qr [
  #v(3mm)
  #align(center)[
    #image("qr.svg", width: 28mm) \
    #text(size: 6.5pt, fill: rgb("#4b5563"))[Scan to pay]
  ]
]

#v(3mm)
#align(center)[
  #text(size: 7pt, fill: rgb("#6b7280"))[Thank you! · Ownlyst]
]
