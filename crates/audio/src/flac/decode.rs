use loosetype_contracts::limits::{MAX_DICTATION_MS, SAMPLE_RATE};
use loosetype_contracts::{ErrorCode, Result};

/// A small damaged file must not expand without end.
const MAX_SAMPLES: usize = (MAX_DICTATION_MS / 1000 * SAMPLE_RATE * 2) as usize;

pub fn decode(bytes: &[u8]) -> Result<Vec<i16>> {
    read_stream(bytes).ok_or_else(|| ErrorCode::InvalidInput.into())
}

fn read_stream(bytes: &[u8]) -> Option<Vec<i16>> {
    let mut rest = bytes.strip_prefix(b"fLaC")?;
    let mut total = None;
    loop {
        let (header, after) = rest.split_first_chunk::<4>()?;
        let length = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        let (block, after) = after.split_at_checked(length)?;
        // STREAMINFO: the sample count is the last 36 bits before the checksum.
        if header[0] & 0x7f == 0 {
            let field = u64::from_be_bytes(*block.get(10..)?.first_chunk::<8>()?);
            total = Some((field & 0x000f_ffff_ffff) as usize);
        }
        rest = after;
        if header[0] & 0x80 != 0 {
            break;
        }
    }
    let total = total?;
    let mut samples = Vec::new();
    while !rest.is_empty() {
        let length = read_frame(rest, &mut samples)?;
        rest = &rest[length..];
        if samples.len() > MAX_SAMPLES {
            return None;
        }
    }
    (samples.len() == total).then_some(samples)
}

/// Appends one frame's samples and returns the frame's length in bytes.
fn read_frame(bytes: &[u8], out: &mut Vec<i16>) -> Option<usize> {
    let mut bits = Bits { bytes, at: 0 };
    if bits.read(15)? != 0x7ffc {
        return None;
    }
    bits.read(1)?;
    let size_code = bits.read(4)?;
    let rate_code = bits.read(4)?;
    // One channel.
    if bits.read(4)? != 0 {
        return None;
    }
    bits.read(4)?;
    // The frame or sample number, coded like UTF-8.
    let first = bits.read(8)?;
    for _ in 1..(first as u8).leading_ones() {
        bits.read(8)?;
    }
    let size = match size_code {
        1 => 192,
        2..=5 => 576 << (size_code - 2),
        6 => bits.read(8)? + 1,
        7 => bits.read(16)? + 1,
        8..=15 => 256 << (size_code - 8),
        _ => return None,
    };
    match rate_code {
        12 => bits.read(8)?,
        13 | 14 => bits.read(16)?,
        _ => 0,
    };
    // Header checksum; the frame checksum covers it too.
    bits.read(8)?;
    for sample in read_subframe(&mut bits, size)? {
        out.push(i16::try_from(sample).ok()?);
    }
    let length = bits.at.div_ceil(8);
    let checksum = bytes.get(length..length + 2)?;
    (checksum == crc16(&bytes[..length]).to_be_bytes()).then_some(length + 2)
}

fn read_subframe(bits: &mut Bits, size: usize) -> Option<Vec<i64>> {
    if bits.read(1)? != 0 {
        return None;
    }
    let kind = bits.read(6)?;
    let wasted = if bits.read(1)? == 1 {
        bits.unary()? + 1
    } else {
        0
    };
    let width = 16_u32.checked_sub(wasted).filter(|w| *w > 0)?;
    let mut samples = match kind {
        0 => vec![bits.signed(width)?; size],
        1 => (0..size)
            .map(|_| bits.signed(width))
            .collect::<Option<_>>()?,
        8..=12 => {
            const FIXED: [&[i64]; 5] = [&[], &[1], &[2, -1], &[3, -3, 1], &[4, -6, 4, -1]];
            let coefficients = FIXED[kind - 8];
            let warm_up = read_warm_up(bits, coefficients.len(), width)?;
            predict(bits, size, warm_up, coefficients, 0)?
        }
        32..=63 => {
            let order = kind - 31;
            let warm_up = read_warm_up(bits, order, width)?;
            let precision = bits.read(4)? as u32 + 1;
            let shift = u32::try_from(bits.signed(5)?).ok()?;
            let coefficients: Vec<i64> = (0..order)
                .map(|_| bits.signed(precision))
                .collect::<Option<_>>()?;
            predict(bits, size, warm_up, &coefficients, shift)?
        }
        _ => return None,
    };
    for sample in &mut samples {
        *sample <<= wasted;
    }
    Some(samples)
}

fn read_warm_up(bits: &mut Bits, order: usize, width: u32) -> Option<Vec<i64>> {
    (0..order).map(|_| bits.signed(width)).collect()
}

/// Adds the Rice-coded residual to the prediction from the samples before.
fn predict(
    bits: &mut Bits,
    size: usize,
    mut samples: Vec<i64>,
    coefficients: &[i64],
    shift: u32,
) -> Option<Vec<i64>> {
    let order = samples.len();
    let method = bits.read(2)?;
    if method > 1 {
        return None;
    }
    let parameter_width = 4 + method as u32;
    let escape = (1 << parameter_width) - 1;
    let partitions = 1_usize << bits.read(4)?;
    for partition in 0..partitions {
        let mut count = size / partitions;
        if partition == 0 {
            count = count.checked_sub(order)?;
        }
        let parameter = bits.read(parameter_width)? as u32;
        let raw_width = if parameter as usize == escape {
            Some(bits.read(5)? as u32)
        } else {
            None
        };
        for _ in 0..count {
            let residual = match raw_width {
                Some(width) => bits.signed(width)?,
                None => {
                    let high = u64::from(bits.unary()?) << parameter;
                    let folded = high | bits.read(parameter)? as u64;
                    (folded >> 1) as i64 ^ -((folded & 1) as i64)
                }
            };
            let prediction = coefficients
                .iter()
                .zip(samples.iter().rev())
                .fold(0_i64, |sum, (c, s)| sum.wrapping_add(c.wrapping_mul(*s)));
            samples.push(residual.wrapping_add(prediction >> shift));
        }
    }
    (samples.len() == size).then_some(samples)
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<usize> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.bytes.get(self.at / 8)?;
            value = (value << 1) | usize::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn signed(&mut self, count: u32) -> Option<i64> {
        if count == 0 {
            return Some(0);
        }
        let value = self.read(count)? as i64;
        Some((value << (64 - count)) >> (64 - count))
    }

    /// The number of zeros before the next one.
    fn unary(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.read(1)? == 0 {
            zeros += 1;
        }
        Some(zeros)
    }
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(*byte) << 8), |crc, _| {
            (crc << 1) ^ if crc & 0x8000 == 0 { 0 } else { 0x8005 }
        })
    })
}
