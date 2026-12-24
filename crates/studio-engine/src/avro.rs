//! Avro object container files with one flat record type, compressed with Snappy
//! or not at all, which is how Cornera's loggers record. Columns are what everything else needs,
//! so rows never exist.

use crate::{Error, Result};
use serde::Deserialize;

/// The rows of one stream, or of a part of it.
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub name: String,
    /// When it began, as Unix time in seconds, if the recording tells.
    pub created: Option<f64>,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    /// If the recording tells.
    pub unit: Option<String>,
    pub values: Vec<f64>,
}

impl Table {
    pub fn rows(&self) -> usize {
        self.columns.first().map_or(0, |it| it.values.len())
    }

    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|it| it.name == name)
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Int,
    Long,
    Float,
    Double,
    Boolean,
}

#[derive(Deserialize)]
struct Schema {
    name: String,
    timestamp: Option<f64>,
    fields: Vec<Field>,
}

#[derive(Deserialize)]
struct Field {
    name: String,
    #[serde(rename = "type")]
    kind: Kind,
    unit: Option<String>,
}

const MAGIC: &[u8] = b"Obj\x01";
const MARKER: usize = 16;
const CHECKSUM: usize = 4;

struct Reader<'a> {
    rest: &'a [u8],
}

/// The file ends in the middle of something, as after a power cut.
struct CutOff;

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], CutOff> {
        let (taken, rest) = self.rest.split_at_checked(count).ok_or(CutOff)?;
        self.rest = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], CutOff> {
        let (taken, rest) = self.rest.split_first_chunk().ok_or(CutOff)?;
        self.rest = rest;
        Ok(*taken)
    }

    fn integer(&mut self) -> Result<i64, CutOff> {
        let mut result = 0_u64;
        for shift in (0..64).step_by(7) {
            let [byte] = self.array()?;
            result |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok((result >> 1).cast_signed() ^ -(result & 1).cast_signed());
            }
        }
        Err(CutOff)
    }

    fn block(&mut self) -> Result<&'a [u8], CutOff> {
        let length = usize::try_from(self.integer()?).map_err(|_| CutOff)?;
        self.take(length)
    }

    #[allow(clippy::cast_precision_loss)] // Times and counts are far below 2^53.
    fn value(&mut self, kind: Kind) -> Result<f64, CutOff> {
        Ok(match kind {
            Kind::Int | Kind::Long => self.integer()? as f64,
            Kind::Float => f32::from_le_bytes(self.array()?).into(),
            Kind::Double => f64::from_le_bytes(self.array()?),
            Kind::Boolean => self.array::<1>()?[0].into(),
        })
    }
}

/// Reads a file up to where it is cut off or damaged, if it is.
pub fn read(bytes: &[u8]) -> Result<Table> {
    let mut reader = Reader { rest: bytes };
    let (schema, snappy) = header(&mut reader)?;
    let mut table = Table {
        name: schema.name,
        created: schema.timestamp,
        columns: schema
            .fields
            .iter()
            .map(|field| Column {
                name: field.name.clone(),
                unit: field.unit.clone(),
                values: Vec::new(),
            })
            .collect(),
    };
    let kinds: Vec<Kind> = schema.fields.iter().map(|it| it.kind).collect();
    let mut decoder = snap::raw::Decoder::new();
    let mut plain = Vec::new();
    while !reader.rest.is_empty() {
        let Some((count, data)) = next_block(&mut reader) else {
            break;
        };
        let data = if snappy {
            let Some(data) = unpack(&mut decoder, data, &mut plain) else {
                break;
            };
            data
        } else {
            data
        };
        if rows(
            &mut Reader { rest: data },
            count,
            &kinds,
            &mut table.columns,
        )
        .is_err()
        {
            break;
        }
    }
    let whole = table.columns.iter().map(|it| it.values.len()).min();
    for column in &mut table.columns {
        column.values.truncate(whole.unwrap_or(0));
    }
    Ok(table)
}

fn header(reader: &mut Reader) -> Result<(Schema, bool)> {
    let damaged = |_| Error::NotARecording;
    if reader.take(MAGIC.len()).map_err(damaged)? != MAGIC {
        return Err(Error::NotARecording);
    }
    let mut schema = None;
    let mut codec: &[u8] = b"null";
    loop {
        let mut count = reader.integer().map_err(damaged)?;
        if count == 0 {
            break;
        }
        if count < 0 {
            reader.integer().map_err(damaged)?; // The size of the block.
            count = -count;
        }
        for _ in 0..count {
            let key = reader.block().map_err(damaged)?;
            let value = reader.block().map_err(damaged)?;
            match key {
                b"avro.schema" => schema = serde_json::from_slice(value).ok(),
                b"avro.codec" => codec = value,
                _ => {}
            }
        }
    }
    reader.take(MARKER).map_err(damaged)?;
    let snappy = match codec {
        b"snappy" => true,
        b"null" | b"" => false,
        _ => return Err(Error::NotARecording),
    };
    Ok((schema.ok_or(Error::NotARecording)?, snappy))
}

fn next_block<'a>(reader: &mut Reader<'a>) -> Option<(i64, &'a [u8])> {
    let count = reader.integer().ok()?;
    let data = reader.block().ok()?;
    reader.take(MARKER).ok()?;
    Some((count, data))
}

