use bytes::{Buf, BufMut, Bytes, BytesMut};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProtoError {
    #[error("frame too large: {0}")]
    FrameTooLarge(usize),
    #[error("unexpected eof")]
    Eof,
    #[error("invalid utf8")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("invalid data: {0}")]
    Invalid(&'static str),
}

pub const MAX_FRAME: usize = 8 * 1024 * 1024; //8Mib

#[inline]
pub fn get_u16(b: &mut &[u8]) -> Result<u16, ProtoError> {
    if b.remaining() < 2 {
        return Err(ProtoError::Eof);
    }
    Ok(b.get_u16())
}

#[inline]
pub fn get_u32(b: &mut &[u8]) -> Result<u32, ProtoError> {
    if b.remaining() < 4 {
        return Err(ProtoError::Eof);
    }
    Ok(b.get_u32())
}

#[inline]
pub fn get_u64(b: &mut &[u8]) -> Result<u64, ProtoError> {
    if b.remaining() < 8 {
        return Err(ProtoError::Eof);
    }
    Ok(b.get_u64())
}

#[inline]
pub fn get_slice<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8], ProtoError> {
    if b.remaining() < n {
        return Err(ProtoError::Eof);
    }
    let (head, tail) = b.split_at(n); // head -> returned slice, tail -> remaining buffer
    *b = tail;
    Ok(head)
}

#[inline]
pub fn get_lp_bytes_u16<'a>(b: &mut &'a [u8]) -> Result<&'a [u8], ProtoError> {
    let len = get_u16(b)? as usize;
    get_slice(b, len)
}

#[inline]
pub fn get_lp_str_u16<'a>(b: &mut &'a [u8]) -> Result<&'a str, ProtoError> {
    let raw = get_lp_bytes_u16(b)?;
    Ok(std::str::from_utf8(raw)?)
}

#[inline]
pub fn get_lp_byte_u32<'a>(b: &mut &'a [u8]) -> Result<&'a [u8], ProtoError> {
    let len = get_u32(b)? as usize;
    get_slice(b, len)
}

#[inline]
pub fn encode_frame(msg_type: u8, payload: &[u8]) -> Result<Bytes, ProtoError> {
    let len = 1usize + payload.len();
    if len > MAX_FRAME {
        return Err(ProtoError::FrameTooLarge(len));
    }

    let mut out = BytesMut::with_capacity(4 + len);
    out.put_u32(len as u32);
    out.put_u8(msg_type);
    out.extend_from_slice(payload);
    Ok(out.freeze())
}

#[inline]
pub fn decode_frame_body<'a>(mut body: &'a [u8]) -> Result<(u8, &'a [u8]), ProtoError> {
    if body.remaining() < 1 {
        return Err(ProtoError::Eof);
    }
    let msg_type = body.get_u8();
    Ok((msg_type, body))
}

// Typed Payloads

pub mod msg {
    use super::*;

    pub const SUBSCRIBE: u8 = 0x02;
    pub const SUBSRIBE_OK: u8 = 0x82;
    pub const RECORD: u8 = 0x10;

    #[derive(Debug, Clone, Copy)]
    pub struct Subscribe<'a> {
        pub topic: &'a str,
        pub partition: u16,
        pub from_offset: u64,
    }

    impl<'a> Subscribe<'a> {
        /// Payload layout: u16 topic_len | topic bytes | u16 partition | u64 from_offset
        pub fn parse(mut p: &'a [u8]) -> Result<Self, ProtoError> {
            let topic = get_lp_str_u16(&mut p)?;
            let partition = get_u16(&mut p)?;
            let from_offset = get_u64(&mut p)?;

            if !p.is_empty() {
                return Err(ProtoError::Invalid("trailing bytes"));
            }
            Ok(Self {
                topic,
                partition,
                from_offset,
            })
        }
    }

    #[derive(Debug, Clone, Copy)]
    pub struct SubscribeOk {
        pub sub_id: u64,
    }

    impl SubscribeOk {
        pub fn parse(mut p: &[u8]) -> Result<Self, ProtoError> {
            let sub_id = get_u64(&mut p)?;
            Ok(Self { sub_id })
        }
    }

    #[derive(Debug, Clone, Copy)]
    pub struct Record<'a> {
        pub sub_id: u64,
        pub offset: u64,
        pub ts_ms: u64,
        pub key: &'a [u8],
        pub val: &'a [u8],
    }

    impl<'a> Record<'a> {
        // Payload Layout: u64 sub_id | u64 offset | u64 ts_ms | u16 key_len | key | u32 val_len | val
        pub fn parse(mut p: &'a [u8]) -> Result<Self, ProtoError> {
            let sub_id = get_u64(&mut p)?;
            let offset = get_u64(&mut p)?;
            let ts_ms = get_u64(&mut p)?;
            let key = get_lp_bytes_u16(&mut p)?;
            let val = get_lp_byte_u32(&mut p)?;

            Ok(Self {
                sub_id,
                offset,
                ts_ms,
                key,
                val,
            })
        }
    }

    // Payload builders (Encoding)
    #[inline]
    pub fn build_subscribe(topic: &str, partition: u16, from_offset: u64) -> Bytes {
        let t = topic.as_bytes();
        let mut b = BytesMut::with_capacity(2 + t.len() + 2 + 8);
        b.put_u16(t.len() as u16);
        b.extend_from_slice(t);
        b.put_u16(partition);
        b.put_u64(from_offset);
        b.freeze()
    }

    #[inline]
    pub fn build_subscribe_ok(sub_id: u64) -> Bytes {
        let mut b = BytesMut::with_capacity(8);
        b.put_u64(sub_id);
        b.freeze()
    }

    #[inline]
    pub fn build_record(sub_id: u64, offset: u64, ts_ms: u64, key: &[u8], val: &[u8]) -> Bytes {
        let mut b = BytesMut::with_capacity(8 + 8 + 8 + 2 + key.len() + 4 + val.len());
        b.put_u64(sub_id);
        b.put_u64(offset);
        b.put_u64(ts_ms);

        b.put_u16(key.len() as u16);
        b.extend_from_slice(key);

        b.put_u32(val.len() as u32);
        b.extend_from_slice(val);

        b.freeze()
    }
}
