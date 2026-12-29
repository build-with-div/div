//! Headless updates without raster. The optional pictures and geometry
//! reads are taken outside the timed batches.
use div::prelude::*;
use div::{StylePreset, StyleSheet};
use div_components::PRESET;
use std::rc::Rc;
use std::time::Instant;

#[path = "scene_cost/accessibility.rs"]
mod accessibility;
#[path = "../benches/list_costs/rows.rs"]
mod rows;
#[path = "../benches/list_costs/styles.rs"]
mod styles;
use rows::*;

#[cfg(windows)]
fn thread_ms() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the handle refers to this thread and the four outputs are live.
    unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut start,
            &mut end,
            &mut kernel,
            &mut user,
        )
    }
    .unwrap();
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ticks(kernel) + ticks(user)) as f64 / 10_000.0
}

#[cfg(windows)]
fn working_set_mb() -> f64 {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut data = PROCESS_MEMORY_COUNTERS::default();
    let bytes = std::mem::size_of_val(&data) as u32;
    // SAFETY: the output has the size passed to the system.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut data, bytes) }.unwrap();
    data.WorkingSetSize as f64 / 1e6
}

fn capture(doc: &Document, name: &str, at: usize) {
    if std::env::var_os("DIV_FRAME_DUMP").is_none() {
        return;
    }
    let nodes = doc.elements_of_kind(ElementTag::Div).unwrap();
    snapshot(doc, &format!("{name}-{at}"), &nodes);
}

fn frames(
    name: &str,
    count: usize,
    make: impl FnOnce() -> ViewNode,
    mut step: impl FnMut(&Document, usize),
) {
    let mut app = app(None);
    let doc = app.document().clone();
    // A control for runs on a busy machine. Requesting one rectangle
    // makes every changed frame build the full hit map.
    let read = std::env::var_os("DIV_FRAME_READ_BOX").map(|_| doc.body());
    let mut updates = accessibility::Updates::enabled();
    doc.take_phase_times().unwrap();
    #[cfg(windows)]
    let cpu = thread_ms();
    let start = Instant::now();
    app.mount(|| {
        adopt(&current_document());
        make()
    })
    .unwrap();
    app.advance_frame(16.0).unwrap();
    let ready = start.elapsed();
    let phases = doc.take_phase_times().unwrap();
    doc.render_to_bitmap().unwrap();
    let bitmap = start.elapsed();
    #[cfg(windows)]
    println!(
        "{name} first CPU {:.3} ms, working set {:.1} MB",
        thread_ms() - cpu,
        working_set_mb()
    );
    println!(
        "{name} ready {ready:.3?}, layout {:.3?}, record {:.3?}, bitmap {bitmap:.3?}",
        phases.layout, phases.paint_recording
    );
    capture(&doc, name, 0);
    if let Some(updates) = &mut updates {
        updates.deliver(&doc);
        updates.report(name, 0, 1);
    }
    for batch in 0..5 {
        let (layouts, paints) = doc.update_counts().unwrap();
        doc.take_phase_times().unwrap();
        #[cfg(windows)]
        let cpu = thread_ms();
        let start = Instant::now();
        for at in batch * count + 1..=(batch + 1) * count {
            step(&doc, at);
            app.advance_frame(16.0).unwrap();
            if let Some(updates) = &mut updates {
                updates.deliver(&doc);
            }
            if let Some(body) = &read {
                std::hint::black_box(body.bounding_rect().unwrap());
            }
        }
        let n = count as f64;
        let wall = start.elapsed().as_secs_f64() * 1000.0 / n;
        #[cfg(windows)]
        print!("CPU {:.3} ", (thread_ms() - cpu) / n);
        let times = doc.take_phase_times().unwrap();
        let (l, p) = doc.update_counts().unwrap();
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0 / n;
        println!("{name} {count} frames: wall {wall:.3}, style {:.3}, layout {:.3}, record {:.3}, other {:.3}, counts {}/{}",
            ms(times.style), ms(times.layout), ms(times.paint_recording), ms(times.other+times.scene), l-layouts, p-paints);
        capture(&doc, name, batch + 1);
        if let Some(updates) = &mut updates {
            updates.report(name, batch + 1, count);
        }
    }
}

#[test]
#[ignore = "release measurement and optional equivalence dump"]
fn scene_cost() {
    if let Some(path) = std::env::var_os("DIV_STYLE_DUMP") {
        styles::dump(path);
        return;
    }
    let port = create_node_ref();
    frames(
        "page",
        32,
        move || {
            view! {
                <div class="port" ref={port}>
                    {For(|| (0..2000).collect::<Vec<usize>>(), |i| *i, |i| row(i, None))}
                </div>
            }
        },
        move |_, i| {
            port.get().unwrap().scroll_to(0.0, (12 * i) as f64).unwrap();
        },
    );

    let cells = Rc::new(
        (100..1100)
            .map(create_signal)
            .collect::<Vec<Signal<usize>>>(),
    );
    let board = cells.clone();
    frames(
        "board",
        24,
        move || {
            view! {
                <div class="board">
                {For(|| (0..1000).collect::<Vec<usize>>(), |i| *i, move |i| {
                    let value = board[i];
                    view! { <div class="cell" style:background-color={GROUNDS[value.get()%GROUNDS.len()]}>
                        {100 + value.get()%900}
                    </div> }
                })}
                </div>
            }
        },
        move |_, i| {
            batch(|| {
                for j in 0..50 {
                    cells[20 * j + (i * 7 + j * 11) % 20].update(|v| *v += 131);
                }
            })
        },
    );

    let list = create_node_ref();
    frames(
        "list",
        140,
        move || {
            let first = create_signal(0usize);
            view! {
                <div class="port" ref={list} on:scroll={move |_| {
                    first.set((list.get().unwrap().scroll_top().unwrap()/56.0) as usize);
                }}>
                    <div class="all" style:height="560000px">
                    {For(move || (first.get().saturating_sub(10)..(first.get()+26).min(10000)).collect::<Vec<_>>(),
                        |i| *i, |i| row(i, Some(format!("{}px", i*56))))}
                    </div>
                </div>
            }
        },
        move |_, i| {
            list.get().unwrap().scroll_to(0.0, (12 * i) as f64).unwrap();
        },
    );

    let input = create_signal(String::new());
    let sentence =
        "A fresh line of text changes the places at which the words wrap across the page. ";
    let paragraph = sentence.repeat(10);
    frames(
        "type",
        200,
        move || {
            view! {
                <div style="padding:40px">
                    <div>{"Message"}</div>
                    <div style="display:flex;height:40px;white-space:nowrap;align-items:center;border:1px solid gray">{input.get()}</div>
                    <p style="line-height:24px">{format!("{} {paragraph}",input.get())}</p>
                </div>
            }
        },
        move |_, i| input.set(sentence[..1 + (i % sentence.len())].to_string()),
    );

    frames(
        "still",
        2000,
        || {
            view! {
                <div><h1>{"Welcome"}</h1><p>{sentence}</p><button>{"Next"}</button></div>
            }
        },
        |doc, _| {
            doc.request_animation_frame(|_| {});
        },
    );
}
