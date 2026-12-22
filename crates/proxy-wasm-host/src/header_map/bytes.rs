//! The bytes of one key or value of a [`VecHeaderMap`](super::VecHeaderMap).

use std::fmt;

/// The longest key or value held inside the pair with no allocation.
///
/// Most header names and many values are this short, so a write of such a
/// pair allocates nothing beyond the vector of pairs.
/// It keeps [`PairBytes`] at the size of a `Vec<u8>`.
const INLINE_CAPACITY: usize = 22;

/// A key or a value of a pair, held inline up to [`INLINE_CAPACITY`] bytes
/// and in a boxed slice above that.
///
/// The representation is private, so an inline length is always in bounds.
#[derive(Clone)]
pub(super) struct PairBytes(Repr);

#[derive(Clone)]
enum Repr {
    Inline {
        len: u8,
        data: [u8; INLINE_CAPACITY],
    },
    Heap(Box<[u8]>),
}

impl PairBytes {
    /// A copy of `bytes`.
    pub(super) fn copy_of(bytes: &[u8]) -> Self {
        match u8::try_from(bytes.len()) {
            Ok(len) if bytes.len() <= INLINE_CAPACITY => {
                let mut data = [0; INLINE_CAPACITY];
                data[..bytes.len()].copy_from_slice(bytes);
                Self(Repr::Inline { len, data })
            }
            _ => Self(Repr::Heap(bytes.into())),
        }
    }

    pub(super) fn as_slice(&self) -> &[u8] {
        match &self.0 {
            Repr::Inline { len, data } => &data[..usize::from(*len)],
            Repr::Heap(bytes) => bytes,
        }
    }
}

impl From<Vec<u8>> for PairBytes {
    /// Keeps the buffer of a long vector, and copies a short one inline.
    fn from(bytes: Vec<u8>) -> Self {
        if bytes.len() <= INLINE_CAPACITY {
            Self::copy_of(&bytes)
        } else {
            Self(Repr::Heap(bytes.into_boxed_slice()))
        }
    }
}

impl PartialEq for PairBytes {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for PairBytes {}

impl fmt::Debug for PairBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_slice().fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_inline(bytes: &PairBytes) -> bool {
        matches!(bytes.0, Repr::Inline { .. })
    }

    #[test]
    fn bytes_at_the_inline_capacity_stay_inline() {
        // Arrange
        let bytes = [7_u8; INLINE_CAPACITY];

        // Act
        let held = PairBytes::copy_of(&bytes);

        // Assert
        assert!(is_inline(&held));
        assert_eq!(held.as_slice(), bytes.as_slice());
    }

    #[test]
    fn bytes_above_the_inline_capacity_go_to_the_heap() {
        // Arrange
        let bytes = [7_u8; INLINE_CAPACITY + 1];

        // Act
        let held = PairBytes::copy_of(&bytes);

        // Assert
        assert!(!is_inline(&held));
        assert_eq!(held.as_slice(), bytes.as_slice());
    }

    #[test]
    fn a_short_vector_is_copied_inline_and_a_long_one_keeps_its_bytes() {
        // Arrange
        let short = vec![3_u8; INLINE_CAPACITY];
        let long = vec![4_u8; INLINE_CAPACITY + 8];

        // Act
        let held = (
            PairBytes::from(short.clone()),
            PairBytes::from(long.clone()),
        );

        // Assert
        assert!(is_inline(&held.0));
        assert_eq!(held.0.as_slice(), short.as_slice());
        assert!(!is_inline(&held.1));
        assert_eq!(held.1.as_slice(), long.as_slice());
    }

    #[test]
    fn equality_and_debug_read_the_bytes_and_not_the_storage() {
        // Arrange
        let inline = PairBytes::copy_of(b"ab");
        let heap = PairBytes(Repr::Heap(b"ab".as_slice().into()));
        let other = PairBytes::copy_of(b"ac");

        // Act
        let equal = (inline == heap, inline == other);

        // Assert
        assert_eq!(equal, (true, false));
        assert_eq!(format!("{inline:?}"), format!("{:?}", b"ab".as_slice()));
        assert_eq!(format!("{heap:?}"), format!("{:?}", b"ab".as_slice()));
    }

    #[test]
    fn a_pair_of_bytes_is_as_large_as_a_pair_of_vectors() {
        // Arrange
        let vector_pair = size_of::<(Vec<u8>, Vec<u8>)>();

        // Act
        let bytes_pair = size_of::<(PairBytes, PairBytes)>();

        // Assert
        assert_eq!(bytes_pair, vector_pair);
    }
}
