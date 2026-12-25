use div::prelude::*;

pub fn example() -> ViewNode {
    let opened = create_signal(0);
    view! {
        <p style:font-size="15px" style:line-height="1.6" style:width="420px">
            "Div draws " <strong>"native windows"</strong> ", not web pages. Text can be "
            <em>"stressed"</em> ", " <mark>"marked"</mark> ", " <del>"deleted"</del> ", "
            <small>"small"</small> " or " <code>"code"</code> ", as in H" <sub>"2"</sub> "O. "
            <a href="https://div.build" on:click={move |_| opened.update(|n| *n += 1)}>
                "This link"
            </a>
            " runs a closure; it does not navigate."
        </p>
    }
}
