//! The boxes of a tab list, in both orientations.
use div::prelude::*;
use div_components::primitives::{TabsOptions, TabsState};
use div_components::{
    Orientation, Tabs, TabsContent, TabsContentProps, TabsList, TabsListProps, TabsProps,
    TabsTrigger, TabsTriggerProps,
};

fn boxes(orientation: Orientation) -> Vec<[f32; 4]> {
    let doc = Document::new(400, 300).unwrap();
    doc.set_style_preset(div_components::PRESET).unwrap();
    with_document(&doc, || {
        let tabs = TabsState::new(TabsOptions {
            default_value: Some("one".to_owned()),
            orientation,
            ..TabsOptions::default()
        });
        mount_view(
            &doc.body(),
            view! {
                <Tabs state={tabs.clone()}>
                    <TabsList state={tabs.clone()}>
                        <TabsTrigger state={tabs.clone()} value={"one"} disabled={false}>"One"</TabsTrigger>
                        <TabsTrigger state={tabs.clone()} value={"second"} disabled={false}>"Second"</TabsTrigger>
                    </TabsList>
                    <TabsContent state={tabs.clone()} value={"one"}><p>"Panel"</p></TabsContent>
                </Tabs>
            },
        );
    });
    doc.update_all().unwrap();
    let root = doc.body().first_child().unwrap().unwrap();
    let list = root.first_child().unwrap().unwrap();
    let first = list.first_child().unwrap().unwrap();
    let second = first.next_sibling().unwrap().unwrap();
    let panel = list.next_sibling().unwrap().unwrap();
    [root, list, first, second, panel]
        .map(|element| {
            let r = element.bounding_rect().unwrap().unwrap();
            [r.x, r.y, r.width, r.height]
        })
        .to_vec()
}

/// The recorded class lists: `h-9 w-fit p-[3px]` around triggers of
/// `flex-1 h-[calc(100%-1px)]`, and `h-fit` when vertical, where a trigger is
/// a 20px line in `py-1` and a border.
#[test]
fn a_tab_list_fits_its_triggers() {
    let horizontal = boxes(Orientation::Horizontal);
    let [list, first, second] = [horizontal[1], horizontal[2], horizontal[3]];
    assert_eq!((list[3], first[3], second[3]), (36.0, 29.0, 29.0));
    assert_eq!(list[2], first[2] + second[2] + 6.0);
    assert!(first[2] < second[2]);

    let vertical = boxes(Orientation::Vertical);
    let [list, first, second] = [vertical[1], vertical[2], vertical[3]];
    assert_eq!((list[3], first[3], second[3]), (66.0, 30.0, 30.0));
    assert_eq!(first[2], second[2]);
    assert_eq!(list[2], first[2] + 6.0);
}
