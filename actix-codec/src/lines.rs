use std::{cmp, io};

use bytes::{Buf, BufMut, BytesMut};
use memchr::memchr;

use super::{Decoder, Encoder};

/// Decodes UTF-8 lines and encodes strings with a trailing LF (`\n`).
///
/// Decoding removes the LF (`\n`) or CRLF (`\r\n`) delimiter. At EOF, [`Decoder::decode_eof()`]
/// also returns a final unterminated line. It leaves a trailing `\r` in the buffer. If only
/// `\r` remains, it returns `None`.
///
/// After [`Decoder::decode()`] returns `Ok(None)`, append new bytes to the buffer and keep the
/// existing bytes unchanged. The decoder resumes its search at the previous buffer length.
/// Replacing the buffer can cause it to skip a delimiter.
///
/// If a line exceeds the length limit, the decoder leaves the buffer unchanged. After you
/// discard the overlong line, the next decode starts at the beginning of the buffer.
///
/// Copying or cloning the codec also copies the search position. Start a new stream with a
/// fresh codec. Use `LinesCodec::new_with_max_length(codec.max_length())` to keep the same limit.
///
/// # Security
///
/// When used with untrusted input, it is recommended to set a maximum line length with
/// [`LinesCodec::new_with_max_length()`]. Without a length limit, the internal read buffer can grow
/// without bound if a peer sends an unbounded amount of data without a `\n`, potentially leading
/// to memory exhaustion (DoS).
#[derive(Debug, Copy, Clone)]
#[non_exhaustive]
pub struct LinesCodec {
    max_length: usize,
    // Next byte index to examine for `\n` after an incomplete decode.
    next_index: usize,
}

impl LinesCodec {
    /// Creates a new `LinesCodec` with no limit on the length of decoded lines.
    ///
    /// Consider using [`LinesCodec::new_with_max_length()`] when working with untrusted input.
    pub const fn new() -> Self {
        Self {
            max_length: usize::MAX,
            next_index: 0,
        }
    }

    /// Creates a new `LinesCodec` with a maximum length for decoded lines, in bytes.
    ///
    /// The limit excludes the LF or CRLF delimiter. It does not apply to encoding.
    /// The decoder searches at most `max_length` bytes plus two bytes for the delimiter.
    ///
    /// Using a length limit is recommended when working with untrusted input to avoid unbounded
    /// buffering.
    pub const fn new_with_max_length(max_length: usize) -> Self {
        Self {
            max_length,
            next_index: 0,
        }
    }

    /// Returns the maximum length of a decoded line in bytes, excluding the delimiter.
    ///
    /// This limit does not apply to encoding.
    pub const fn max_length(&self) -> usize {
        self.max_length
    }
}

impl Default for LinesCodec {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: AsRef<str>> Encoder<T> for LinesCodec {
    type Error = io::Error;

    #[inline]
    fn encode(&mut self, item: T, dst: &mut BytesMut) -> Result<(), Self::Error> {
        let item = item.as_ref();
        dst.reserve(item.len() + 1);
        dst.put_slice(item.as_bytes());
        dst.put_u8(b'\n');
        Ok(())
    }
}

impl Decoder for LinesCodec {
    type Item = String;
    type Error = io::Error;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        self.decode_line::<false>(src)
    }

    fn decode_eof(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        self.decode_line::<true>(src)
    }
}

