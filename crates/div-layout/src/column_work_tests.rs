//! Columns in columns take work in proportion to what they show.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::LayoutUnit;
use div_style::{BreakInside, ColumnFill, ColumnSpan, ComputedStyleFields, Display, Length};

use crate::retained_tests::Page;
use crate::{heap_limit, ConstraintSpace, Fragment};

fn fragments(fragment: &Fragment) -> u64 {
    1 + fragment.children.iter().map(fragments).sum::<u64>()
}

/// What the pages of the tests may have on the heap together, with the tests
/// that run beside them.
const HEAP_LIMIT: usize = 2 << 30;
const TIME_LIMIT: Duration = Duration::from_secs(600);

struct Layout {
    seed: u64,
    step: usize,
    time: Duration,
    fragments: u64,
}

/// Lays out the pages of `seeds`, each new and after six changes, and returns
/// the layouts from the slowest on. A page that runs away takes all of the
/// memory, so the process ends with more than `heap` bytes on its heap. A
/// layout that takes longer than `limit` ends it too, for a loop that keeps
/// nothing.
fn lay_out(seeds: &[u64], heap: usize, limit: Duration) -> Vec<Layout> {
    const THREADS: usize = 6;
    let next = AtomicU64::new(0);
    let running = Mutex::new([None::<(u64, usize, Instant)>; THREADS]);
    let found = Mutex::new(Vec::new());
    let done = AtomicBool::new(false);
    let lay_out_next = |thread: usize| {
        while let Some(&seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed) as usize) {
            let mut page = Page::of_columns(seed);
            for step in 0..7 {
                if step > 0 {
                    page.change();
                }
                let start = Instant::now();
                running.lock().unwrap()[thread] = Some((seed, step, start));
                let space = page.space();
                let fragment = crate::block::block_layout(&page.doc, page.doc.root(), &space);
                let time = start.elapsed();
                running.lock().unwrap()[thread] = None;
                found.lock().unwrap().push(Layout {
                    seed,
                    step,
                    time,
                    fragments: fragments(&fragment),
                });
            }
        }
    };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                std::thread::sleep(heap_limit::EVERY);
                let running = *running.lock().unwrap();
                let pages = || running.iter().flatten().map(|page| (page.0, page.1));
                if heap_limit::live() > heap {
                    heap_limit::end(&format!(
                        "columns: more than {heap} bytes on the heap, in one of (page, step) {:?}",
                        pages().collect::<Vec<_>>()
                    ));
                }
                for (seed, step, start) in running.iter().flatten() {
                    if start.elapsed() > limit {
                        heap_limit::end(&format!(
                            "columns {seed} step {step}: not finished in {limit:?}"
                        ));
                    }
                }
            }
        });
        let threads: Vec<_> = (0..THREADS)
            .map(|thread| {
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(scope, move || lay_out_next(thread))
                    .unwrap()
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|thread| thread.join()).collect();
        done.store(true, Ordering::Relaxed);
        for result in results {
            result.unwrap();
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort_by_key(|layout| std::cmp::Reverse(layout.time));
    found
}

/// Each piece of a box once held copies of all the columns in it, also of
/// those in other pieces, so the first four of these pages took more than
/// 20 GB. The numbers are about twice what the pages have now.
#[test]
fn pages_that_ran_away_stay_small() {
    let pages = [
        (10_292, 1_000),
        (20_173, 5_000),
        (30_300, 1_000),
        (40_223, 12_000),
        (494, 5_000),
        (8_394, 12_000),
        (9_031, 6_000),
        // A table without a height was as high as its `max-height: 100%`,
        // 33,554,432 px, in columns that are 60 px high.
        (13_016, 2_000),
        (18_181, 6_000),
    ];
    let seeds = pages.map(|(seed, _)| seed);
    for layout in lay_out(&seeds, HEAP_LIMIT, TIME_LIMIT) {
        let most = pages.iter().find(|page| page.0 == layout.seed).unwrap().1;
        assert!(
            layout.fragments <= most,
            "columns {} step {}: {} fragments",
            layout.seed,
            layout.step,
            layout.fragments
        );
    }
}

/// `DIV_COLUMN_PAGES=0..20000` lays out more pages and prints the slowest. Only
/// then, and in an optimised build, may none take more than a second.
#[test]
fn random_columns() {
    let given = std::env::var("DIV_COLUMN_PAGES").ok();
    let (first, last) = given
        .as_deref()
        .unwrap_or("0..24")
        .split_once("..")
        .expect("first..last");
    let seeds: Vec<u64> = (first.parse().unwrap()..last.parse().unwrap()).collect();
    let found = if given.is_some() {
        // What thousands of pages leave behind counts too.
        lay_out(&seeds, 9 << 30, Duration::from_secs(60))
    } else {
        lay_out(&seeds, HEAP_LIMIT, TIME_LIMIT)
    };
    println!("the most on the heap at once: {}", heap_limit::most());
    if given.is_some() {
        for layout in found.iter().take(10) {
            eprintln!(
                "columns {} step {}: {:?}, {} fragments",
                layout.seed, layout.step, layout.time, layout.fragments
            );
        }
        eprintln!(
            "{} layouts, {:?} in all, {} fragments",
            found.len(),
            found.iter().map(|layout| layout.time).sum::<Duration>(),
            found.iter().map(|layout| layout.fragments).sum::<u64>()
        );
        if !cfg!(debug_assertions) {
            assert!(found[0].time < Duration::from_secs(1));
        }
    }
}

/// Columns 2 px high around two levels of columns that hold a block and a
/// flex box or a spanner, also where the block avoids breaks: twice the height
/// makes twice the columns on each level, not four or eight times.
#[test]
fn fragments_grow_with_the_columns() {
    let count = |height: f32, with_flex: bool, avoids_breaks: bool| {
        let mut doc = Document::new();
        let root = doc.root();
        let mut add = |parent: NodeId, style: &dyn Fn(&mut ComputedStyleFields)| {
            let node = doc.create_node(ElementTag::Div);
            doc.append_child(parent, node);
            doc.update_resolved_style(node, |fields| {
                fields.display = Display::Block;
                style(fields);
            });
            node
        };
        let outer = add(root, &|style| {
            style.column_count = Some(1);
            style.column_fill = ColumnFill::Auto;
            style.height = Length::px(2.0);
        });
        let middle = add(outer, &|style| style.column_count = Some(2));
        let inner = add(middle, &|style| style.column_count = Some(3));
        add(inner, &|style| {
            style.height = Length::px(height);
            if avoids_breaks {
                style.break_inside = BreakInside::Avoid;
            }
        });
        add(inner, &|style| {
            style.height = Length::px(4.0);
            if with_flex {
                style.display = Display::Flex;
            } else {
                style.column_span = ColumnSpan::All;
            }
        });
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(600), LayoutUnit::from_i32(400));
        fragments(&crate::block::block_layout(&doc, doc.root(), &space))
    };
    for (with_flex, avoids_breaks) in [(true, false), (false, false), (true, true), (false, true)] {
        let [once, twice, more] =
            [300.0, 600.0, 1200.0].map(|height| count(height, with_flex, avoids_breaks));
        eprintln!("flex {with_flex}, avoid {avoids_breaks}: {once}, {twice}, {more}");
        assert!(once > 150, "{once} fragments");
        assert!(twice * 10 <= once * 21, "{once}, then {twice} fragments");
        assert!(more * 10 <= twice * 21, "{twice}, then {more} fragments");
    }
}
