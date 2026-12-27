use div::prelude::*;

pub fn example() -> ViewNode {
    view! {
        <div style:font-size="14px">
            // Between `low` and `high`, and a low value is best: a yellow bar.
            <p>
                <label>
                    "Disk " <meter value="82" max="100" low="50" high="90" optimum="10"></meter>
                </label>
                " 82 of 100 GB"
            </p>
            <p><label>"Upload " <progress value="30" max="100"></progress></label> " 30%"</p>
        </div>
    }
}
