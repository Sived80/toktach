//! The icons of the program, drawn from the SVG while building: no binary file is kept, and the
//! drawing has one source. It knows what that file uses, which is filled polygons.

/// Points drawn along each side of a pixel, for smooth edges.
const FINE: usize = 8;

pub struct Shape {
    pub points: Vec<(f64, f64)>,
    pub color: [u8; 3],
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    rest.split_once('"').map(|(value, _)| value)
}

fn point_of(pair: &str) -> Option<(f64, f64)> {
    let (x, y) = pair.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

fn shape_of(tag: &str) -> Option<Shape> {
    let points = attribute(tag, "points")?.split_whitespace().map(point_of);
    let color = u32::from_str_radix(attribute(tag, "fill")?.strip_prefix('#')?, 16).ok()?;
    let [_, red, green, blue] = color.to_be_bytes();
    Some(Shape {
        points: points.collect::<Option<_>>()?,
        color: [red, green, blue],
    })
}

/// The side of the drawing and its polygons; None when the file is not of this kind.
pub fn shapes(svg: &str) -> Option<(f64, Vec<Shape>)> {
    let side = attribute(svg, "width")?.parse().ok()?;
    let tags = svg.split("<polygon").skip(1);
    let found: Option<Vec<Shape>> = tags.map(shape_of).collect();
    found
        .filter(|found| !found.is_empty())
        .map(|found| (side, found))
}

fn is_inside(points: &[(f64, f64)], x: f64, y: f64) -> bool {
    let next = points.iter().cycle().skip(1);
    let crossings = points.iter().zip(next).filter(|((ax, ay), (bx, by))| {
        (ay > &y) != (by > &y) && x < (bx - ax) * (y - ay) / (by - ay) + ax
    });
    crossings.count() % 2 == 1
}

/// The color and the opacity of one pixel, from the fine points that fall in a shape.
fn pixel(shapes: &[Shape], left: f64, top: f64, step: f64) -> [u8; 4] {
    let (mut sum, mut hits) = ([0usize; 3], 0);
    for n in 0..FINE * FINE {
        let x = left + ((n % FINE) as f64 + 0.5) * step;
        let y = top + ((n / FINE) as f64 + 0.5) * step;
        if let Some(shape) = shapes.iter().find(|shape| is_inside(&shape.points, x, y)) {
            hits += 1;
            (0..3).for_each(|part| sum[part] += shape.color[part] as usize);
        }
    }
    let mean = |part: usize| (sum[part] / hits.max(1)) as u8;
    let opacity = (hits * 255 / (FINE * FINE)) as u8;
    [mean(0), mean(1), mean(2), opacity]
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

fn adler(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1u32, 0u32), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65521;
        (a, (b + a) % 65521)
    });
    b << 16 | a
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let named = [kind.as_slice(), data].concat();
    let length = (data.len() as u32).to_be_bytes();
    [&length, named.as_slice(), &crc(&named).to_be_bytes()].concat()
}

/// The data as it is, in the form that a PNG asks for.
fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(usize::from(u16::MAX)).peekable();
    while let Some(block) = blocks.next() {
        let length = block.len() as u16;
        out.push(u8::from(blocks.peek().is_none()));
        out.extend(length.to_le_bytes());
        out.extend((!length).to_le_bytes());
        out.extend(block);
    }
    out.extend(adler(data).to_be_bytes());
    out
}

pub fn png(side: f64, shapes: &[Shape], size: u32) -> Vec<u8> {
    let scale = side / f64::from(size);
    let mut rows = Vec::new();
    for y in 0..size {
        rows.push(0);
        for x in 0..size {
            let corner = (f64::from(x) * scale, f64::from(y) * scale);
            rows.extend(pixel(shapes, corner.0, corner.1, scale / FINE as f64));
        }
    }
    let size = size.to_be_bytes();
    let header = [size.as_slice(), &size, &[8, 6, 0, 0, 0]].concat();
    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(b"IHDR", &header),
        chunk(b"IDAT", &stored(&rows)),
        chunk(b"IEND", &[]),
    ]
    .concat()
}

/// An icon of Windows: a list of pictures, one for each size.
pub fn ico(pictures: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut list = vec![0, 0, 1, 0];
    list.extend((pictures.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pictures.len();
    for (size, picture) in pictures {
        // The largest size, 256, is written as zero.
        let side = *size as u8;
        list.extend([side, side, 0, 0, 1, 0, 32, 0]);
        list.extend((picture.len() as u32).to_le_bytes());
        list.extend((offset as u32).to_le_bytes());
        offset += picture.len();
    }
    pictures
        .iter()
        .for_each(|(_, picture)| list.extend(picture));
    list
}
