//! The combobox: shadcn's pinned `combobox-demo.tsx`, a framework picker.

use div::prelude::*;
use div_components::{
    Combobox, ComboboxContent, ComboboxContentProps, ComboboxItem, ComboboxItemProps,
    ComboboxProps, ComboboxTrigger, ComboboxTriggerProps, Command, CommandEmpty, CommandEmptyProps,
    CommandGroup, CommandGroupProps, CommandInput, CommandInputProps, CommandList,
    CommandListProps, CommandProps,
};

const FRAMEWORKS: [(&str, &str); 5] = [
    ("next.js", "Next.js"),
    ("sveltekit", "SvelteKit"),
    ("nuxt.js", "Nuxt.js"),
    ("remix", "Remix"),
    ("astro", "Astro"),
];

pub fn section() -> ViewNode {
    crate::row(vec![view! {
        <Combobox>
            <ComboboxTrigger placeholder={"Select framework..."} />
            <ComboboxContent>
                <Command>
                    <CommandInput placeholder={"Search framework..."} />
                    <CommandList>
                        <CommandEmpty>"No framework found."</CommandEmpty>
                        <CommandGroup>
                            {FRAMEWORKS
                                .iter()
                                .map(|(value, label)| view! { <ComboboxItem value={*value} label={*label} /> })
                                .collect::<Vec<_>>()}
                        </CommandGroup>
                    </CommandList>
                </Command>
            </ComboboxContent>
        </Combobox>
    }])
}
