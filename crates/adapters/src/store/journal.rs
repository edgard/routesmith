//! Journal rows share one transaction. The header checksum covers the exact row set,
//! so a missing operation can never look like an empty or settled journal.
use super::*;
use serde_json::value::RawValue;
use std::{cell::RefCell, collections::BTreeMap, ops::Deref};

type Index = BTreeMap<String, [u8; 32]>;

// A mutable borrow invalidates the remembered encoding, even if the transaction
// fails. Do not expose mutable access to the underlying map.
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

    pub fn matching_mut(
        &mut self,
        matches: impl Fn(&T) -> bool,
    ) -> impl Iterator<Item = (&String, &mut T)> {
        let saved = self.saved.get_mut();
        self.rows.iter_mut().filter_map(move |(id, row)| {
            if !matches(row) {
                return None;
            }
            saved.remove(id);
            Some((id, row))
        })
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

// Keep large simulator tracks encoded while checking and reassembling the header.
fn metadata<'a>(data: &'a [u8], id: &str) -> Result<BTreeMap<String, &'a RawValue>> {
    let fields: BTreeMap<String, &RawValue> = serde_json::from_slice(data).map_err(|_| RECOVERY)?;
    let account = fields.get("account").ok_or(RECOVERY)?;
    if serde_json::from_str::<String>(account.get()).map_err(|_| RECOVERY)? != id
        || fields.contains_key("ops")
    {
        return Err(RECOVERY.into());
    }
    Ok(fields)
}

pub(super) fn read(db: &Connection, id: &str, token: Uuid) -> Result<(Option<Vec<u8>>, Index)> {
    let tx = db.unchecked_transaction().checked()?;
    let header = header(&tx, id, token)?;
    if header.legacy {
        return Ok((header.data, header.index));
    }
    #[derive(Serialize)]
    struct Document<'a> {
        #[serde(flatten)]
        metadata: BTreeMap<String, &'a RawValue>,
        ops: BTreeMap<String, Box<RawValue>>,
    }
    let metadata = metadata(header.data.as_deref().ok_or(RECOVERY)?, id)?;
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
    let data = serde_json::to_vec(&Document { metadata, ops }).map_err(|_| RECOVERY)?;
    Ok((Some(data), header.index))
}

impl Store {
    pub fn read_journal<J: DeserializeOwned, T>(
        &self,
        id: &str,
        ops: fn(&mut J) -> &mut JournalRows<T>,
    ) -> Result<Option<J>> {
        let token = self.token(id)?;
        let db = private::reader(self, &self.path(token, Record::Journal))?;
        let (data, index) = read(&db, id, token)?;
        let Some(data) = data else {
            return Ok(None);
        };
        let mut journal = serde_json::from_slice(&data).map_err(|_| RECOVERY)?;
        // Only checksums verified in the same read may seed the cache.
        *ops(&mut journal).saved.get_mut() = index;
        Ok(Some(journal))
    }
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
        fields: &impl Serialize,
        ops: &JournalRows<T>,
    ) -> Result<()> {
        let data = serde_json::to_vec(fields).map_err(|_| RECOVERY)?;
        metadata(&data, id)?;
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
    use serde_json::{Value, json};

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
        for bad in [json!({"account":"43"}), json!({"account":id, "ops":null})] {
            assert!(writer.write_journal(id, &bad, &ops).is_err());
        }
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
        ops.retain(|id, _| id != "a");
        writer.write_journal(id, &meta, &ops)?;
        assert_eq!(read()?.unwrap()["ops"], json!({"b":"Applied"}));
        writer.write(id, Record::Journal, &legacy)?;
        assert_eq!(read()?, Some(legacy));
        Ok(())
    }

    #[test]
    fn checkpoint_does_not_encode_prior_operations_again() -> Result<()> {
        #[derive(Default, Deserialize)]
        #[serde(transparent)]
        struct Counted {
            applied: bool,
            #[serde(skip)]
            encodes: std::cell::Cell<u32>,
        }
        #[derive(Deserialize)]
        struct Journal {
            ops: JournalRows<Counted>,
        }
        impl Serialize for Counted {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                self.encodes.set(self.encodes.get() + 1);
                serializer.serialize_bool(self.applied)
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::at(tmp.path().join("data"), tmp.path().join("cache"))?;
        let writer = store.writer()?;
        writer.bootstrap("42")?;
        writer.set_account(Some("42"))?;
        let mut rows = JournalRows::default();
        rows.insert("a".into(), Counted::default());
        rows.insert("b".into(), Counted::default());
        let meta = json!({"account":"42"});
        writer.write_journal("42", &meta, &rows)?;
        rows.get_mut("a").unwrap().applied = true;
        writer.write_journal("42", &meta, &rows)?;
        assert_eq!(rows["a"].encodes.get(), 2);
        assert_eq!(rows["b"].encodes.get(), 1);

        let mut rows = store
            .read_journal("42", |j: &mut Journal| &mut j.ops)?
            .unwrap()
            .ops;
        for (_, row) in rows.matching_mut(|op| !op.applied) {
            row.applied = true;
        }
        rows.insert("c".into(), Counted::default());
        writer.write_journal("42", &meta, &rows)?;
        assert_eq!(rows["a"].encodes.get(), 0);
        assert_eq!(rows["b"].encodes.get(), 1);
        assert_eq!(rows["c"].encodes.get(), 1);
        assert_eq!(
            store.read::<Value>("42", Record::Journal)?.unwrap()["ops"],
            json!({"a": true, "b": true, "c": false})
        );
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
