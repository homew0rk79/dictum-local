use anyhow::{ensure, Result};
use rusqlite::{params, Connection, TransactionBehavior};

use crate::store::Store;

use super::{matcher::key, validate, Draft, Entry};

pub fn list(store: &Store) -> Result<Vec<Entry>> {
    read_entries(&store.connection()?)
}

fn read_entries(connection: &Connection) -> Result<Vec<Entry>> {
    let mut statement = connection.prepare(
        "SELECT d.id,d.term,d.note,d.enabled,d.source,d.created_at,d.contextual,v.variant
         FROM dictionary d LEFT JOIN vocabulary_variant v ON v.term_id=d.id
         ORDER BY d.term COLLATE NOCASE,d.id,v.id",
    )?;
    let mut rows = statement.query([])?;
    let mut entries: Vec<Entry> = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        if entries.last().is_none_or(|entry| entry.id != id) {
            entries.push(Entry {
                id,
                term: row.get(1)?,
                variants: Vec::new(),
                note: row.get(2)?,
                enabled: row.get(3)?,
                source: row.get(4)?,
                created_at: row.get(5)?,
                contextual: row.get(6)?,
            });
        }
        if let Some(variant) = row.get(7)? {
            entries
                .last_mut()
                .expect("entry for row")
                .variants
                .push(variant);
        }
    }
    Ok(entries)
}

pub fn save(store: &Store, draft: &Draft) -> Result<Entry> {
    let mut connection = store.connection()?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Draft {
        id,
        term,
        variants,
        note,
        enabled,
        contextual,
    } = validate(draft, &read_entries(&tx)?)?;
    let (id, source, created_at) = match id {
        Some(id) => tx.query_row(
            "UPDATE dictionary SET term=?1,note=?2,enabled=?3,contextual=?4 WHERE id=?5
             RETURNING id,source,created_at",
            params![term, note, enabled, contextual, id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?,
        None => tx.query_row(
            "INSERT INTO dictionary(term,note,enabled,contextual,created_at) VALUES(?1,?2,?3,?4,unixepoch())
             RETURNING id,source,created_at",
            params![term, note, enabled, contextual],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?,
    };
    tx.execute("DELETE FROM vocabulary_variant WHERE term_id=?1", [id])?;
    for variant in &variants {
        tx.execute(
            "INSERT INTO vocabulary_variant(term_id,variant,norm) VALUES(?1,?2,?3)",
            params![id, variant, key(variant)],
        )?;
    }
    tx.commit()?;
    Ok(Entry {
        id,
        term,
        variants,
        note,
        enabled,
        contextual,
        source,
        created_at,
    })
}

pub fn delete(store: &Store, id: i64) -> Result<()> {
    store.remove_dictionary(id)
}

pub fn toggle(store: &Store, id: i64, enabled: bool) -> Result<()> {
    let updated = store.connection()?.execute(
        "UPDATE dictionary SET enabled=?1 WHERE id=?2",
        params![enabled, id],
    )?;
    ensure!(updated != 0, "vocabulary entry does not exist");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::VocabError;

    #[test]
    fn saves_edits_toggles_and_deletes_vocabulary() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::in_directory(&dir).unwrap();
        store.add_dictionary("Tauri", "auto").unwrap();
        let legacy = list(&store).unwrap().pop().unwrap();
        let mut draft = Draft {
            id: Some(legacy.id),
            term: "Taurí".into(),
            variants: vec!["táury".into(), "TAURY".into(), "tauree".into()],
            note: "Dev tooling".into(),
            enabled: true,
            contextual: true,
        };
        let saved = save(&store, &draft).unwrap();
        assert_eq!(saved.variants, ["táury", "tauree"]);
        assert_eq!((saved.id, saved.created_at), (legacy.id, legacy.created_at));
        assert_eq!(saved.source, "auto");
        assert_eq!(list(&store).unwrap(), [saved]);

        draft.variants = vec!["tauree".into()];
        save(&store, &draft).unwrap();
        toggle(&store, legacy.id, false).unwrap();
        let entry = list(&store).unwrap().pop().unwrap();
        assert_eq!(entry.variants, ["tauree"]);
        assert_eq!(entry.note, "Dev tooling");
        assert!(!entry.enabled && entry.contextual);

        delete(&store, legacy.id).unwrap();
        assert!(list(&store).unwrap().is_empty());
        draft.id = None;
        assert_eq!(save(&store, &draft).unwrap().variants, ["tauree"]);
        let entry = list(&store).unwrap().pop().unwrap();
        assert!(entry.contextual);
        draft.id = Some(entry.id);
        draft.contextual = false;
        save(&store, &draft).unwrap();
        assert!(!list(&store).unwrap()[0].contextual);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejected_edit_leaves_the_stored_entry_intact() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::in_directory(&dir).unwrap();
        let mut draft = Draft {
            term: "Claude Code".into(),
            variants: vec!["cloud code".into()],
            enabled: true,
            ..Draft::default()
        };
        let first = save(&store, &draft).unwrap();
        draft.term = "Tauri".into();
        draft.variants = vec!["tauree".into()];
        let second = save(&store, &draft).unwrap();
        draft.id = Some(second.id);
        draft.contextual = true;
        draft.variants = vec!["Cloud-Code".into()];
        let error = save(&store, &draft).unwrap_err();
        assert!(matches!(error.downcast_ref::<VocabError>(),
            Some(VocabError::VariantTaken { other, .. }) if other == "Claude Code"));
        assert_eq!(list(&store).unwrap(), [first, second]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
