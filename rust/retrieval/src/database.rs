//! An encrypted database is a bounded, authenticated snapshot of an in-memory
//! SQLite connection. SQLite never opens its backing file or a disk journal.
use crate::{Error, Result};
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN},
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::{
    backup::{Backup, StepResult},
    Connection, OpenFlags, MAIN_DB,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

const MAGIC: &[u8] = b"LI-SQLITE-1\0";
const MIB: usize = 1024 * 1024;
fn default_max_size() -> u16 {
    64
}
const INVALID: Error = Error::Invalid("Invalid encrypted index or incorrect key");
const TOO_LARGE: Error = Error::Invalid("Encrypted index exceeds its configured maxSizeMiB");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Location<'a> {
    encrypted_path: &'a str,
    key_hex: &'a str,
    #[serde(rename = "maxSizeMiB", default = "default_max_size")]
    max_size_mib: u16,
}

struct Snapshot {
    path: PathBuf,
    key: LessSafeKey,
    limit: usize,
    // Keep a separate lock across atomic replacements of the data file.
    _lock: File,
}

impl Snapshot {
    fn new(location: &Value, directory: &Path) -> Result<Self> {
        let Location {
            encrypted_path,
            key_hex,
            max_size_mib,
        } = Location::deserialize(location).map_err(|_| {
            Error::Invalid("Expected encryptedPath, keyHex and optional integer maxSizeMiB")
        })?;
        if !(1..=256).contains(&max_size_mib) {
            return Err(Error::Invalid("Expected maxSizeMiB in 1..=256"));
        }
        if encrypted_path.trim().is_empty()
            || encrypted_path == ":memory:"
            || encrypted_path.starts_with("file:")
        {
            return Err(Error::Invalid("Expected a persistent encrypted index path"));
        }
        let mut bytes = Zeroizing::new([0u8; 32]);
        if key_hex.len() != 64 || !key_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Invalid("Expected a 32-byte hexadecimal index key"));
        }
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&key_hex[i * 2..i * 2 + 2], 16).map_err(|_| INVALID)?;
        }
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &bytes[..]).map_err(|_| INVALID)?);
        let path = directory.join(encrypted_path);
        if path.is_symlink() || path.file_name().is_none() {
            return Err(Error::Invalid("Expected a regular index file"));
        }
        let mut lock_path = path.as_os_str().to_owned();
        lock_path.push(".li-lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)?;
        lock.try_lock()
            .map_err(|_| Error::Invalid("Encrypted index is already open or cannot be locked"))?;
        Ok(Self {
            path,
            key,
            limit: usize::from(max_size_mib) * MIB,
            _lock: lock,
        })
    }

    fn load(&self, db: &mut Connection) -> Result<()> {
        let mut file = File::open(&self.path)?;
        let max = MAGIC.len() + NONCE_LEN + self.limit + AES_256_GCM.tag_len();
        let size = file.metadata()?.len();
        if size > max as u64 {
            return Err(TOO_LARGE);
        }
        // Avoid doubling a large buffer at EOF. Reject a concurrent
        // change in file length instead of processing a prefix.
        let mut buffer = Zeroizing::new(vec![0u8; size as usize]);
        file.read_exact(&mut buffer)?;
        if file.read(&mut [0u8])? != 0 {
            return Err(INVALID);
        }
        if !buffer.starts_with(MAGIC)
            || buffer.len() <= MAGIC.len() + NONCE_LEN + AES_256_GCM.tag_len()
        {
            return Err(INVALID);
        }
        let (header, encrypted) = buffer.split_at_mut(MAGIC.len() + NONCE_LEN);
        let nonce =
            Nonce::try_assume_unique_for_key(&header[MAGIC.len()..]).map_err(|_| INVALID)?;
        let plain = self
            .key
            .open_in_place(nonce, Aad::from(MAGIC), encrypted)
            .map_err(|_| INVALID)?;
        // sqlite3_deserialize requires rollback format, even after the
        // backup API has folded every committed WAL page into the snapshot.
        let format = plain.get_mut(18..20).ok_or(INVALID)?;
        if format == [2, 2] {
            format.copy_from_slice(&[1, 1]);
        }
        db.deserialize_read_exact(MAIN_DB, &plain[..], plain.len(), false)?;
        Ok(())
    }

    fn save(&self, db: &Connection, create: bool) -> Result<()> {
        check_size(db, self.limit)?;
        let mut data = {
            let pages = db.serialize(MAIN_DB)?;
            // Reserve the tag now so sealing cannot reallocate the plaintext.
            let mut buffer =
                Zeroizing::new(Vec::with_capacity(pages.len() + AES_256_GCM.tag_len()));
            buffer.extend_from_slice(&pages);
            buffer
        };
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| Error::Invalid("Secure randomness unavailable"))?;
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(MAGIC),
                &mut *data,
            )
            .map_err(|_| Error::Invalid("Index encryption failed"))?;
        let mut tmp = NamedTempFile::new_in(self.path.parent().unwrap_or(Path::new(".")))?;
        tmp.write_all(MAGIC)?;
        tmp.write_all(&nonce)?;
        tmp.write_all(&data)?;
        tmp.as_file().sync_all()?;
        if create {
            tmp.persist_noclobber(&self.path)
        } else {
            tmp.persist(&self.path)
        }
        .map_err(|e| e.error)?;
        Ok(())
    }
}

