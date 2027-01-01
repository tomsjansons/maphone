//! Pixels to a PNG file, as bytes. Written here, as the crate `png` needs std. Without transparency or filters.
use crate::draw::Picture;
use alloc::vec::Vec;

impl Picture {
    /// The bytes of a PNG file.
    pub fn png(&self) -> Vec<u8> {
        let width = usize::try_from(self.width).unwrap_or(0).max(1);
        let mut rows = Vec::with_capacity(self.rgba.len() / 4 * 3 + self.rgba.len() / width / 4);
        for row in self.rgba.chunks_exact(width.saturating_mul(4)) {
            rows.push(0); // No filter.
            for [r, g, b, _] in row.as_chunks().0 {
                rows.extend_from_slice(&[*r, *g, *b]);
            }
        }
        let mut head = Vec::with_capacity(13);
        head.extend_from_slice(&self.width.to_be_bytes());
        head.extend_from_slice(&self.height.to_be_bytes());
        head.extend_from_slice(&[8, 2, 0, 0, 0]); // Eight bits for each of red, green and blue.
        let mut file = Vec::from(*b"\x89PNG\r\n\x1a\n");
        chunk(&mut file, b"IHDR", &head);
        chunk(
            &mut file,
            b"IDAT",
            &miniz_oxide::deflate::compress_to_vec_zlib(&rows, 3),
        );
        chunk(&mut file, b"IEND", &[]);
        file
    }
}

fn chunk(file: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    // A picture has at most 8192x8192 pixels, so this always fits.
    file.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
    file.extend_from_slice(name);
    file.extend_from_slice(data);
    let sum = name.iter().chain(data).fold(u32::MAX, |sum, byte| {
        (sum >> 8) ^ CRC[usize::from(sum.to_le_bytes()[0] ^ byte)]
    });
    file.extend_from_slice(&(!sum).to_be_bytes());
}

const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                0xedb8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};
