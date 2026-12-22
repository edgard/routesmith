//! Journal rows share one transaction. The header checksum covers the exact row set,
//! so a missing operation can never look like an empty or settled journal.
use super::*;
use serde_json::{Value, value::RawValue};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ops::{Deref, DerefMut},
};

type Index = BTreeMap<String, [u8; 32]>;

// A mutable borrow invalidates the remembered encoding, even if the transaction
// fails. Mutable iteration (e.g. resume) invalidates the entire cache.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct JournalRows<T> {
    rows: BTreeMap<String, T>,
    #[serde(skip)]
    saved: RefCell<Index>,
}

impl<T> JournalRows<T> {
    pub fn insert(&mut self, id: String, row: T) -> Option<T> {
        self.saved.get_mut().remove(&id);
        self.rows.insert(id, row)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&String, &T) -> bool) {
        self.rows.retain(|id, row| keep(id, row));
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut T> {
        self.saved.get_mut().remove(id);
        self.rows.get_mut(id)
    }

    pub fn into_values(self) -> impl Iterator<Item = T> {
        self.rows.into_values()
    }
}

impl<T> Default for JournalRows<T> {
    fn default() -> Self {
        Self {
            rows: BTreeMap::new(),
            saved: RefCell::default(),
        }
    }
}
impl<T> Deref for JournalRows<T> {
    type Target = BTreeMap<String, T>;
    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}
