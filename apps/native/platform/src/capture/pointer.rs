//! Desktop Duplication hands over the mouse pointer beside the picture, so it has
//! to be drawn in for viewers to see it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One bit for each pixel, twice: what to keep of the picture, then what to flip.
    Monochrome,
    /// Blue, green, red, and how much of it covers the picture.
    Color,
    /// As above, but the last byte says replace (0) or flip (anything else).
    MaskedColor,
}

pub struct Shape {
    pub kind: Kind,
    pub bytes: Vec<u8>,
    pub width: u32,
    /// Both halves together when monochrome.
    pub height: u32,
    pub pitch: u32,
}

#[derive(Default)]
pub struct Pointer {
    pub shape: Option<Shape>,
    pub x: i32,
    pub y: i32,
    pub visible: bool,
}

impl Pointer {
    /// Onto blue-green-red-alpha pixels. What reaches past an edge is left out.
    pub fn draw(&self, pixels: &mut [u8], stride: u32, width: u32, height: u32) {
        let Some(shape) = self.shape.as_ref().filter(|_| self.visible) else {
            return;
        };
        let rows = match shape.kind {
            Kind::Monochrome => shape.height / 2,
            _ => shape.height,
        };
        for row in 0..rows {
            for column in 0..shape.width {
                let (x, y) = (self.x + column as i32, self.y + row as i32);
                if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                    continue;
                }
                let at = y as usize * stride as usize + x as usize * 4;
                if let Some(under) = pixels.get_mut(at..at + 3) {
                    shape.blend(column, row, rows, under);
                }
            }
        }
    }
}

impl Shape {
    fn blend(&self, column: u32, row: u32, rows: u32, under: &mut [u8]) {
        let pitch = self.pitch as usize;
        if self.kind == Kind::Monochrome {
            let bit = |row: u32| {
                let byte = self.bytes.get(row as usize * pitch + column as usize / 8);
                byte.is_some_and(|byte| byte & (0x80 >> (column % 8)) != 0)
            };
            let (keep, flip) = (bit(row), bit(row + rows));
            for channel in under {
                *channel = if keep { *channel } else { 0 } ^ if flip { 255 } else { 0 };
            }
            return;
        }
        let at = row as usize * pitch + column as usize * 4;
        let Some(&[blue, green, red, mask]) = self.bytes.get(at..at + 4) else {
            return;
        };
        for (channel, over) in under.iter_mut().zip([blue, green, red]) {
            *channel = match self.kind {
                Kind::MaskedColor if mask == 0 => over,
                Kind::MaskedColor => *channel ^ over,
                _ => {
                    let (over, mask) = (u32::from(over), u32::from(mask));
                    ((over * mask + u32::from(*channel) * (255 - mask)) / 255) as u8
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey 3 × 1 picture with one spare pixel of row padding.
    fn drawn(kind: Kind, bytes: Vec<u8>, width: u32, height: u32, pitch: u32, x: i32) -> [u8; 12] {
        let mut pixels = [100; 16];
        let shape = Some(Shape {
            kind,
            bytes,
            width,
            height,
            pitch,
        });
        Pointer {
            shape,
            x,
            y: 0,
            visible: true,
        }
        .draw(&mut pixels, 16, 3, 1);
        assert_eq!(pixels[12..], [100; 4], "drew into the padding");
        pixels[..12].try_into().unwrap()
    }

    #[test]
    fn each_kind_covers_flips_or_keeps() {
        let color = vec![200, 0, 0, 255, 200, 0, 0, 0];
        let out = drawn(Kind::Color, color, 2, 1, 8, 0);
        assert_eq!(out[..8], [200, 0, 0, 100, 100, 100, 100, 100]);

        let masked = vec![7, 8, 9, 0, 255, 255, 255, 255];
        let out = drawn(Kind::MaskedColor, masked, 2, 1, 8, 0);
        assert_eq!(out[..8], [7, 8, 9, 100, 155, 155, 155, 100]);

        // Black, untouched, flipped.
        let bits = vec![0b0110_0000, 0b0010_0000];
        let out = drawn(Kind::Monochrome, bits, 3, 2, 1, 0);
        assert_eq!(out, [0, 0, 0, 100, 100, 100, 100, 100, 155, 155, 155, 100]);
    }

    #[test]
    fn a_pointer_over_the_edge_is_cut_off() {
        let color = [9, 9, 9, 255].repeat(6);
        let left = drawn(Kind::Color, color.clone(), 2, 3, 8, -1);
        assert_eq!(left[..8], [9, 9, 9, 100, 100, 100, 100, 100]);
        let right = drawn(Kind::Color, color, 2, 3, 8, 2);
        assert_eq!(right[4..], [100, 100, 100, 100, 9, 9, 9, 100]);
    }
}
