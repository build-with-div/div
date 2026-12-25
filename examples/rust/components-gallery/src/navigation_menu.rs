//! Navigation Menu gallery section.
use div::prelude::*;
use div_components::*;

/// Main navigation, with one disclosure and one ordinary link.
pub fn section() -> ViewNode {
    view! { <NavigationMenu>
        <NavigationMenuList>
            <NavigationMenuItem>
                <NavigationMenuTrigger>"Products"</NavigationMenuTrigger>
                <NavigationMenuContent>
                    <NavigationMenuLink href="#editor">"Editor"</NavigationMenuLink>
                    <NavigationMenuLink href="#dashboard">"Dashboard"</NavigationMenuLink>
                </NavigationMenuContent>
            </NavigationMenuItem>
            <NavigationMenuItem><NavigationMenuLink href="#about">"About"</NavigationMenuLink></NavigationMenuItem>
        </NavigationMenuList>
    </NavigationMenu> }
}
