//! Sidebar gallery section.
use div::prelude::*;
use div_components::*;

/// A side navigation with a shared toggle for the desktop panel and mobile drawer.
pub fn section() -> ViewNode {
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
        <SidebarInset><SidebarTrigger /><p>"Project overview"</p></SidebarInset>
    </SidebarProvider> }
}
