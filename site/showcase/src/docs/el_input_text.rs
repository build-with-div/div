use div::prelude::*;

pub fn example() -> ViewNode {
    let name = create_signal(String::from("Ada"));
    let typed = move |event: &Event| {
        let input = event.target().expect("an input event has a target");
        name.set(input.control_value().ok().flatten().unwrap_or_default());
    };
    view! {
        <div style:font-size="14px">
            <p>
                <label for="name">"Name "</label>
                <input id="name" placeholder="Your name" prop:value={name.get()} on:input={typed} />
                {format!(" Hello, {}!", name.get())}
            </p>
            <p><label>"Password " <input type="password" value="hunter2" /></label></p>
            <p><label>"Copies " <input type="number" min="1" max="9" value="2" /></label></p>
        </div>
    }
}
