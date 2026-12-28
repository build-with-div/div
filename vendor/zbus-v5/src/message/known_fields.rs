//! The header fields that zbus knows, among all those of a message.
//!
//! This file is not part of zbus 5.13.0. It backports the skipping of header fields with unknown
//! codes from zbus 6.9.0 (`src/message/parser/fields.rs`), without the parser that it is part of.

use zvariant::{
    Endian, Signature,
    serialized::{Data, Format},
};

use super::{
    FieldCode,
    header::{MIN_MESSAGE_SIZE, PRIMARY_HEADER_SIZE},
};
use crate::{Error, Result};

/// The bytes of each header field of `message`, which starts with its primary header, except for
/// the fields with unknown codes. The D-Bus specification asks for those to be ignored.
///
/// The value of an unknown field is only skipped, not decoded: a handle in it may be of a file
/// descriptor that the message doesn't have, for example.
pub(crate) fn known_fields<'b, 'f>(message: &Data<'b, 'f>) -> Result<Vec<Data<'b, 'f>>> {
    let mut input = Input {
        bytes: message,
        pos: PRIMARY_HEADER_SIZE,
        endian: message.context().endian(),
    };
    let len = input.len()?;
    input.take(len)?;
    input.bytes = &input.bytes[..input.pos];
    input.pos = MIN_MESSAGE_SIZE;

    let mut fields = vec![];
    while input.pos < input.bytes.len() {
        input.padding(8)?;
        let start = input.pos;
        let code = input.take(1)?[0];
        // The variant is in the array of the fields, and in the structure of its field.
        input.skip_variant(2)?;
        if code <= FieldCode::UnixFDs as u8 {
            fields.push(message.slice(start..input.pos));
        }
    }

    Ok(fields)
}

/// How many containers a value can be in, at most.
const MAX_DEPTH: u8 = 64;

/// The bytes of a message, from its start, of which those before `pos` are read.
struct Input<'m> {
    bytes: &'m [u8],
    pos: usize,
    endian: Endian,
}

impl<'m> Input<'m> {
    /// The next `len` bytes.
    fn take(&mut self, len: usize) -> Result<&'m [u8]> {
        let bytes = self.bytes[self.pos..]
            .get(..len)
            .ok_or(Error::InvalidField)?;
        self.pos += len;

        Ok(bytes)
    }

    /// The length of a string or of an array.
    fn len(&mut self) -> Result<usize> {
        let bytes = self.take(4)?;

        Ok(self.endian.read_u32(bytes) as usize)
    }

    /// The padding up to the next multiple of `alignment` from the start of the message, all of
    /// whose bytes must be 0.
    fn padding(&mut self, alignment: usize) -> Result<()> {
        let len = self.pos.next_multiple_of(alignment) - self.pos;
        match self.take(len)?.iter().all(|byte| *byte == 0) {
            true => Ok(()),
            false => Err(Error::InvalidField),
        }
    }

    /// Skip a variant in `depth` containers: the signature of its value, then the value.
    fn skip_variant(&mut self, depth: u8) -> Result<()> {
        let len = self.take(1)?[0];
        let signature = self.take(len.into())?;
        // An empty signature is of no type. Where zvariant is built for GVariant as well, a
        // signature can have the maybe type, which has no alignment in D-Bus.
        if self.take(1)? != [0] || len == 0 || signature.contains(&b'm') {
            return Err(Error::InvalidField);
        }
        let signature = Signature::try_from(signature).map_err(|_| Error::InvalidField)?;

        self.skip_value(&signature, depth + 1)
    }

    /// Skip a value of the type of `signature`, in `depth` containers, reading no more of it than
    /// its padding and what tells where it ends.
    fn skip_value(&mut self, signature: &Signature, depth: u8) -> Result<()> {
        // A value can be in no more containers, which also keeps the recursion bounded.
        if depth > MAX_DEPTH {
            return Err(Error::InvalidField);
        }
        let alignment = signature.alignment(Format::DBus);
        self.padding(alignment)?;

        match signature {
            // The length of a string, or of a signature, doesn't count the 0 that ends it.
            Signature::Str | Signature::ObjectPath => {
                let len = self.len()?;
                self.take(len)?;
                self.take(1)?;
            }
            Signature::Signature => {
                let len = self.take(1)?[0];
                self.take(len.into())?;
                self.take(1)?;
            }
            Signature::Variant => self.skip_variant(depth)?,
            // The length of an array doesn't count the padding before its first element.
            Signature::Array(element) => {
                let len = self.len()?;
                self.padding(element.alignment(Format::DBus))?;
                self.take(len)?;
            }
            Signature::Dict { .. } => {
                let len = self.len()?;
                self.padding(8)?;
                self.take(len)?;
            }
            Signature::Structure(fields) => {
                for field in fields.iter() {
                    self.skip_value(field, depth + 1)?;
                }
            }
            // The values of any other type are of a fixed size, which is their alignment.
            _ => {
                self.take(alignment)?;
            }
        }

        Ok(())
    }
}
