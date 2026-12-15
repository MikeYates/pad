use std::{env, fs, io, path::PathBuf};

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn write_u32_be(out: &mut Vec<u8>, value: usize) -> io::Result<()> {
    let value = u32::try_from(value)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "ICNS length overflow"))?;
    out.extend_from_slice(&value.to_be_bytes());
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 4 || args.len() % 2 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: build-icns OUTPUT TAG PNG [TAG PNG ...]",
        ));
    }

    let output = PathBuf::from(&args[1]);
    let mut chunks: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for pair in args[2..].chunks_exact(2) {
        let tag: [u8; 4] = pair[0].as_bytes().try_into().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "ICNS tags must be four ASCII bytes",
            )
        })?;
        if chunks.iter().any(|(existing, _)| existing == &tag) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "ICNS chunk tags must be unique",
            ));
        }

        let data = fs::read(&pair[1])?;
        if !data.starts_with(PNG_SIGNATURE) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is not a PNG image", pair[1]),
            ));
        }
        chunks.push((tag, data));
    }

    let toc_len = 8 + chunks.len() * 8;
    let image_chunks_len: usize = chunks.iter().map(|(_, data)| 8 + data.len()).sum();
    let total_len = 8 + toc_len + image_chunks_len;
    let mut icns = Vec::with_capacity(total_len);
    icns.extend_from_slice(b"icns");
    write_u32_be(&mut icns, total_len)?;
    icns.extend_from_slice(b"TOC ");
    write_u32_be(&mut icns, toc_len)?;

    for (tag, data) in &chunks {
        icns.extend_from_slice(tag);
        write_u32_be(&mut icns, 8 + data.len())?;
    }
    for (tag, data) in chunks {
        icns.extend_from_slice(&tag);
        write_u32_be(&mut icns, 8 + data.len())?;
        icns.extend_from_slice(&data);
    }

    fs::write(output, icns)
}
