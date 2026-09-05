//! Small, bounded, little-endian snapshot codec. No platform-sized values on disk.
use std::collections::{BTreeMap, BTreeSet};
use crate::{Error, Result};

pub const MAX_SAVE_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_COLLECTION: usize = 1_048_576;

pub struct Reader<'a> { bytes: &'a [u8], offset: usize }
impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > MAX_SAVE_BYTES { return Err(Error::invalid("snapshot exceeds 256 MiB")); }
        Ok(Self { bytes, offset: 0 })
    }
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self.offset.checked_add(count).ok_or_else(|| Error::invalid("length overflow"))?;
        let value = self.bytes.get(self.offset..end).ok_or_else(|| Error::invalid("truncated snapshot"))?;
        self.offset = end;
        Ok(value)
    }
    pub fn remaining(&self) -> usize { self.bytes.len() - self.offset }
    pub fn finish(self) -> Result<()> {
        if self.remaining() == 0 { Ok(()) } else { Err(Error::invalid("trailing snapshot data")) }
    }
}

pub trait Binary: Sized {
    fn encode(&self, out: &mut Vec<u8>);
    fn decode(input: &mut Reader<'_>) -> Result<Self>;
}
macro_rules! number {
    ($($t:ty),*) => { $(impl Binary for $t {
        fn encode(&self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()); }
        fn decode(input: &mut Reader<'_>) -> Result<Self> {
            let mut bytes = [0; std::mem::size_of::<$t>()];
            bytes.copy_from_slice(input.take(std::mem::size_of::<$t>())?);
            Ok(<$t>::from_le_bytes(bytes))
        }
    })* };
}
number!(u8, u16, u32, u64, i8, i16, i32, i64, i128, u128);
impl Binary for bool {
    fn encode(&self, out: &mut Vec<u8>) { u8::from(*self).encode(out); }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        match u8::decode(r)? { 0 => Ok(false), 1 => Ok(true), _ => Err(Error::invalid("invalid boolean")) }
    }
}
impl Binary for usize {
    fn encode(&self, out: &mut Vec<u8>) { (*self as u64).encode(out); }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        usize::try_from(u64::decode(r)?).map_err(|_| Error::invalid("index does not fit target"))
    }
}
impl Binary for String {
    fn encode(&self, out: &mut Vec<u8>) { self.as_bytes().len().encode(out); out.extend_from_slice(self.as_bytes()); }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = usize::decode(r)?;
        if n > MAX_COLLECTION { return Err(Error::invalid("string too large")); }
        String::from_utf8(r.take(n)?.to_vec()).map_err(|_| Error::invalid("invalid UTF-8"))
    }
}
impl<T: Binary> Binary for Vec<T> {
    fn encode(&self, out: &mut Vec<u8>) { self.len().encode(out); for v in self { v.encode(out); } }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = usize::decode(r)?;
        if n > MAX_COLLECTION || n > r.remaining() { return Err(Error::invalid("collection length exceeds budget")); }
        let mut result = Vec::with_capacity(n.min(1024));
        for _ in 0..n { result.push(T::decode(r)?); }
        Ok(result)
    }
}
impl<T: Binary> Binary for Option<T> {
    fn encode(&self, out: &mut Vec<u8>) { self.is_some().encode(out); if let Some(v) = self { v.encode(out); } }
    fn decode(r: &mut Reader<'_>) -> Result<Self> { if bool::decode(r)? { Ok(Some(T::decode(r)?)) } else { Ok(None) } }
}
impl<A: Binary, B: Binary> Binary for (A, B) {
    fn encode(&self, out: &mut Vec<u8>) { self.0.encode(out); self.1.encode(out); }
    fn decode(r: &mut Reader<'_>) -> Result<Self> { Ok((A::decode(r)?, B::decode(r)?)) }
}
impl<K: Binary + Ord, V: Binary> Binary for BTreeMap<K, V> {
    fn encode(&self, out: &mut Vec<u8>) { self.len().encode(out); for (k, v) in self { k.encode(out); v.encode(out); } }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = usize::decode(r)?;
        if n > MAX_COLLECTION || n > r.remaining() { return Err(Error::invalid("map length exceeds budget")); }
        let mut result = Self::new();
        for _ in 0..n {
            if result.insert(K::decode(r)?, V::decode(r)?).is_some() { return Err(Error::invalid("duplicate map key")); }
        }
        Ok(result)
    }
}
impl<T: Binary + Ord> Binary for BTreeSet<T> {
    fn encode(&self, out: &mut Vec<u8>) { self.len().encode(out); for v in self { v.encode(out); } }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let values = Vec::<T>::decode(r)?;
        let n = values.len(); let result: Self = values.into_iter().collect();
        if result.len() != n { return Err(Error::invalid("duplicate set member")); }
        Ok(result)
    }
}

#[macro_export]
macro_rules! binary_struct {
    ($ty:ty { $($field:ident),* $(,)? }) => {
        impl $crate::codec::Binary for $ty {
            fn encode(&self, out: &mut Vec<u8>) { $( $crate::codec::Binary::encode(&self.$field, out); )* }
            fn decode(r: &mut $crate::codec::Reader<'_>) -> $crate::Result<Self> {
                Ok(Self { $($field: $crate::codec::Binary::decode(r)?),* })
            }
        }
    };
}
#[macro_export]
macro_rules! binary_enum {
    ($ty:ty { $($variant:ident = $tag:literal),* $(,)? }) => {
        impl $crate::codec::Binary for $ty {
            fn encode(&self, out: &mut Vec<u8>) {
                let tag: u8 = match self { $(Self::$variant => $tag),* };
                $crate::codec::Binary::encode(&tag, out);
            }
            fn decode(r: &mut $crate::codec::Reader<'_>) -> $crate::Result<Self> {
                match <u8 as $crate::codec::Binary>::decode(r)? {
                    $($tag => Ok(Self::$variant),)*
                    _ => Err($crate::Error::invalid("unknown enum tag")),
                }
            }
        }
    };
}
