use div::prelude::*;

pub fn example() -> ViewNode {
    let sent = create_signal(String::from("Nothing sent yet."));
    let submit = move |event: &Event| {
        event.prevent_default();
        let form = event.target().expect("the form");
        let data = form.form_data(event.submitter().as_ref()).expect("a form");
        let name = data.get("name").unwrap_or_default();
        let speed = data.get("speed").unwrap_or_default();
        sent.set(format!("Sent to {name}, {speed}."));
    };
    view! {
        <form style:font-size="14px" on:submit={submit}>
            <p><label>"Name " <input name="name" value="Ada" required /></label></p>
            <p>
                <label><input type="radio" name="speed" value="standard" checked /> "Standard"</label>
                <label><input type="radio" name="speed" value="express" /> "Express"</label>
            </p>
            <button>"Send"</button> " " <button type="reset">"Reset"</button>
            <p>{sent.get()}</p>
        </form>
    }
}
