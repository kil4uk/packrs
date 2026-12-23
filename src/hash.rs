use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use md5::Md5;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default)]
pub struct FileChecksums {
    pub crc32: String,
    pub md5: String,
    pub sha256: String,
}

const BUF_SIZE: usize = 64 * 1024;

pub fn compute_checksums(path: &Path) -> io::Result<FileChecksums> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; BUF_SIZE];
    let mut crc = crc32fast::Hasher::new();
    let mut md5 = Md5::new();
    let mut sha256 = Sha256::new();

    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        crc.update(chunk);
        md5.update(chunk);
        sha256.update(chunk);
    }

    Ok(FileChecksums {
        crc32: format!("{:08X}", crc.finalize()),
        md5: to_hex(&md5.finalize()),
        sha256: to_hex(&sha256.finalize()),
    })
}

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02X}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn checksums_match_known_vectors() {
        let p = std::env::temp_dir().join(format!("packrs_hash_{}.bin", std::process::id()));
        fs::write(&p, b"hello").unwrap();
        let sums = compute_checksums(&p).unwrap();
        let _ = fs::remove_file(&p);

        assert_eq!(sums.crc32, "3610A686");
        assert_eq!(sums.md5, "5D41402ABC4B2A76B9719D911017C592");
        assert_eq!(
            sums.sha256,
            "2CF24DBA5FB0A30E26E83B2AC5B9E29E1B161E5C1FA7425E73043362938B9824"
        );
    }
}
