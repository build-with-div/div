use div::prelude::*;

pub fn example() -> ViewNode {
    view! {
        <div style:font-size="14px">
            <p>
                <label for="notes">"Release notes"</label> <br />
                <textarea id="notes" rows="4" cols="40">
                    "Faster startup. Fixed text selection in tables."
                </textarea>
            </p>
        </div>
    }
}