impl LinesCodec {
    fn decode_line<const EOF: bool>(&mut self, src: &mut BytesMut) -> io::Result<Option<String>> {
        // A line at the limit can still end with CRLF.
        let end = cmp::min(src.len(), self.max_length.saturating_add(2));

        // Framed appends bytes after an incomplete decode. Rescan if the buffer did not
        // grow. We cannot distinguish a longer replacement from appended bytes.
        let start = if self.next_index < end {
            self.next_index
        } else {
            0
        };

        let newline = memchr(b'\n', &src[start..end]).map(|n| start + n);
        let bytes = &src[..newline.unwrap_or(end)];

        // A trailing CR can be the first byte of a CRLF split across reads.
        let line = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        if line.len() > self.max_length {
            self.next_index = 0;

            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "max line length exceeded",
            ));
        }

        let consumed = match newline {
            Some(index) => index + 1,
            None if !EOF => {
                self.next_index = src.len();
                return Ok(None);
            }
            // Leave a trailing CR in the buffer at EOF.
            None => line.len(),
        };

        self.next_index = 0;
        if consumed == 0 {
            return Ok(None);
        }

        let line = line.to_vec();
        src.advance(consumed);

        String::from_utf8(line)
            .map(Some)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_decoder() {
        let mut codec = LinesCodec::default();
        let mut buf = BytesMut::from("\nline 1\nline 2\r\nline 3\n\r\n\r");

        assert_eq!("", codec.decode(&mut buf).unwrap().unwrap());
        assert_eq!("line 1", codec.decode(&mut buf).unwrap().unwrap());
        assert_eq!("line 2", codec.decode(&mut buf).unwrap().unwrap());
        assert_eq!("line 3", codec.decode(&mut buf).unwrap().unwrap());
        assert_eq!("", codec.decode(&mut buf).unwrap().unwrap());
        assert!(codec.decode(&mut buf).unwrap().is_none());
        assert!(codec.decode_eof(&mut buf).unwrap().is_none());

        buf.put_slice(b"k");
        assert!(codec.decode(&mut buf).unwrap().is_none());
        assert_eq!("\rk", codec.decode_eof(&mut buf).unwrap().unwrap());

        assert!(codec.decode(&mut buf).unwrap().is_none());
        assert!(codec.decode_eof(&mut buf).unwrap().is_none());
    }

    #[test]
    fn lines_encoder() {
        let mut codec = LinesCodec::default();

        let mut buf = BytesMut::new();

        codec.encode("", &mut buf).unwrap();
        assert_eq!(&buf[..], b"\n");

        codec.encode("test", &mut buf).unwrap();
        assert_eq!(&buf[..], b"\ntest\n");

        codec.encode("a\nb", &mut buf).unwrap();
        assert_eq!(&buf[..], b"\ntest\na\nb\n");
    }

    #[test]
    fn lines_encoder_no_overflow() {
        let mut codec = LinesCodec::default();

        macro_rules! assert_encodes_without_overflow {
            ($input:literal) => {{
                let mut buf = BytesMut::new();
                codec.encode($input, &mut buf).unwrap();

                assert_eq!(buf, concat!($input, "\n").as_bytes());
            }};
        }

        assert_encodes_without_overflow!("1234567");
        assert_encodes_without_overflow!("12345678");
        assert_encodes_without_overflow!("123456789111213");
        assert_encodes_without_overflow!("1234567891112131");
    }

    #[test]
    fn lines_decoder_errors_on_overlong_line_without_delimiter() {
        let mut codec = LinesCodec::new_with_max_length(4);
        let mut buf = BytesMut::from(&b"aaaaa"[..]);

        let err = codec.decode(&mut buf).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn lines_decoder_resumes_from_previous_search() {
        let mut codec = LinesCodec::default();
        let mut buf = BytesMut::from(&b"partial"[..]);

        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.put_slice(b" line\n");
        assert_eq!("partial line", codec.decode(&mut buf).unwrap().unwrap());
        assert!(codec.decode(&mut buf).unwrap().is_none());
    }

    #[test]
    fn lines_decoder_resumes_across_multiple_partial_chunks() {
        let mut codec = LinesCodec::default();
        let mut buf = BytesMut::new();

        buf.put_slice(b"partial");
        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.put_slice(b" line");
        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.put_slice(b" across chunks");
        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.put_slice(b"\n");
        assert_eq!(
            "partial line across chunks",
            codec.decode(&mut buf).unwrap().unwrap()
        );
    }

    #[test]
    fn lines_decoder_resumes_with_max_length() {
        let mut codec = LinesCodec::new_with_max_length(18);
        let mut buf = BytesMut::new();

        buf.put_slice(b"partial");
        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.put_slice(b" line");
        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.put_slice(b" ok\n");
        assert_eq!("partial line ok", codec.decode(&mut buf).unwrap().unwrap());
    }

    #[test]
    fn lines_decoder_errors_on_overlong_partial_line() {
        for (prefix, suffix) in [("aa", "aaa"), ("test\r", "x"), ("test\r", "\r\n")] {
            let mut codec = LinesCodec::new_with_max_length(4);
            let mut buf = BytesMut::from(prefix);

            assert!(codec.decode(&mut buf).unwrap().is_none());

            buf.extend_from_slice(suffix.as_bytes());
            let err = codec.decode(&mut buf).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert_eq!(buf, format!("{prefix}{suffix}"));
        }
    }

    #[test]
    fn lines_decoder_resets_search_after_length_error() {
        let mut codec = LinesCodec::new_with_max_length(4);
        let mut buf = BytesMut::from("abc");

        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.extend_from_slice(b"defg");
        let err = codec.decode(&mut buf).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        buf.clear();
        buf.extend_from_slice(b"a\nb\n");

        assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some("a"));
        assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some("b"));
    }

    #[test]
    fn lines_decoder_resets_search_after_decode_eof() {
        let mut codec = LinesCodec::default();
        let mut buf = BytesMut::from(&b"partial"[..]);

        assert!(codec.decode(&mut buf).unwrap().is_none());
        assert_eq!("partial", codec.decode_eof(&mut buf).unwrap().unwrap());

        buf.put_slice(b"next\n");
        assert_eq!("next", codec.decode(&mut buf).unwrap().unwrap());
    }

    #[test]
    fn lines_max_length_matches_configuration() {
        assert_eq!(LinesCodec::new().max_length(), usize::MAX);
        assert_eq!(LinesCodec::default().max_length(), usize::MAX);
        assert_eq!(LinesCodec::new_with_max_length(4).max_length(), 4);
    }

    #[test]
    fn lines_accept_exact_byte_limit_with_lf_or_crlf() {
        for input in ["éé\n", "éé\r\n"] {
            let mut codec = LinesCodec::new_with_max_length(4);
            let mut buf = BytesMut::from(input);

            assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some("éé"));
            assert!(buf.is_empty());
        }
    }

    #[test]
    fn lines_accept_crlf_split_at_limit() {
        let mut codec = LinesCodec::new_with_max_length(4);
        let mut buf = BytesMut::from("test\r");

        assert!(codec.decode(&mut buf).unwrap().is_none());

        buf.extend_from_slice(b"\nnext\n");

        assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some("test"));
        assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some("next"));
    }

    #[test]
    fn lines_search_limit_saturates() {
        for limit in [usize::MAX - 1, usize::MAX] {
            let mut codec = LinesCodec::new_with_max_length(limit);
            let mut buf = BytesMut::from("test\r\n");

            assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some("test"));
            assert!(buf.is_empty());
        }
    }

    #[test]
    fn lines_reject_overlong_input_at_eof_without_consuming_it() {
        for input in ["abcde\r\nnext\n", "abcdefg"] {
            let mut codec = LinesCodec::new_with_max_length(4);
            let mut buf = BytesMut::from(input);

            let err = codec.decode_eof(&mut buf).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert_eq!(buf, input);
        }
    }

    #[test]
    fn lines_reject_overlong_delimited_input_without_consuming_it() {
        for input in ["abcde\n", "abcde\r\n", "ééé\n"] {
            let mut codec = LinesCodec::new_with_max_length(4);
            let mut buf = BytesMut::from(input);

            assert_eq!(
                codec.decode(&mut buf).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            assert_eq!(buf, input);
        }
    }

    #[test]
    fn lines_zero_limit_accepts_only_empty_lines() {
        for input in ["\n", "\r\n"] {
            let mut codec = LinesCodec::new_with_max_length(0);
            let mut buf = BytesMut::from(input);

            assert_eq!(codec.decode(&mut buf).unwrap().as_deref(), Some(""));
            assert!(buf.is_empty());
        }

        for input in ["a", "a\n", "a\r\n"] {
            let mut codec = LinesCodec::new_with_max_length(0);

            assert_eq!(
                codec.decode(&mut BytesMut::from(input)).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn lines_decode_eof_returns_delimited_and_unterminated_frames() {
        let mut codec = LinesCodec::new_with_max_length(5);
        let mut buf = BytesMut::from("first\nlast\r");

        assert_eq!(
            codec.decode_eof(&mut buf).unwrap().as_deref(),
            Some("first")
        );
        assert!(codec.decode(&mut buf).unwrap().is_none());
        assert_eq!(codec.decode_eof(&mut buf).unwrap().as_deref(), Some("last"));
        assert_eq!(buf, "\r");
        assert!(codec.decode_eof(&mut buf).unwrap().is_none());
        assert_eq!(buf, "\r");
    }

    #[test]
    fn lines_reject_invalid_utf8_with_and_without_delimiter() {
        for (suffix, remaining) in [
            ("\nnext\n", "next\n"),
            ("\r\nnext\n", "next\n"),
            ("", ""),
            ("\r", "\r"),
        ] {
            let mut codec = LinesCodec::new_with_max_length(1);
            let mut buf = BytesMut::from(&b"\xff"[..]);

            assert!(codec.decode(&mut buf).unwrap().is_none());
            buf.extend_from_slice(suffix.as_bytes());

            assert_eq!(
                codec.decode_eof(&mut buf).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            assert_eq!(buf, remaining);
        }
    }

    #[test]
    fn lines_rescan_a_shorter_replacement_buffer() {
        let mut codec = LinesCodec::new();

        assert!(codec
            .decode(&mut BytesMut::from("partial"))
            .unwrap()
            .is_none());

        assert_eq!(
            codec
                .decode(&mut BytesMut::from("ok\n"))
                .unwrap()
                .as_deref(),
            Some("ok")
        );
    }
}
