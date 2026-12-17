#![allow(dead_code)]

//! A small JPEG writer for the tests: a grey picture made of flat 8 by 8 blocks, with an optional EXIF
//! orientation. Flat blocks need only the DC coefficient, so a twelve-megapixel picture is a few kilobytes.

struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, value: u32, len: u32) {
        for i in (0..len).rev() {
            self.acc = self.acc << 1 | (value >> i & 1);
            self.n += 1;
            if self.n == 8 {
                let b = self.acc as u8;
                self.out.push(b);
                if b == 0xff {
                    self.out.push(0);
                }
                self.acc = 0;
                self.n = 0;
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        while self.n != 0 {
            self.put(1, 1);
        }
        self.out
    }
}

fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    let mut s = vec![0xff, marker];
    s.extend(((body.len() + 2) as u16).to_be_bytes());
    s.extend(body);
    s
}

fn exif(orientation: u16) -> Vec<u8> {
    let mut b = b"Exif\0\0MM\0\x2a\0\0\0\x08".to_vec();
    b.extend([0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1]);
    b.extend(orientation.to_be_bytes());
    b.extend([0, 0, 0, 0, 0, 0]);
    segment(0xe1, &b)
}

/// A grey JPEG `w` by `h` (both multiples of 8) whose brightness at each 8 by 8 block is `grey(bx, by)`.
pub fn grey_jpeg(
    w: u16,
    h: u16,
    orientation: Option<u16>,
    grey: impl Fn(u32, u32) -> u8,
) -> Vec<u8> {
    assert!(w % 8 == 0 && h % 8 == 0);
    let mut file = vec![0xff, 0xd8];
    if let Some(o) = orientation {
        file.extend(exif(o));
    }
    file.extend(segment(0xdb, &[&[0u8][..], &[8u8; 64]].concat()));
    let mut sof = vec![8];
    sof.extend(h.to_be_bytes());
    sof.extend(w.to_be_bytes());
    sof.extend([1, 1, 0x11, 0]);
    file.extend(segment(0xc0, &sof));
    // Twelve DC categories with a four-bit code each, and an AC table holding only the end of block.
    let mut dc = vec![0u8];
    dc.extend([0, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    dc.extend(0..12u8);
    file.extend(segment(0xc4, &dc));
    let mut ac = vec![0x10u8];
    ac.extend([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    ac.push(0);
    file.extend(segment(0xc4, &ac));
    file.extend(segment(0xda, &[1, 1, 0x00, 0, 63, 0]));
    let mut bits = Bits {
        out: Vec::new(),
        acc: 0,
        n: 0,
    };
    let mut prev = 0i32;
    for by in 0..u32::from(h) / 8 {
        for bx in 0..u32::from(w) / 8 {
            let dc = i32::from(grey(bx, by)) - 128;
            let diff = dc - prev;
            prev = dc;
            let cat = 32 - diff.unsigned_abs().leading_zeros();
            bits.put(cat, 4);
            if cat > 0 {
                let v = match diff > 0 {
                    true => diff,
                    false => diff + (1 << cat) - 1,
                };
                bits.put(v as u32, cat);
            }
            bits.put(0, 1);
        }
    }
    file.extend(bits.finish());
    file.extend([0xff, 0xd9]);
    file
}