impl<T> DerefMut for JournalRows<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.saved.get_mut().clear();
        &mut self.rows
    }
}
impl<'a, T> IntoIterator for &'a mut JournalRows<T> {
    type Item = (&'a String, &'a mut T);
    type IntoIter = std::collections::btree_map::IterMut<'a, String, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[derive(Serialize, Deserialize)]
struct Entries<T> {
    ops: BTreeMap<String, T>,
}

// Version separation makes old applications reject rather than overwrite a
// split journal, even after its last operation has expired.
fn root(digest: [u8; 32], index: &Index) -> [u8; 32] {
    let mut hash = Sha256::new()
        .chain_update(b"journal-v2")
        .chain_update(digest);
    for (name, sum) in index {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update(sum);
    }
    hash.finalize().into()
}

struct Header {
    data: Option<Vec<u8>>,
    index: Index,
    legacy: bool,
}

fn header(db: &Connection, id: &str, token: Uuid) -> Result<Header> {
    let (data, stored): (Option<Vec<u8>>, [u8; 32]) = db
        .query_row(
            "SELECT data, checksum FROM records WHERE name='journal'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .checked()?;
    let index = db
        .prepare("SELECT name, checksum FROM records WHERE name!='journal'")
        .checked()?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .checked()?
        .collect::<rusqlite::Result<Index>>()
        .checked()?;
    let sum = checksum(id, token, Record::Journal, data.as_deref());
    let legacy = index.is_empty() && sum == stored;
    if !legacy && root(sum, &index) != stored {
        return Err(RECOVERY.into());
    }
    Ok(Header {
        data,
        index,
        legacy,
    })
}

fn checked_row(
    db: &Connection,
    id: &str,
    token: Uuid,
    name: &str,
    sum: [u8; 32],
) -> Result<Vec<u8>> {
    let data: Vec<u8> = db
        .query_row("SELECT data FROM records WHERE name=?1", [name], |row| {
            row.get(0)
        })
        .checked()?;
    if checksum(id, token, Record::Journal, Some(&data)) != sum {
        return Err(RECOVERY.into());
    }
    Ok(data)
}

pub(super) fn read(db: &Connection, id: &str, token: Uuid) -> Result<Option<Vec<u8>>> {
    let tx = db.unchecked_transaction().checked()?;
    let header = header(&tx, id, token)?;
    if header.legacy {
        return Ok(header.data);
    }
    #[derive(Serialize)]
    struct Document {
        #[serde(flatten)]
        metadata: Value,
        ops: BTreeMap<String, Box<RawValue>>,
    }
    let metadata =
        serde_json::from_slice(header.data.as_deref().ok_or(RECOVERY)?).map_err(|_| RECOVERY)?;
    let mut ops = BTreeMap::new();
    {
        let mut stmt = tx
            .prepare("SELECT name,data FROM records WHERE name!='journal'")
            .checked()?;
        let mut rows = stmt.query([]).checked()?;
        while let Some(row) = rows.next().checked()? {
            let name: String = row.get(0).checked()?;
            let data: Vec<u8> = row.get(1).checked()?;
            let sum = checksum(id, token, Record::Journal, Some(&data));
            if header.index.get(&name) != Some(&sum) {
                return Err(RECOVERY.into());
            }
            let row: Entries<Box<RawValue>> =
                serde_json::from_slice(&data).map_err(|_| RECOVERY)?;
            if row.ops.len() != 1 || !row.ops.contains_key(&name) {
                return Err(RECOVERY.into());
            }
            ops.extend(row.ops);
        }
    }
    if ops.len() != header.index.len() {
        return Err(RECOVERY.into());
    }
    drop(tx);
    serde_json::to_vec(&Document { metadata, ops })
        .map(Some)
        .map_err(|_| RECOVERY.into())
}

fn changed_one(result: rusqlite::Result<usize>) -> Result<()> {
    if result.checked()? != 1 {
        return Err(RECOVERY.into());
    }
    Ok(())
}

impl Writer<'_> {
    pub fn write_journal<T: Serialize>(
        &self,
        id: &str,
        metadata: &Value,
        ops: &JournalRows<T>,
    ) -> Result<()> {
        if metadata.get("account").and_then(Value::as_str) != Some(id)
            || metadata.get("ops").is_some()
        {
            return Err(RECOVERY.into());
        }
        let token = self.store.token(id)?;
        let mut db = private::open(&self.store.path(token, Record::Journal), true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .checked()?;
        let mut previous = header(&tx, id, token)?;
        if previous.legacy {
            // Avoid touching overflow pages containing route geometry when reading the index.
            tx.execute_batch("CREATE INDEX IF NOT EXISTS journal_index ON records(name,checksum)")
                .checked()?;
        }
        let data = serde_json::to_vec(metadata).map_err(|_| RECOVERY)?;
        let mut changed = previous.legacy || previous.data.as_ref() != Some(&data);
        let mut index = Index::new();
        let mut saved = ops.saved.borrow_mut();
        for (name, op) in ops.iter() {
            if name == "journal" || name.is_empty() {
                return Err(RECOVERY.into());
            }
            let old = previous.index.remove(name);
            if let Some(sum) = old
                && saved.get(name) == Some(&sum)
            {
                index.insert(name.clone(), sum);
                continue;
            }
            let bytes = serde_json::to_vec(&Entries {
                ops: BTreeMap::from([(name.clone(), op)]),
            })
            .map_err(|_| RECOVERY)?;
            let sum = checksum(id, token, Record::Journal, Some(&bytes));
            if let Some(old) = old {
                checked_row(&tx, id, token, name, old)?;
            }
            if old != Some(sum) {
                changed_one(tx.execute(
                    "INSERT INTO records VALUES(?1,?2,?3) ON CONFLICT(name) DO UPDATE SET
                     data=excluded.data,checksum=excluded.checksum",
                    params![name, bytes, sum],
                ))?;
                changed = true;
            }
            index.insert(name.clone(), sum);
        }
        for (name, sum) in previous.index {
            checked_row(&tx, id, token, &name, sum)?;
            changed_one(tx.execute("DELETE FROM records WHERE name=?1", [name]))?;
            changed = true;
        }
        if changed {
            let sum = root(checksum(id, token, Record::Journal, Some(&data)), &index);
            changed_one(tx.execute(
                "UPDATE records SET data=?1,checksum=?2 WHERE name='journal'",
                params![data, sum],
            ))?;
        }
        tx.commit().checked()?;
        *saved = index;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn legacy_journal_migrates_atomically_and_only_changed_rows_are_rewritten() -> Result<()> {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::at(tmp.path().join("data"), tmp.path().join("cache"))?;
        let writer = store.writer()?;
        let id = "42";
        writer.bootstrap(id)?;
        writer.set_account(Some(id))?;
        let token = store.token(id)?;
        let db = private::open(&store.path(token, Record::Journal), true)?;
        let legacy = json!({"account":id,"ops":{"a":"Pending", "b":"Applied"}});
        let meta = json!({"account":id});
        let mut ops: JournalRows<String> = serde_json::from_value(legacy["ops"].clone()).unwrap();
        writer.write(id, Record::Journal, &legacy)?;
        let read = || store.read::<Value>(id, Record::Journal);
        db.execute_batch(
            "CREATE TRIGGER interrupt BEFORE UPDATE ON records WHEN NEW.name='journal'
            BEGIN SELECT RAISE(ABORT, 'failed header'); END;",
        )
        .checked()?;
        assert!(writer.write_journal(id, &meta, &ops).is_err());
        assert_eq!(read()?, Some(legacy.clone()));
        db.execute_batch("DROP TRIGGER interrupt").checked()?;
        writer.write_journal(id, &meta, &ops)?;
        assert_eq!(read()?, Some(legacy.clone()));
        store.check_integrity(id)?;
        // A pre-migration binary would reject this checksum before decoding the header.
        let head = header(&db, id, token)?;
        assert!(!head.legacy);
        let stored: [u8; 32] = db
            .query_row(
                "SELECT checksum FROM records WHERE name='journal'",
                [],
                |r| r.get(0),
            )
            .checked()?;
        assert_ne!(
            stored,
            checksum(id, token, Record::Journal, head.data.as_deref())
        );
        db.execute_batch(
            "CREATE TRIGGER unmodified BEFORE UPDATE ON records WHEN NEW.name='b'
            BEGIN SELECT RAISE(ABORT, 'rewrote unrelated row'); END;",
        )
        .checked()?;
        *ops.get_mut("a").unwrap() = "Applied".into();
        writer.write_journal(id, &meta, &ops)?;
        assert_eq!(read()?.unwrap()["ops"]["a"], "Applied");
        ops.remove("a");
        writer.write_journal(id, &meta, &ops)?;
        assert_eq!(read()?.unwrap()["ops"], json!({"b":"Applied"}));
        writer.write(id, Record::Journal, &legacy)?;
        assert_eq!(read()?, Some(legacy));
        Ok(())
    }

    #[test]
    fn checkpoint_does_not_encode_prior_operations_again() -> Result<()> {
        struct Counted(std::cell::Cell<u32>);
        impl Serialize for Counted {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                self.0.set(self.0.get() + 1);
                serializer.serialize_str("Applied")
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::at(tmp.path().join("data"), tmp.path().join("cache"))?;
        let writer = store.writer()?;
        writer.bootstrap("42")?;
        writer.set_account(Some("42"))?;
        let mut rows = JournalRows::default();
        rows.insert("a".into(), Counted(Default::default()));
        rows.insert("b".into(), Counted(Default::default()));
        let meta = json!({"account":"42"});
        writer.write_journal("42", &meta, &rows)?;
        rows.get_mut("a").unwrap();
        writer.write_journal("42", &meta, &rows)?;
        assert_eq!(rows["a"].0.get(), 2);
        assert_eq!(rows["b"].0.get(), 1);
        Ok(())
    }

    #[test]
    fn missing_or_corrupt_operation_blocks_reads_grants_and_replacement() -> Result<()> {
        for damage in [
            "DELETE FROM records WHERE name='a'",
            "UPDATE records SET data=X'00' WHERE name='a'",
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let store = Store::at(tmp.path().join("data"), tmp.path().join("cache"))?;
            let writer = store.writer()?;
            let id = "42";
            writer.bootstrap(id)?;
            writer.set_account(Some(id))?;
            let meta = json!({"account":id});
            let mut rows = JournalRows::default();
            rows.insert("a".into(), "Pending");
            writer.write_journal(id, &meta, &rows)?;
            private::open(&store.path(store.token(id)?, Record::Journal), true)?
                .execute_batch(damage)
                .checked()?;
            assert!(store.read::<Value>(id, Record::Journal).is_err());
            assert!(writer.grant(id).is_err());
            assert!(writer.write(id, Record::Journal, &meta).is_err());
            *rows.get_mut("a").unwrap() = "Applied";
            assert!(writer.write_journal(id, &meta, &rows).is_err());
        }
        Ok(())
    }
}
