use super::*;

#[path = "hover.rs"]
mod hover;

#[test]
fn drawing_bench_changes() {
    if std::env::var_os("DIV_DRAWING_COST").is_none() {
        return;
    }
    for name in ["hover", "progress", "spinner", "caret", "page"] {
        div::drawing_bench::run(name, (1000., 800.), |app| {
            let doc = app.document();
            let element =
                Element::create(doc, if name == "caret" { "input" } else { "div" }).unwrap();
            doc.body().append_child(&element).unwrap();
            match name {
                "hover" => hover::install(doc),
                "caret" => element.focus().unwrap(),
                "page" => {
                    element
                        .set_attribute("style", "height:100vh;overflow:auto")
                        .unwrap();
                    for row in scene::rows(300) {
                        let child = Element::create(doc, "div").unwrap();
                        child
                            .set_attribute("style", "height:56px;border-bottom:1px solid gray")
                            .unwrap();
                        child
                            .set_text(&format!("{} {} {}", row.name, row.detail, row.amount))
                            .unwrap();
                        element.append_child(&child).unwrap();
                    }
                }
                _ => {}
            }
            move |doc: &div::Document, i: u32| {
                match name {
                "hover" if i==1=>hover::enter(doc),
                "progress"=>element.set_attribute("style",&format!("height:8px;background:blue;width:{}px",120+i*2)).unwrap(),
                "spinner"=>element.set_attribute("style",&format!("width:18px;height:18px;border-radius:50%;border:3px solid gray;border-top-color:blue;transform:rotate({}deg)",i*12)).unwrap(),
                "page"=>element.scroll_to(0.,f64::from(i)*12.).unwrap(),
                _=>{}
            }
            }
        });
    }
}
