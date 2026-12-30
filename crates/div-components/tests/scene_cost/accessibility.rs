//! Optional cost of delivering tree updates for these same frames.

use div::{AccessibilityTreeUpdate, Document};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Updates {
    elapsed: Duration,
    nodes: usize,
    latest: Option<AccessibilityTreeUpdate>,
}

impl Updates {
    pub(super) fn enabled() -> Option<Self> {
        std::env::var_os("DIV_FRAME_ACCESSIBILITY").map(|_| Self::default())
    }

    pub(super) fn deliver(&mut self, doc: &Document) {
        let start = Instant::now();
        let tree = doc.accessibility_update().unwrap();
        self.nodes += tree.nodes.len();
        self.latest = Some(tree);
        self.elapsed += start.elapsed();
    }

    pub(super) fn report(&mut self, name: &str, batch: usize, count: usize) {
        let ms = self.elapsed.as_secs_f64() * 1000.0 / count as f64;
        println!(
            "accessibility {name} {batch} elapsed {ms:.3} ms per step, {} nodes in batch",
            self.nodes
        );
        if let Some(dir) = std::env::var_os("DIV_FRAME_DUMP") {
            let path = std::path::PathBuf::from(dir).join(format!("{name}-{batch}.tree"));
            std::fs::write(path, format!("{:?}", self.latest.as_ref().unwrap())).unwrap();
        }
        *self = Self::default();
    }
}
