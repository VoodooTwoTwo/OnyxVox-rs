use std::fmt;
use std::io::{self, Write};

mod crc32 {
    pub struct Crc32(u32);

    impl Crc32 {
        pub fn new() -> Self {
            Crc32(0xFFFF_FFFF)
        }

        pub fn update(&mut self, buf: &[u8]) {
            let mut crc = self.0;
            for &byte in buf {
                let mut x = (crc ^ byte as u32) & 0xFF;
                for _ in 0..8 {
                    if x & 1 != 0 {
                        x = (x >> 1) ^ 0xEDB8_8320;
                    } else {
                        x >>= 1;
                    }
                }
                crc = (crc >> 8) ^ x;
            }
            self.0 = crc;
        }

        pub fn finalize(&self) -> u32 {
            self.0 ^ 0xFFFF_FFFF
        }
    }
}

pub mod result {
    use super::ZipError;

    pub type ZipResult<T> = Result<T, ZipError>;
    pub use super::ZipError;
}

pub mod write {
    use super::crc32::Crc32;
    use super::{CompressionMethod, ZipError};
    use crate::result::ZipResult;
    use std::io::{self, Write};

    #[derive(Clone, Copy)]
    pub struct FileOptions {
        pub(crate) compression_method: CompressionMethod,
    }

    impl Default for FileOptions {
        fn default() -> Self {
            FileOptions {
                compression_method: CompressionMethod::Stored,
            }
        }
    }

    impl FileOptions {
        pub fn compression_method(mut self, method: CompressionMethod) -> FileOptions {
            self.compression_method = method;
            self
        }
    }

    pub struct ZipWriter<W: Write> {
        writer: W,
        entries: Vec<CentralDirectoryEntry>,
        state: WriterState,
        position: u64,
    }

    struct CentralDirectoryEntry {
        name: Vec<u8>,
        method: CompressionMethod,
        crc32: u32,
        compressed_size: u32,
        uncompressed_size: u32,
        local_header_offset: u32,
        general_purpose_flag: u16,
        is_directory: bool,
    }

    enum WriterState {
        Idle,
        WritingFile(PendingFile),
    }

    struct PendingFile {
        name: Vec<u8>,
        header_offset: u32,
        crc32: Crc32,
        uncompressed_size: u64,
        compressed_size: u64,
        general_purpose_flag: u16,
        method: CompressionMethod,
    }

    impl<W: Write> ZipWriter<W> {
        pub fn new(writer: W) -> Self {
            ZipWriter {
                writer,
                entries: Vec::new(),
                state: WriterState::Idle,
                position: 0,
            }
        }

        pub fn add_directory<S: Into<String>>(
            &mut self,
            name: S,
            _options: FileOptions,
        ) -> ZipResult<()> {
            self.close_file()?;
            let mut name_bytes = name.into().into_bytes();
            if !name_bytes.ends_with(b"/") {
                name_bytes.push(b'/');
            }
            if name_bytes.is_empty() {
                return Err(ZipError::InvalidState("directory name must not be empty"));
            }
            let header_offset = self.position_as_u32()?;
            self.write_local_header(&name_bytes, 0, CompressionMethod::Stored)?;
            self.entries.push(CentralDirectoryEntry {
                name: name_bytes,
                method: CompressionMethod::Stored,
                crc32: 0,
                compressed_size: 0,
                uncompressed_size: 0,
                local_header_offset: header_offset,
                general_purpose_flag: 0,
                is_directory: true,
            });
            Ok(())
        }

        pub fn start_file<S: Into<String>>(
            &mut self,
            name: S,
            options: FileOptions,
        ) -> ZipResult<()> {
            self.close_file()?;
            if options.compression_method != CompressionMethod::Stored {
                return Err(ZipError::UnsupportedCompression);
            }
            let name_bytes = name.into().into_bytes();
            if name_bytes.is_empty() {
                return Err(ZipError::InvalidState("file name must not be empty"));
            }
            let header_offset = self.position_as_u32()?;
            let general_flag = 0x0008;
            self.write_local_header(&name_bytes, general_flag, options.compression_method)?;
            self.state = WriterState::WritingFile(PendingFile {
                name: name_bytes,
                header_offset,
                crc32: Crc32::new(),
                uncompressed_size: 0,
                compressed_size: 0,
                general_purpose_flag: general_flag,
                method: options.compression_method,
            });
            Ok(())
        }

        pub fn finish(mut self) -> ZipResult<W> {
            self.close_file()?;
            let central_directory_start = self.position;
            for entry in &self.entries {
                self.write_central_directory_entry(entry)?;
            }
            let central_directory_size = self
                .position
                .checked_sub(central_directory_start)
                .ok_or(ZipError::SizeOverflow)?;
            if central_directory_size > u32::MAX as u64 {
                return Err(ZipError::SizeOverflow);
            }
            let count = self.entries.len();
            if count > u16::MAX as usize {
                return Err(ZipError::SizeOverflow);
            }
            if central_directory_start > u32::MAX as u64 {
                return Err(ZipError::SizeOverflow);
            }
            let mut footer = Vec::with_capacity(22);
            footer.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
            footer.extend_from_slice(&0u16.to_le_bytes());
            footer.extend_from_slice(&0u16.to_le_bytes());
            footer.extend_from_slice(&(count as u16).to_le_bytes());
            footer.extend_from_slice(&(count as u16).to_le_bytes());
            footer.extend_from_slice(&(central_directory_size as u32).to_le_bytes());
            footer.extend_from_slice(&(central_directory_start as u32).to_le_bytes());
            footer.extend_from_slice(&0u16.to_le_bytes());
            self.write_all(&footer)?;
            self.writer.flush().map_err(ZipError::from)?;
            Ok(self.writer)
        }

