//! Length prefixed frames: a uint32 big endian length, then that many bytes.
//!
//! The length is checked against the caller's limit before any allocation,
//! so a forged `0xFFFFFFFF` prefix (or an HTTP client: `"GET "` reads as
//! 1.2 GB) costs nothing. Do not add buffering here; callers wrap the stream
//! in `BufReader` / `BufWriter` as they need.

use std::io::{self, Read, Write};

/// Writes one frame. Fails when `payload` is longer than `u32::MAX`.
pub(crate) fn write_frame(writer: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("link frame of {} bytes exceeds the u32 length prefix", payload.len()),
        )
    })?;
    writer.write_all(&len.to_be_bytes())?;
    writer.write_all(payload)
}

/// Reads one frame of at most `limit` bytes.
///
/// Returns `Ok(None)` when the stream ends cleanly before a new frame starts.
/// An end inside a frame is `UnexpectedEof`; a length above `limit` is
/// `InvalidData` and nothing is allocated for it.
pub(crate) fn read_frame(reader: &mut impl Read, limit: usize) -> io::Result<Option<Vec<u8>>> {
    let mut prefix = [0u8; 4];
    let mut got = 0;
    while got < prefix.len() {
        match reader.read(&mut prefix[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("link stream ended inside a frame length ({got} of 4 bytes)"),
                ));
            },
            Ok(n) => got += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {},
            Err(error) => return Err(error),
        }
    }
    let len = u32::from_be_bytes(prefix) as usize;
    if len > limit {
        let hint = if &prefix == b"GET " || &prefix == b"POST" || &prefix == b"HTTP" {
            " (the peer speaks HTTP, not Ceteris Link; check the port)"
        } else {
            " (the peer is not Ceteris Link, or the stream is corrupt)"
        };
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("link frame length {len} exceeds the limit {limit}{hint}"),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("link stream ended inside a frame of {len} bytes"),
            )
        } else {
            error
        }
    })?;
    Ok(Some(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_frames_back_to_back() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"one").unwrap();
        write_frame(&mut wire, b"").unwrap();
        write_frame(&mut wire, &[7u8; 300]).unwrap();
        let mut reader = &wire[..];
        assert_eq!(read_frame(&mut reader, 1024).unwrap().unwrap(), b"one");
        assert_eq!(read_frame(&mut reader, 1024).unwrap().unwrap(), b"");
        assert_eq!(read_frame(&mut reader, 1024).unwrap().unwrap(), vec![7u8; 300]);
        assert!(read_frame(&mut reader, 1024).unwrap().is_none());
    }

    #[test]
    fn rejects_an_oversized_length_before_allocating() {
        let wire = [0xff, 0xff, 0xff, 0xff];
        let error = read_frame(&mut &wire[..], 4096).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("4294967295"));
    }

    #[test]
    fn names_an_http_peer() {
        let error = read_frame(&mut &b"GET / HTTP/1.1\r\n"[..], 4096).unwrap_err();
        assert!(error.to_string().contains("HTTP"), "{error}");
    }

    #[test]
    fn a_frame_cut_short_is_an_unexpected_eof() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"abcdef").unwrap();
        wire.truncate(7);
        let error = read_frame(&mut &wire[..], 64).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        let error = read_frame(&mut &wire[..2], 64).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn the_limit_is_inclusive() {
        let mut wire = Vec::new();
        write_frame(&mut wire, &[1u8; 16]).unwrap();
        assert!(read_frame(&mut &wire[..], 16).unwrap().is_some());
        assert!(read_frame(&mut &wire[..], 15).is_err());
    }
}
