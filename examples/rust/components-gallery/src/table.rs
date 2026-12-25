//! Table: shadcn's invoices demo, with a footer total and one selected row.

use div::prelude::*;
use div_components::{
    Table, TableBody, TableBodyProps, TableCaption, TableCaptionProps, TableCell, TableCellProps,
    TableFooter, TableFooterProps, TableHead, TableHeadProps, TableHeader, TableHeaderProps,
    TableProps, TableRow, TableRowProps,
};

/// `(invoice, status, method, amount)` rows of shadcn's demo.
const INVOICES: [(&str, &str, &str, &str); 7] = [
    ("INV001", "Paid", "Credit Card", "$250.00"),
    ("INV002", "Pending", "PayPal", "$150.00"),
    ("INV003", "Unpaid", "Bank Transfer", "$350.00"),
    ("INV004", "Paid", "Credit Card", "$450.00"),
    ("INV005", "Paid", "PayPal", "$550.00"),
    ("INV006", "Pending", "Bank Transfer", "$200.00"),
    ("INV007", "Unpaid", "Credit Card", "$300.00"),
];

/// The invoice shown selected.
const SELECTED: &str = "INV003";

const NONE: &[(&str, &str)] = &[];
const RIGHT: &[(&str, &str)] = &[("text-align", "right")];
const MEDIUM: &[(&str, &str)] = &[("font-weight", "500")];

fn invoice_row(
    (invoice, status, method, amount): (&'static str, &'static str, &'static str, &'static str),
) -> ViewNode {
    let selected = (invoice == SELECTED).then(|| create_signal(true));
    view! {
        <TableRow selected={selected}>
            <TableCell css={MEDIUM}>{invoice}</TableCell>
            <TableCell css={NONE}>{status}</TableCell>
            <TableCell css={NONE}>{method}</TableCell>
            <TableCell css={RIGHT}>{amount}</TableCell>
        </TableRow>
    }
}

/// shadcn's table demo: a caption, four columns, seven invoices (the third
/// selected) and a footer with the total across three columns.
pub fn section() -> ViewNode {
    let total = view! { <TableCell css={NONE}>"Total"</TableCell> };
    if let ViewNode::Element(cell) = &total {
        cell.set_attribute("colspan", "3").expect("set colspan");
    }
    view! {
        <div style:max-width="560px">
            <Table>
                <TableCaption>"A list of your recent invoices."</TableCaption>
                <TableHeader>
                    <TableRow selected={None}>
                        <TableHead css={&[("width", "100px")]}>"Invoice"</TableHead>
                        <TableHead css={NONE}>"Status"</TableHead>
                        <TableHead css={NONE}>"Method"</TableHead>
                        <TableHead css={RIGHT}>"Amount"</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    {INVOICES.into_iter().map(invoice_row).collect::<Vec<_>>()}
                </TableBody>
                <TableFooter>
                    <TableRow selected={None}>
                        {total}
                        <TableCell css={RIGHT}>"$2,500.00"</TableCell>
                    </TableRow>
                </TableFooter>
            </Table>
        </div>
    }
}