fn check_size(db: &Connection, limit: usize) -> Result<()> {
    let size: u64 = db.query_row(
        "SELECT page_size*page_count FROM pragma_page_size, pragma_page_count",
        [],
        |row| row.get(0),
    )?;
    if size > limit as u64 {
        return Err(TOO_LARGE);
    }
    Ok(())
}

pub(crate) struct Database {
    conn: Option<Connection>,
    snapshot: Option<Snapshot>,
}

impl Database {
    pub fn plain(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self {
            conn: Some(Connection::open(path)?),
            snapshot: None,
        })
    }

    pub fn open(location: &Value, directory: &Path, allow_memory: bool) -> Result<Self> {
        if let Some(name) = location.as_str().filter(|s| !s.trim().is_empty()) {
            if name == ":memory:" {
                if !allow_memory {
                    return Err(Error::Invalid(
                        "Use a persistent databasePath across bridge calls",
                    ));
                }
                return Self::plain(name);
            }
            return Self::plain(directory.join(name));
        }
        let snapshot = Snapshot::new(location, directory)?;
        let mut db = Connection::open_in_memory()?;
        if snapshot.path.try_exists()? {
            snapshot.load(&mut db)?;
        }
        db.execute_batch(
            "PRAGMA temp_store=MEMORY; PRAGMA journal_mode=MEMORY; PRAGMA secure_delete=ON;",
        )?;
        let page_size: usize = db.query_row("PRAGMA page_size", [], |row| row.get(0))?;
        db.pragma_update(None, "max_page_count", snapshot.limit / page_size)?;
        Ok(Self {
            conn: Some(db),
            snapshot: Some(snapshot),
        })
    }

    pub fn read(&self) -> Result<&Connection> {
        self.conn
            .as_ref()
            .ok_or(Error::Invalid("Reopen the index after a failed save"))
    }

    pub fn write(&mut self) -> Result<&mut Connection> {
        self.conn
            .as_mut()
            .ok_or(Error::Invalid("Reopen the index after a failed save"))
    }

    pub fn schema_version(&self) -> Result<i64> {
        if self.snapshot.is_none() {
            return Ok(0);
        }
        Ok(self
            .read()?
            .query_row("PRAGMA schema_version", [], |row| row.get(0))?)
    }

    pub fn save_schema_changes(&mut self, version: i64) -> Result<()> {
        if self.snapshot.is_some()
            && (version != self.schema_version()? || self.read()?.total_changes() > 0)
        {
            self.save()?;
        }
        Ok(())
    }

    pub fn save(&mut self) -> Result<()> {
        if let Some(snapshot) = &self.snapshot {
            if let Err(e) = snapshot.save(self.read()?, false) {
                // Invalidate a mobile handle instead of serving unpersisted data.
                self.conn = None;
                return Err(e);
            }
        }
        Ok(())
    }
}

/// Copy all tables to a new encrypted file. The source stays intact. A new
/// destination key also lets callers rotate keys without an in-place rewrite.
pub(crate) fn backup(src: &Value, dest: &Value, directory: &Path) -> Result<()> {
    let destination = Snapshot::new(dest, directory)?;
    if destination.path.try_exists()? {
        return Err(Error::Invalid("Backup destination already exists"));
    }
    let mut db = Connection::open_in_memory()?;
    db.execute_batch("PRAGMA temp_store=MEMORY;")?;
    if let Some(name) = src
        .as_str()
        .filter(|s| !s.trim().is_empty() && *s != ":memory:")
    {
        let source =
            Connection::open_with_flags(directory.join(name), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let tx = source.unchecked_transaction()?;
        check_size(&tx, destination.limit)?;
        if !matches!(Backup::new(&tx, &mut db)?.step(-1)?, StepResult::Done) {
            return Err(Error::Invalid("Index is busy"));
        }
    } else {
        Snapshot::new(src, directory)?.load(&mut db)?;
    }
    if db.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0))? != "ok" {
        return Err(Error::Invalid("Invalid source index"));
    }
    destination.save(&db, true)
}
