//! Collects samples into fixed-size chunks.

pub struct Chunker {
    size: usize,
    buf: Vec<i16>,
}

impl Chunker {
    pub fn new(size: usize) -> Self {
        assert!(size > 0, "chunk size must be positive");
        Self { size, buf: Vec::with_capacity(size * 2) }
    }

    /// Appends samples and returns every completed chunk; the remainder is kept.
    pub fn push(&mut self, samples: &[i16]) -> Vec<Vec<i16>> {
        self.buf.extend_from_slice(samples);
        let full = self.buf.len() / self.size * self.size;
        if full == 0 {
            return Vec::new();
        }
        let chunks = self.buf[..full].chunks(self.size).map(<[i16]>::to_vec).collect();
        self.buf.drain(..full);
        chunks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunker_emits_full_chunks_and_keeps_rest() {
        let mut c = Chunker::new(4);
        assert!(c.push(&[1, 2, 3]).is_empty());
        assert_eq!(c.push(&[4, 5, 6, 7, 8, 9, 10]), vec![vec![1, 2, 3, 4], vec![5, 6, 7, 8]]);
        assert_eq!(c.push(&[11, 12]), vec![vec![9, 10, 11, 12]]);
    }
}
