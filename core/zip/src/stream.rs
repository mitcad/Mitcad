// SPDX-License-Identifier: MIT
//! A zip archive written straight into a file (mitcad#7096): the files of a
//! large imported assembly packed for a report, never held whole in memory.

use std::io::{self, Read, Write};

use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output, create_comp_flags_from_zip_params,
};

use crate::{CENTRAL_SIG, CRC_START, EOCD_SIG, LOCAL_SIG, Method, crc32_update};

/// The signature of the record after an entry's data that holds its CRC and
/// sizes (they are not known when its local header is written).
const DESCRIPTOR_SIG: u32 = 0x0807_4b50;
/// Bit 3: the CRC and the sizes follow the data; bit 11: a UTF-8 name.
const FLAG_DESCRIPTOR: u16 = 1 << 3;
const FLAG_UTF8: u16 = 1 << 11;
/// The date without a time stamp: 1980-01-01.
const DATE: u16 = 0x21;
/// One piece read from an entry's source.
const PIECE: usize = 1 << 20;

/// Writes a zip archive of deflated entries into `out` as it goes, without
/// ZIP64: an entry or an archive of 4 GiB or more, and more than 65535
/// entries, fail in [`StreamWriter::finish`], after which nothing is an
/// archive. Until then [`StreamWriter::size`] counts on, so that a caller
/// that only measures learns the size also past those limits.
pub struct StreamWriter<W: Write> {
    out: W,
    central: Vec<u8>,
    entries: usize,
    written: u64,
    /// Something did not fit without ZIP64.
    too_large: bool,
}

