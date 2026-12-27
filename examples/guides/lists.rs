//! Lists and conditions: `For` keeps one row per key, `Show` swaps views.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

#[derive(Clone)]
struct Task {
    id: u32,
    title: String,
}

fn task_list() -> ViewNode {
    let tasks = create_signal(vec![
        Task {
            id: 1,
            title: "Water the plants".to_owned(),
        },
        Task {
            id: 2,
            title: "Send the invoice".to_owned(),
        },
    ]);
    let next = create_signal(3);
    let add = move |_: &Event| {
        let id = next.get();
        next.set(id + 1);
        tasks.update(|all| {
            all.push(Task {
                id,
                title: format!("Task {id}"),
            })
        });
    };
    let row = move |task: Task| {
        let id = task.id;
        let remove = move |_: &Event| tasks.update(|all| all.retain(|t| t.id != id));
        view! {
            <li>
                <span>{task.title.clone()}</span>
                <button id={format!("remove-{id}")} on:click={remove}>"Remove"</button>
            </li>
        }
    };
    view! {
        <div>
            <button id="add" on:click={add}>"Add"</button>
            <ul id="list">
                {For(move || tasks.get(), |task| task.id, row)}
            </ul>
            {Show(
                move || tasks.get().is_empty(),
                || view! { <span></span> },
                || view! { <p id="empty">"Nothing to do."</p> },
            )}
        </div>
    }
}

#[test]
fn rows_follow_the_list() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(task_list);
    app.click(&app.by_id("add"));
    assert!(app.find_text("Task 3").is_some());
    for id in [1, 2, 3] {
        app.click(&app.by_id(&format!("remove-{id}")));
    }
    assert!(app.find_text("Nothing to do.").is_some());
}