        fn write_local_header(
            &mut self,
            name: &[u8],
            general_flag: u16,
            method: CompressionMethod,
        ) -> ZipResult<()> {
            let mut header = Vec::with_capacity(30 + name.len());
            header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            header.extend_from_slice(&20u16.to_le_bytes());
            header.extend_from_slice(&general_flag.to_le_bytes());
            header.extend_from_slice(&(method as u16).to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u32.to_le_bytes());
            header.extend_from_slice(&0u32.to_le_bytes());
            header.extend_from_slice(&0u32.to_le_bytes());
            header.extend_from_slice(&(name.len() as u16).to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(name);
            self.write_all(&header)
        }

        fn write_central_directory_entry(
            &mut self,
            entry: &CentralDirectoryEntry,
        ) -> ZipResult<()> {
            let mut record = Vec::with_capacity(46 + entry.name.len());
            record.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            record.extend_from_slice(&20u16.to_le_bytes());
            record.extend_from_slice(&20u16.to_le_bytes());
            record.extend_from_slice(&entry.general_purpose_flag.to_le_bytes());
            record.extend_from_slice(&(entry.method as u16).to_le_bytes());
            record.extend_from_slice(&0u16.to_le_bytes());
            record.extend_from_slice(&0u16.to_le_bytes());
            record.extend_from_slice(&entry.crc32.to_le_bytes());
            record.extend_from_slice(&entry.compressed_size.to_le_bytes());
            record.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
            record.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
            record.extend_from_slice(&0u16.to_le_bytes());
            record.extend_from_slice(&0u16.to_le_bytes());
            record.extend_from_slice(&0u16.to_le_bytes());
            record.extend_from_slice(&0u16.to_le_bytes());
            let external_attributes: u32 = if entry.is_directory { 0x10 } else { 0 };
            record.extend_from_slice(&external_attributes.to_le_bytes());
            record.extend_from_slice(&entry.local_header_offset.to_le_bytes());
            record.extend_from_slice(&entry.name);
            self.write_all(&record)
        }

        fn close_file(&mut self) -> ZipResult<()> {
            let pending = match std::mem::replace(&mut self.state, WriterState::Idle) {
                WriterState::Idle => return Ok(()),
                WriterState::WritingFile(pending) => pending,
            };
            if pending.compressed_size > u32::MAX as u64
                || pending.uncompressed_size > u32::MAX as u64
            {
                return Err(ZipError::SizeOverflow);
            }
            let crc32 = pending.crc32.finalize();
            let mut descriptor = Vec::with_capacity(16);
            descriptor.extend_from_slice(&0x0807_4b50u32.to_le_bytes());
            descriptor.extend_from_slice(&crc32.to_le_bytes());
            descriptor.extend_from_slice(&(pending.compressed_size as u32).to_le_bytes());
            descriptor.extend_from_slice(&(pending.uncompressed_size as u32).to_le_bytes());
            self.write_all(&descriptor)?;
            self.entries.push(CentralDirectoryEntry {
                name: pending.name,
                method: pending.method,
                crc32,
                compressed_size: pending.compressed_size as u32,
                uncompressed_size: pending.uncompressed_size as u32,
                local_header_offset: pending.header_offset,
                general_purpose_flag: pending.general_purpose_flag,
                is_directory: false,
            });
            Ok(())
        }

        fn position_as_u32(&self) -> ZipResult<u32> {
            if self.position > u32::MAX as u64 {
                Err(ZipError::SizeOverflow)
            } else {
                Ok(self.position as u32)
            }
        }

        fn write_all(&mut self, data: &[u8]) -> ZipResult<()> {
            self.writer.write_all(data).map_err(ZipError::from)?;
            self.position = self
                .position
                .checked_add(data.len() as u64)
                .ok_or(ZipError::SizeOverflow)?;
            Ok(())
        }
    }

    impl<W: Write> Write for ZipWriter<W> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            match self.state {
                WriterState::Idle => Err(io::Error::new(
                    io::ErrorKind::Other,
                    "no file currently open in zip writer",
                )),
                WriterState::WritingFile(ref mut pending) => {
                    self.writer.write_all(buf)?;
                    let len = buf.len() as u64;
                    pending.crc32.update(buf);
                    pending.uncompressed_size =
                        pending.uncompressed_size.checked_add(len).ok_or_else(|| {
                            io::Error::new(io::ErrorKind::Other, "zip file too large")
                        })?;
                    pending.compressed_size =
                        pending.compressed_size.checked_add(len).ok_or_else(|| {
                            io::Error::new(io::ErrorKind::Other, "zip file too large")
                        })?;
                    self.position = self.position.checked_add(len).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::Other, "zip file too large")
                    })?;
                    Ok(buf.len())
                }
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            self.writer.flush()
        }
    }
}

#[derive(Debug)]
pub enum ZipError {
    Io(io::Error),
    UnsupportedCompression,
    InvalidState(&'static str),
    SizeOverflow,
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZipError::Io(err) => write!(f, "{err}"),
            ZipError::UnsupportedCompression => {
                write!(f, "compression method not supported")
            }
            ZipError::InvalidState(msg) => write!(f, "{msg}"),
            ZipError::SizeOverflow => write!(f, "zip archive exceeds 32-bit size limits"),
        }
    }
}

impl std::error::Error for ZipError {}

impl From<io::Error> for ZipError {
    fn from(err: io::Error) -> Self {
        ZipError::Io(err)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CompressionMethod {
    Stored = 0,
    Deflated = 8,
}

pub use write::FileOptions;
pub use write::ZipWriter;
