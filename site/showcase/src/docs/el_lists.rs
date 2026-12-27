use div::prelude::*;

pub fn example() -> ViewNode {
    view! {
        <div style:display="flex" style:gap="40px" style:font-size="15px">
            <ul>
                <li>"Flexbox"</li>
                <li>"Grid"</li>
                <li>"Web fonts"</li>
            </ul>
            <ol start="3">
                <li>"Install the CLI"</li>
                <li>"Create an app"</li>
                <li>"Run it"</li>
            </ol>
            <ol style:list-style-type="lower-alpha">
                <li>"Read"</li>
                <li>"Write"</li>
            </ol>
        </div>
    }
}
