use div::prelude::*;
use div::stylesheet;

stylesheet!(look {
    .row { display: flex; gap: 12px; align-items: center; font-size: 14px }
    .primary {
        padding: 8px 16px;
        border: 1px solid #18181b;
        border-radius: 8px;
        background-color: #18181b;
        color: white;
        font: inherit;
    }
    .primary:hover { background-color: #3f3f46 }
    .primary:disabled { opacity: 0.5 }
});

pub fn example() -> ViewNode {
    current_document()
        .adopt_stylesheet(&look::SHEET)
        .expect("the sheet is valid");
    let count = create_signal(0);
    view! {
        <div class="row">
            <button class="primary" on:click={move |_| count.update(|n| *n += 1)}>"Add one"</button>
            <button on:click={move |_| count.set(0)}>"Reset"</button>
            <button disabled={count.get() == 0}>"Save"</button>
            <span>{format!("Count: {}", count.get())}</span>
        </div>
    }
}
