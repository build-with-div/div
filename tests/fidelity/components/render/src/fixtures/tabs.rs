//! The tabs fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::primitives::{ActivationMode, TabsOptions, TabsState};
use div_components::{
    Orientation, Tabs, TabsContent, TabsContentProps, TabsList, TabsListProps, TabsProps,
    TabsTrigger, TabsTriggerProps,
};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("tabs-default", tabs_default, true),
    ("tabs-vertical", tabs_vertical, true),
    ("tabs-password", tabs_password, true),
];

/// The fixtures of `traceFixtures` in fixtures.tsx, which `trace` runs.
pub(crate) const TRACE_FIXTURES: &[(&str, Fixture)] = &[
    ("tabs-default", tabs_default),
    ("tabs-vertical", tabs_vertical),
    ("tabs-manual", tabs_manual),
];

// `TabsExample` in fixtures.tsx: three tabs, `selected` selected and the
// third disabled, each panel holding one `text-sm` line.

fn tabs_example(
    orientation: Orientation,
    activation_mode: ActivationMode,
    selected: &str,
) -> ViewNode {
    let tabs = TabsState::new(TabsOptions {
        default_value: Some(selected.to_owned()),
        orientation,
        activation_mode,
        ..TabsOptions::default()
    });
    view! {
        <Tabs state={tabs.clone()}>
            <TabsList state={tabs.clone()}>
                <TabsTrigger state={tabs.clone()} value={"account"} disabled={false}>
                    "Account"
                </TabsTrigger>
                <TabsTrigger state={tabs.clone()} value={"password"} disabled={false}>
                    "Password"
                </TabsTrigger>
                <TabsTrigger state={tabs.clone()} value={"billing"} disabled={true}>
                    "Billing"
                </TabsTrigger>
            </TabsList>
            <TabsContent state={tabs.clone()} value={"account"}>
                <p style:font-size="14px" style:line-height="calc(1.25 / 0.875)">
                    "Make changes to your account here."
                </p>
            </TabsContent>
            <TabsContent state={tabs.clone()} value={"password"}>
                <p style:font-size="14px" style:line-height="calc(1.25 / 0.875)">
                    "Change your password here."
                </p>
            </TabsContent>
            <TabsContent state={tabs.clone()} value={"billing"}>
                <p style:font-size="14px" style:line-height="calc(1.25 / 0.875)">
                    "Billing is not available."
                </p>
            </TabsContent>
        </Tabs>
    }
}

fn tabs_default() -> ViewNode {
    tabs_example(
        Orientation::Horizontal,
        ActivationMode::Automatic,
        "account",
    )
}

fn tabs_vertical() -> ViewNode {
    tabs_example(Orientation::Vertical, ActivationMode::Automatic, "account")
}

fn tabs_password() -> ViewNode {
    tabs_example(
        Orientation::Horizontal,
        ActivationMode::Automatic,
        "password",
    )
}

fn tabs_manual() -> ViewNode {
    tabs_example(Orientation::Horizontal, ActivationMode::Manual, "account")
}

#[cfg(test)]
mod tests {
    use crate::trace::*;

    #[test]
    fn tab_enters_the_list_at_the_selected_trigger() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../traces.json");
        let result = trace(path, "tabs-keyboard").unwrap();
        let snapshots = result["snapshots"].as_array().unwrap();
        let focus: Vec<&str> = snapshots
            .iter()
            .map(|snapshot| snapshot["focused"].as_str().unwrap())
            .collect();
        // Ready, Tab, Right, Right (wraps past the disabled trigger), Left,
        // End, Home, Down (cross axis), Right, Tab, Shift+Tab.
        assert_eq!(
            focus,
            [
                "body",
                "tabs-trigger#0",
                "tabs-trigger#1",
                "tabs-trigger#0",
                "tabs-trigger#1",
                "tabs-trigger#1",
                "tabs-trigger#0",
                "tabs-trigger#0",
                "tabs-trigger#1",
                "tabs-content#1",
                "tabs-trigger#1",
            ]
        );
        let last = &snapshots[9]["elements"];
        let panel = last
            .as_array()
            .unwrap()
            .iter()
            .find(|element| element["name"] == "tabs-content#1")
            .unwrap();
        assert_eq!(panel["attributes"]["data-state"], "active");
        assert_eq!(panel["attributes"]["aria-labelledby"], "tabs-trigger#1");
        assert_eq!(panel["children"], 1);
    }
}
