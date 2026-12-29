use div::prelude::*;
use div_components::prelude::*;

fn main() -> Result<(), Error> {
    App::new("dev.example.directory")
        .style_preset(PRESET)
        .window(
            WindowSpec::new("main").title("Directory").size(600., 480.),
            directory,
        )
        .run()
}

fn directory() -> ViewNode {
    register_fonts(&current_document()).unwrap();
    let query = create_signal(String::new());
    let detail = create_signal(0u32);
    let dialog = DialogState::new(DialogOptions::default());
    let open = dialog.clone();
    let rows = move || {
        let filter = query.get();
        (1..=1000u32)
            .filter(|id| id.to_string().contains(&filter))
            .collect::<Vec<_>>()
    };
    let row = move |id: u32| {
        let show = open.clone();
        view! {
            <TableRow>
                <TableCell>{format!("Member {id}")}</TableCell>
                <TableCell><Button on:click={move |_| {
                    detail.set(id);
                    show.set_open(true);
                }}>"Details"</Button></TableCell>
            </TableRow>
        }
    };
    view! {
        <main>
            <Label html_for="search">"Member number"</Label>
            <Input id="search" value=query />
            <Table>
                <TableHeader><TableRow><TableHead>"Member"</TableHead><TableHead>"Action"</TableHead></TableRow></TableHeader>
                <TableBody>{For(rows, |id| *id, row)}</TableBody>
            </Table>
            <Dialog state={dialog}>
                <DialogContent>
                    <DialogTitle>{format!("Member {}", detail.get())}</DialogTitle>
                    <DialogDescription>{format!("member{}@example.org", detail.get())}</DialogDescription>
                    <DialogClose>"Done"</DialogClose>
                </DialogContent>
            </Dialog>
        </main>
    }
}

#[test]
fn filter_and_inspect() {
    use div::testing::TestApp;
    let mut app = TestApp::new(LogicalSize::new(600., 480.))
        .style_preset(PRESET)
        .mount(directory);
    app.by_text("Member 1");
    app.by_text("Member 1000");
    app.click(&app.by_label("Member number"));
    app.type_text("1000");
    assert!(app.find_text("Member 1").is_none());
    app.click(&app.by_role("button", "Details"));
    app.advance_frames(20, 16.);
    app.by_text("member1000@example.org");
    app.click(&app.by_role("button", "Done"));
    app.advance_frames(20, 16.);
    app.by_label("Member number");
}
