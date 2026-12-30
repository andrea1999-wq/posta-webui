//! What whoever manages the server decides for everybody's signatures: the signatures themselves, and the details of the people. Encrypted.
use super::*;
use crate::office::{OfficeSignature, People};

const SIGNATURES: &str = "signatures";
const PEOPLE: &str = "people";

impl Archivio {
    /// What can't be read is an error, not an empty list: writing over it would lose everything.
    fn office<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> Esito<T> {
        let b: Option<Vec<u8>> = self.db().query_row("SELECT data FROM office WHERE name = ?", [name], |r| r.get(0)).optional()?;
        let Some(b) = b else { return Ok(T::default()) };
        serde_json::from_slice(&crypto::decifra(&self.chiavi.credenziali, &b, &format!("office:{name}"))?).map_err(|e| Errore::Interno(e.to_string()))
    }
    fn save_office(&self, name: &str, x: &impl serde::Serialize) -> Esito<()> {
        let b = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(x).map_err(|e| Errore::Interno(e.to_string()))?, &format!("office:{name}"));
        self.esegui("INSERT INTO office VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET data = excluded.data", params![name, b]).map(drop)
    }
    /// In the order they are tried.
    pub fn office_signatures(&self) -> Esito<Vec<OfficeSignature>> { self.office(SIGNATURES) }
    /// Two managers changing them together don't lose each other's work.
    pub fn change_office_signatures<T>(&self, f: impl FnOnce(&mut Vec<OfficeSignature>) -> Esito<T>) -> Esito<T> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = self.office_signatures()?;
        let r = f(&mut l)?;
        self.save_office(SIGNATURES, &l)?;
        Ok(r)
    }
    pub fn office_people(&self) -> Esito<People> { self.office(PEOPLE) }
    pub fn save_office_people(&self, p: &People) -> Esito<()> { self.save_office(PEOPLE, p) }
}
