use div::prelude::*;

pub fn example() -> ViewNode {
    view! {
        <div style:font-size="14px">
            <p><label>"Accent " <input type="color" value="#266efb" /></label></p>
            <p>
                <label>"Day " <input type="date" value="2026-12-25" /></label>
                <label>" at " <input type="time" value="09:30" /></label>
            </p>
            <p><label>"Picture " <input type="file" accept="image/png" /></label></p>
        </div>
    }
}
