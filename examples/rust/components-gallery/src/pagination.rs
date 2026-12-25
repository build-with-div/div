//! Pagination gallery section.
use div::prelude::*;
use div_components::*;

/// Page links with the first page current.
pub fn section() -> ViewNode {
    view! { <Pagination><PaginationContent>
        <PaginationItem><PaginationLink href="#one" active={true}>"1"</PaginationLink></PaginationItem>
        <PaginationItem><PaginationLink href="#two">"2"</PaginationLink></PaginationItem>
        <PaginationItem><PaginationEllipsis /></PaginationItem>
        <PaginationItem><PaginationNext href="#two" /></PaginationItem>
    </PaginationContent></Pagination> }
}