impl<W: Write> StreamWriter<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            central: Vec::new(),
            entries: 0,
            written: 0,
            too_large: false,
        }
    }

    /// The archive's size once finished with the entries added so far.
    pub fn size(&self) -> u64 {
        self.written + self.central.len() as u64 + 22
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.out.write_all(bytes)?;
        self.written += bytes.len() as u64;
        Ok(())
    }

    /// `value` in a header's 32 bits; one that does not fit is noted.
    fn fit(&mut self, value: u64) -> u32 {
        u32::try_from(value).unwrap_or_else(|_| {
            self.too_large = true;
            u32::MAX
        })
    }

    /// Adds the entry `name` with all that `data` gives, deflated. `step`
    /// is called with the bytes of each piece read; its error stops the
    /// archive, which is then not to be used further. The entry's bytes
    /// before compression.
    pub fn add_from(
        &mut self,
        name: &str,
        data: &mut dyn Read,
        step: &mut dyn FnMut(u64) -> io::Result<()>,
    ) -> io::Result<u64> {
        let name_len = u16::try_from(name.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "an entry's name is long"))?;
        let header_at = self.written;
        let flags = FLAG_DESCRIPTOR | if name.is_ascii() { 0 } else { FLAG_UTF8 };
        let mut header = Vec::with_capacity(30 + name.len());
        header.extend_from_slice(&LOCAL_SIG.to_le_bytes());
        header.extend_from_slice(&20u16.to_le_bytes()); // version needed
        header.extend_from_slice(&flags.to_le_bytes());
        header.extend_from_slice(&Method::Deflate.code().to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes()); // time
        header.extend_from_slice(&DATE.to_le_bytes());
        header.extend_from_slice(&[0u8; 12]); // the CRC and the sizes: after the data
        header.extend_from_slice(&name_len.to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        header.extend_from_slice(name.as_bytes());
        self.put(&header)?;

        let data_at = self.written;
        let mut compressor = Box::new(CompressorOxide::new(create_comp_flags_from_zip_params(
            6, 0, 0,
        )));
        let mut crc = CRC_START;
        let mut size = 0u64;
        let mut piece = vec![0u8; PIECE];
        loop {
            let read = match data.read(&mut piece) {
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if read == 0 {
                break;
            }
            crc = crc32_update(crc, &piece[..read]);
            size += read as u64;
            self.deflate(&mut compressor, &piece[..read], TDEFLFlush::None)?;
            step(read as u64)?;
        }
        self.deflate(&mut compressor, &[], TDEFLFlush::Finish)?;

        let crc = !crc;
        let packed = self.written - data_at;
        let packed = self.fit(packed);
        let whole = self.fit(size);
        let offset = self.fit(header_at);
        let mut descriptor = Vec::with_capacity(16);
        for value in [DESCRIPTOR_SIG, crc, packed, whole] {
            descriptor.extend_from_slice(&value.to_le_bytes());
        }
        self.put(&descriptor)?;

        let central = &mut self.central;
        central.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&flags.to_le_bytes());
        central.extend_from_slice(&Method::Deflate.code().to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // time
        central.extend_from_slice(&DATE.to_le_bytes());
        for value in [crc, packed, whole] {
            central.extend_from_slice(&value.to_le_bytes());
        }
        central.extend_from_slice(&name_len.to_le_bytes());
        // Extra field and comment lengths, the disk, the attributes.
        central.extend_from_slice(&[0u8; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
        self.entries += 1;
        Ok(size)
    }

    /// Runs the compressor over `data`, its output written as it comes.
    fn deflate(
        &mut self,
        compressor: &mut CompressorOxide,
        mut data: &[u8],
        flush: TDEFLFlush,
    ) -> io::Result<()> {
        loop {
            let mut packed = Vec::new();
            let (status, used) = compress_to_output(compressor, data, flush, |piece| {
                packed.extend_from_slice(piece);
                true
            });
            self.put(&packed)?;
            let rest = data.get(used..).unwrap_or_default();
            match status {
                TDEFLStatus::Done => return Ok(()),
                TDEFLStatus::Okay if rest.is_empty() && flush == TDEFLFlush::None => {
                    return Ok(());
                }
                // More to take, and some taken: on with the rest.
                TDEFLStatus::Okay if rest.len() < data.len() => data = rest,
                // Nothing taken, or an error of the compressor's.
                _ => return Err(io::Error::other("the compression failed")),
            }
        }
    }

    /// Writes the central directory and its end record; `out` again.
    pub fn finish(mut self) -> io::Result<W> {
        let offset = self.written;
        let offset = self.fit(offset);
        let central = std::mem::take(&mut self.central);
        let size = self.fit(central.len() as u64);
        let entries = u16::try_from(self.entries).ok();
        let Some(entries) = entries.filter(|_| !self.too_large) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the archive is too large",
            ));
        };
        self.put(&central)?;
        let mut end = Vec::with_capacity(22);
        end.extend_from_slice(&EOCD_SIG.to_le_bytes());
        end.extend_from_slice(&[0u8; 4]); // disk numbers
        end.extend_from_slice(&entries.to_le_bytes());
        end.extend_from_slice(&entries.to_le_bytes());
        end.extend_from_slice(&size.to_le_bytes());
        end.extend_from_slice(&offset.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes()); // comment length
        self.put(&end)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Archive;

    #[test]
    fn streamed_entries_read_back_whole() {
        let long: Vec<u8> = (0..3_000_000u32).map(|i| (i / 7 % 251) as u8).collect();
        let mut writer = StreamWriter::new(Vec::new());
        let mut stepped = 0;
        let mut step = |bytes: u64| {
            stepped += bytes;
            Ok(())
        };
        assert_eq!(
            writer
                .add_from("parts/long.ipt", &mut long.as_slice(), &mut step)
                .unwrap(),
            long.len() as u64
        );
        writer
            .add_from("Ø-π.ipt", &mut b"abc".as_slice(), &mut step)
            .unwrap();
        writer
            .add_from("empty", &mut b"".as_slice(), &mut step)
            .unwrap();
        assert_eq!(stepped, long.len() as u64 + 3);
        let size = writer.size();
        let bytes = writer.finish().unwrap();
        assert_eq!(bytes.len() as u64, size, "the size is known before the end");
        assert!(bytes.len() < long.len() / 4);
        let archive = Archive::new(bytes).unwrap();
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(archive.read_by_name("parts/long.ipt").unwrap(), long);
        assert_eq!(archive.read_by_name("Ø-π.ipt").unwrap(), b"abc");
        assert_eq!(archive.read_by_name("empty").unwrap(), b"");
    }
}
