//! Breadcrumb gallery section.
use div::prelude::*;
use div_components::*;

/// A short path ending at this page.
pub fn section() -> ViewNode {
    view! { <Breadcrumb><BreadcrumbList>
        <BreadcrumbItem><BreadcrumbLink href="#home">"Home"</BreadcrumbLink></BreadcrumbItem>
        <BreadcrumbSeparator />
        <BreadcrumbItem><BreadcrumbPage>"Settings"</BreadcrumbPage></BreadcrumbItem>
    </BreadcrumbList></Breadcrumb> }
}
