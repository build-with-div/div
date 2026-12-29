//! A frame's pixels, shared between whoever drew it and whoever shows it.

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// Bytes that several owners read and none can change for the others.
///
/// A clone shares the bytes instead of copying them. Writing copies them
/// first when another clone still has them, so the frame a renderer keeps to
/// draw the next one from can go to a presenter without a copy, and is
/// written in place once the presenter is done with it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct PixelBuffer(Arc<Vec<u8>>);

impl PixelBuffer {
    /// The bytes as a vector: without a copy when this is the only owner.
    pub fn into_vec(self) -> Vec<u8> {
        Arc::unwrap_or_clone(self.0)
    }

    /// The bytes as a vector, or nothing while another clone has them.
    pub fn into_only(self) -> Option<Vec<u8>> {
        Arc::into_inner(self.0)
    }
}

impl From<Vec<u8>> for PixelBuffer {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Arc::new(bytes))
    }
}

impl Deref for PixelBuffer {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl DerefMut for PixelBuffer {
    fn deref_mut(&mut self) -> &mut [u8] {
        let bytes: &mut Vec<u8> = Arc::make_mut(&mut self.0);
        bytes
    }
}

impl AsRef<[u8]> for PixelBuffer {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl<'a> IntoIterator for &'a PixelBuffer {
    type Item = &'a u8;
    type IntoIter = std::slice::Iter<'a, u8>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl PartialEq<Vec<u8>> for PixelBuffer {
    fn eq(&self, other: &Vec<u8>) -> bool {
        **self == **other
    }
}

impl PartialEq<[u8]> for PixelBuffer {
    fn eq(&self, other: &[u8]) -> bool {
        **self == *other
    }
}

impl PartialEq<&[u8]> for PixelBuffer {
    fn eq(&self, other: &&[u8]) -> bool {
        **self == **other
    }
}

/// The length only: a frame's bytes would fill the log.
impl fmt::Debug for PixelBuffer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PixelBuffer({} bytes)", self.len())
    }
}

#[cfg(test)]
mod tests {
    use super::PixelBuffer;

    #[test]
    fn a_clone_shares_the_bytes_until_one_side_writes() {
        let mut drawn = PixelBuffer::from(vec![1, 2, 3, 4]);
        let shown = drawn.clone();
        assert_eq!(drawn.as_ptr(), shown.as_ptr());

        drawn[1] = 9;
        assert_eq!(shown, vec![1, 2, 3, 4]);
        assert_eq!(drawn, vec![1, 9, 3, 4]);
        assert_ne!(drawn.as_ptr(), shown.as_ptr());
    }

    #[test]
    fn the_only_owner_writes_in_place() {
        let mut drawn = PixelBuffer::from(vec![1, 2, 3, 4]);
        let at = drawn.as_ptr();
        drop(drawn.clone());
        drawn[0] = 7;
        assert_eq!(drawn.as_ptr(), at);
        let bytes = drawn.into_vec();
        assert_eq!((bytes.as_ptr(), bytes), (at, vec![7, 2, 3, 4]));
    }

    #[test]
    fn a_shared_buffer_becomes_a_vector_of_its_own() {
        let drawn = PixelBuffer::from(vec![5; 8]);
        let shown = drawn.clone();
        assert_eq!(drawn.clone().into_only(), None);
        let mut bytes = drawn.into_vec();
        bytes[0] = 0;
        assert_eq!(shown, vec![5; 8]);
        assert_eq!(shown.into_only(), Some(vec![5; 8]));
    }
}
