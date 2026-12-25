---
title: "Tutorial: a small app"
description: Start from the shadcn template and finish a task list that tests itself and keeps its data.
---

You will finish a small task list: add tasks, tick them off, clear the ones
that are done, and keep the list in a file. It starts from the `shadcn`
template and takes three changes. Do [Getting started](/docs/getting-started/)
first.

## 1. Create the app

```sh
div new tasks --template shadcn
cd tasks
div dev
```

You get a window with a list, a field that adds to it and a dark mode switch.

- `src/lib.rs` holds the state: signals, and the functions that change them.
- `src/app.rs` builds the views from shadcn/ui components.
- `tests/ui.rs` clicks through the views without opening a window.

The list is rebuilt when a signal it reads changes. The components that
take a signal (`Switch`, `Checkbox`, `Tabs`) report a change and leave the
write to you, which is why the template passes them `on_checked_change` and
`on_value_change`.

## 2. Clear the done tasks

Add this to the end of `src/lib.rs`. It also saves the list, which step 3
uses.

```rust
impl State {
    /// Remove the tasks that are ticked off.
    pub fn clear_done(&self) {
        let mut tasks = self.tasks.get();
        tasks.retain(|task| task.done.get() != CheckedState::Checked);
        self.tasks.set(tasks);
    }

    /// Load the list from `path`, then write it back there whenever it
    /// changes. A missing file keeps the starting list.
    pub fn keep_in(&self, path: std::path::PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let tasks = text.lines().zip(1..).map(|(line, id)| {
                let (mark, title) = line.split_at(line.len().min(2));
                let task = Task::new(id, title);
                if mark == "x " {
                    task.done.set(CheckedState::Checked);
                }
                task
            });
            self.tasks.set(tasks.collect());
        }
        let tasks = self.tasks;
        create_effect(move || {
            let text: String = tasks
                .get()
                .iter()
                .map(|task| {
                    let mark = if task.done.get() == CheckedState::Checked {
                        "x "
                    } else {
                        "- "
                    };
                    format!("{mark}{}\n", task.title)
                })
                .collect();
            if let Err(error) = std::fs::write(&path, text) {
                eprintln!("cannot save {}: {error}", path.display());
            }
        });
    }
}
```

In `src/app.rs`, find the `<div>` that holds the `Badge` in `tasks_card` and
replace it with:

```rust
<div style:display="flex" style:align-items="center" style:justify-content="space-between">
    <Badge variant={BadgeVariant::Secondary}>
        {open_count(&state.tasks.get())}
    </Badge>
    <Button variant={ButtonVariant::Outline} size={ButtonSize::Sm}
        disabled={false} on:click={move |_| state.clear_done()}>
        "Clear done"
    </Button>
</div>
```

Save, and the running app restarts with the button.

## 3. Keep the list

In `src/main.rs`, after `let state = State::new();`, add:

```rust
state.keep_in("tasks.txt".into());
```

The file is written in the directory you start the app from. A real app
would use the user's data directory.

## 4. Test it

Add to `tests/ui.rs`:

```rust
#[test]
fn done_tasks_are_cleared() {
    let state = State::new();
    let mut ui = ui(state);
    let task = ui.by_text("Try the dark mode switch");
    ui.click(&task);
    let clear = ui.by_text("Clear done");
    ui.click(&clear);
    ui.find_by_text("1 open");
    assert_eq!(state.tasks.get().len(), 1);
}
```

The button changed the first screen, so record the pictures again, look at
them, and run the tests:

```sh
DIV_UPDATE_SNAPSHOTS=1 cargo test
cargo test
```

In PowerShell, use `$env:DIV_UPDATE_SNAPSHOTS=1; cargo test`, then
`Remove-Item Env:DIV_UPDATE_SNAPSHOTS`.

## 5. Ship it

```sh
div build
```

The release binary is in `dist/`, ready to zip.

## Next

- [Events and state](/docs/concepts/events-and-state/)
- [Components](/components/)
- [Testing](/docs/services/testing/)