fn unpack<'a>(
    decoder: &mut snap::raw::Decoder,
    data: &[u8],
    plain: &'a mut Vec<u8>,
) -> Option<&'a [u8]> {
    let (packed, checksum) = data.split_at_checked(data.len().checked_sub(CHECKSUM)?)?;
    let size = snap::raw::decompress_len(packed).ok()?;
    plain.resize(size, 0);
    decoder.decompress(packed, plain).ok()?;
    (crc32fast::hash(plain).to_be_bytes() == checksum).then_some(plain)
}

fn rows(
    reader: &mut Reader,
    count: i64,
    kinds: &[Kind],
    columns: &mut [Column],
) -> Result<(), CutOff> {
    for _ in 0..count {
        for (kind, column) in kinds.iter().zip(columns.iter_mut()) {
            column.values.push(reader.value(*kind)?);
        }
    }
    Ok(())
}

/// Writes a table as a logger would, with a sync marker made of zeros.
pub fn write(table: &Table) -> Vec<u8> {
    const ROWS: usize = 1000;
    let field = |it: &Column| {
        let whole = it.values.iter().all(|it| it.fract() == 0.0);
        let kind = if whole { "long" } else { "double" };
        serde_json::json!({ "name": it.name, "type": kind, "unit": it.unit })
    };
    let fields: Vec<_> = table.columns.iter().map(field).collect();
    let long: Vec<bool> = fields.iter().map(|it| it["type"] == "long").collect();
    let schema = serde_json::json!({
        "type": "record", "name": table.name, "timestamp": table.created, "fields": fields,
    });
    let mut out = MAGIC.to_vec();
    put_integer(&mut out, 2);
    put_block(&mut out, b"avro.schema");
    put_block(&mut out, schema.to_string().as_bytes());
    put_block(&mut out, b"avro.codec");
    put_block(&mut out, b"snappy");
    put_integer(&mut out, 0);
    out.extend([0; MARKER]);
    let mut encoder = snap::raw::Encoder::new();
    for start in (0..table.rows()).step_by(ROWS) {
        let rows = start..(start + ROWS).min(table.rows());
        let count = rows.len();
        let mut plain = Vec::new();
        for row in rows {
            for (column, long) in table.columns.iter().zip(&long) {
                let value = column.values[row];
                if *long {
                    put_integer(&mut plain, value as i64);
                } else {
                    plain.extend(value.to_le_bytes());
                }
            }
        }
        let mut packed = encoder.compress_vec(&plain).expect("blocks are small");
        packed.extend(crc32fast::hash(&plain).to_be_bytes());
        put_integer(&mut out, count as i64);
        put_block(&mut out, &packed);
        out.extend([0; MARKER]);
    }
    out
}

fn put_integer(out: &mut Vec<u8>, value: i64) {
    let mut rest = ((value << 1) ^ (value >> 63)).cast_unsigned();
    while rest >= 0x80 {
        out.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    out.push(rest as u8);
}

fn put_block(out: &mut Vec<u8>, data: &[u8]) {
    put_integer(out, data.len() as i64);
    out.extend(data);
}

#[cfg(test)]
mod tests {
    use super::*;

    const GPS: &[u8] = include_bytes!("../tests/data/session/1/0.ocf");

    #[test]
    fn reads_a_recording() {
        let table = read(GPS).unwrap();
        assert_eq!(table.name, "gps");
        assert!(table.rows() > 100);
        assert_eq!(table.columns.len(), 8);
        let lat = &table.column("lat").unwrap().values;
        assert!(lat.iter().all(|it| (46.8..46.9).contains(it)));
    }

    #[test]
    fn keeps_what_came_before_a_cut() {
        let whole = read(GPS).unwrap();
        let cut = read(&GPS[..GPS.len() - 40]).unwrap();
        assert!(cut.rows() > 0 && cut.rows() < whole.rows());
        assert_eq!(
            cut.columns[3].values[..],
            whole.columns[3].values[..cut.rows()]
        );
    }

    #[test]
    fn stops_at_a_damaged_block() {
        let mut bytes = GPS.to_vec();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        assert!(read(&bytes).unwrap().rows() < read(GPS).unwrap().rows());
    }

    #[test]
    fn reads_what_it_writes() {
        let column = |name: &str, values: Vec<f64>| Column {
            name: name.into(),
            unit: Some("m".into()),
            values,
        };
        let count = (0..2500).map(|it| f64::from(it) - 1000.0).collect();
        let table = Table {
            name: "x".into(),
            created: Some(123.0),
            columns: vec![column("a", count), column("b", vec![0.1; 2500])],
        };
        let back = read(&write(&table)).unwrap();
        assert_eq!((back.created, back.rows()), (table.created, 2500));
        for (a, b) in table.columns.iter().zip(&back.columns) {
            assert_eq!((&a.name, &a.unit, &a.values), (&b.name, &b.unit, &b.values));
        }
    }

    #[test]
    fn refuses_other_files() {
        for bytes in [
            &b""[..],
            b"Obj",
            b"PK\x03\x04something else",
            b"Obj\x01\x00",
        ] {
            assert!(matches!(read(bytes), Err(Error::NotARecording)));
        }
    }
}
