use div::prelude::*;

// The same view with the browser preset: `App::style_preset(StylePreset::BROWSER)`.
pub fn example() -> ViewNode {
    view! {
        <div>
            <h1>"A heading"</h1>
            <p>"A paragraph with " <strong>"strong"</strong> " text."</p>
            <ul>
                <li>"A list item"</li>
            </ul>
            <button>"A button"</button>
        </div>
    }
}
