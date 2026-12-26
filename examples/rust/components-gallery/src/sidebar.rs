//! Sidebar gallery section.
use div::prelude::*;
use div_components::*;

/// A side navigation with a shared toggle for the desktop panel and mobile
/// drawer, beside a page with the toggle in its header.
pub fn section() -> ViewNode {
    let border = current_theme().border.css();
    view! { <SidebarProvider state={SidebarState::new(Default::default())}>
        <Sidebar label="Workspace navigation">
            <SidebarHeader>"Workspace"</SidebarHeader>
            <SidebarContent>
                <SidebarGroup>
                    <SidebarGroupLabel>"Projects"</SidebarGroupLabel>
                    <SidebarMenu>
                        <SidebarMenuItem><SidebarMenuButton label="Overview" href="#overview" active={true} /></SidebarMenuItem>
                        <SidebarMenuItem><SidebarMenuButton label="Templates" href="#templates" /></SidebarMenuItem>
                    </SidebarMenu>
                </SidebarGroup>
            </SidebarContent>
            <SidebarFooter>"Settings"</SidebarFooter>
        </Sidebar>
        <SidebarInset>
            <header
                style:display="flex"
                style:align-items="center"
                style:padding="8px"
                style:border-bottom-width="1px"
                style:border-bottom-style="solid"
                style:border-bottom-color={border}
            >
                <SidebarTrigger />
            </header>
            <p style:margin="0px" style:padding="16px">"Project overview"</p>
        </SidebarInset>
    </SidebarProvider> }
}
