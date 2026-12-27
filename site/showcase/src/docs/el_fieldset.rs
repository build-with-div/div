use div::prelude::*;

pub fn example() -> ViewNode {
    view! {
        <div style:display="flex" style:gap="16px" style:font-size="14px">
            <fieldset>
                <legend>"Theme"</legend>
                <label><input type="radio" name="theme" checked /> "Light"</label>
                <label><input type="radio" name="theme" /> "Dark"</label>
            </fieldset>
            // A disabled fieldset disables every control inside it.
            <fieldset disabled>
                <legend>"Sync (off)"</legend>
                <label><input type="checkbox" checked /> "Sync settings"</label>
            </fieldset>
        </div>
    }
}
