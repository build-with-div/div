use div::prelude::*;

pub fn example() -> ViewNode {
    view! {
        <div style:font-size="14px">
            <p><label><input type="checkbox" checked /> "Email me about new releases"</label></p>
            <p>
                <label><input type="radio" name="plan" checked /> "Monthly"</label>
                <label><input type="radio" name="plan" /> "Yearly"</label>
            </p>
            <p><label>"Volume " <input type="range" min="0" max="10" value="7" /></label></p>
        </div>
    }
}
