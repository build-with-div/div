//! One shared blur mask filter per blur (box and text shadows).
//!
//! The damage between two recordings (RFC 0006 A1) fingerprints a paint's
//! effects by object, and cannot bound a draw with a mask filter. Painting a
//! shadow made a new blur filter in every recording, so every shadow chunk
//! changed in every frame and damaged its whole clip: in a page of shadcn
//! components, a hover re-rastered nearly the whole viewport. A filter from
//! here is the same object for the same blur in every recording, and
//! [`blur_outset`] tells the damage how far it can spread.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use skia_safe::{BlurStyle, MaskFilter};

/// Most distinct blurs kept. Past it the cache restarts; a filter made
/// before then keeps drawing, but its chunks damage as unbounded.
const CAPACITY: usize = 4096;

#[derive(Default)]
struct Blurs {
    by_blur: HashMap<(i32, u32, bool), MaskFilter>,
    /// Sigma by filter object, for the filters in `by_blur`.
    sigma: HashMap<usize, f32>,
}

static BLURS: OnceLock<Mutex<Blurs>> = OnceLock::new();

fn identity(filter: &MaskFilter) -> usize {
    use skia_safe::wrapper::PointerWrapper;
    filter.inner() as *const _ as usize
}

/// The blur mask filter for `style` and `sigma`: the same object for the
/// same arguments, as long as the cache keeps it.
pub(crate) fn blur_mask_filter(
    style: BlurStyle,
    sigma: f32,
    respect_ctm: bool,
) -> Option<MaskFilter> {
    let mut blurs = BLURS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let key = (style as i32, sigma.to_bits(), respect_ctm);
    if let Some(filter) = blurs.by_blur.get(&key) {
        return Some(filter.clone());
    }
    let filter = MaskFilter::blur(style, sigma, respect_ctm)?;
    if blurs.by_blur.len() >= CAPACITY {
        *blurs = Blurs::default();
    }
    // Only a blur in local coordinates bounds a draw in the coordinates
    // its geometry is in.
    if respect_ctm {
        blurs.sigma.insert(identity(&filter), sigma);
    }
    blurs.by_blur.insert(key, filter.clone());
    Some(filter)
}

/// How far `filter` can spread a draw's coverage, in the coordinates the
/// blur's sigma is in, if it is a blur from [`blur_mask_filter`]. Skia's
/// blur reaches three sigma.
pub(crate) fn blur_outset(filter: &MaskFilter) -> Option<f32> {
    let blurs = BLURS
        .get()?
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    blurs
        .sigma
        .get(&identity(filter))
        .map(|sigma| (3.0 * sigma).ceil() + 1.0)
}
