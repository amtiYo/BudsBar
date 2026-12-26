//! Where the charge comes from. Each source only parses its own data, `link` chooses between them.

pub mod apple;
pub mod fast_pair;
pub mod samsung;
pub mod system;

/// Random bytes for the tests of the parsers. The same seed gives the same bytes, so a failure can be repeated.
#[cfg(test)]
mod noise {
    use crate::status::Status;

    pub struct Noise(u64);

    impl Noise {
        pub fn new(seed: u64) -> Self {
            Self(seed)
        }

        /// SplitMix64.
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ z >> 31
        }

        /// A number from 0 up to `end`, without `end` itself.
        pub fn below(&mut self, end: usize) -> usize {
            (self.next() % end as u64) as usize
        }

        /// Half of the bytes are `likely`: purely random ones almost never look like the start of a message.
        pub fn bytes(&mut self, longest: usize, likely: &[u8]) -> Vec<u8> {
            let length = self.below(longest + 1);
            let mut byte = || if self.below(2) == 0 { likely[self.below(likely.len())] } else { self.next() as u8 };
            (0..length).map(|_| byte()).collect()
        }

        /// Loses, changes or adds one byte.
        pub fn spoil(&mut self, message: &mut Vec<u8>) {
            let at = self.below(message.len());
            match self.below(3) {
                0 => drop(message.remove(at)),
                1 => message[at] ^= 1 << self.below(8),
                _ => message.insert(at, self.next() as u8),
            }
        }
    }

    pub fn check(status: &Status) {
        assert!(status.units().all(|(_, u)| u.percent <= 100) && status.case.is_none_or(|c| c <= 100), "{status:?}");
    }
}
