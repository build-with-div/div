use super::*;

#[test]
fn drawing_bench_canvas() {
    div::drawing_bench::run("canvas", SIZE, |app| {
        let board = Rc::new(RefCell::new(Board::default()));
        let model = board.clone();
        app.mount(move || application_view(model)).unwrap();
        move |_: &div::Document, i: u32| {
            let mut board = board.borrow_mut();
            if i == 2 {
                board.pointer_down((85., 100.), 0);
            }
            if i >= 2 {
                board.pointer_move((120. + f64::from(i) * 5., 340. + f64::from(i % 25) * 6.));
            }
        }
    });
}
