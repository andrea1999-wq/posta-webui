//! The model that learns from the mail as it goes by.
use super::*;

/// FNV-1a. What was learned stays on disk: it must give the same number forever, which the standard library doesn't promise.
pub(super) fn conta(p: &str) -> u32 { let h = p.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)); (h ^ (h >> 32)) as u32 }

/// Multinomial Bayes over the same clues as the spam filter. The class with an empty name is "none".
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Modello { pub(super) classi: Vec<String>, pub(super) quanti: Vec<f32>, pub(super) parole: HashMap<u32, Vec<(u16, f32)>> }

impl Modello {
    pub(super) fn parole_di(r: &Riepilogo) -> Vec<u32> { spam::indizi(r).iter().map(|p| conta(p)).chain([conta(&format!("v:{}", dominio(r)))]).collect() }
    /// With a negative weight it forgets.
    pub(super) fn impara(&mut self, classe: &str, parole: &[u32], peso: f32) {
        let c = self.classi.iter().position(|x| x == classe).unwrap_or_else(|| { self.classi.push(classe.into()); self.quanti.push(0.0); self.classi.len() - 1 });
        self.quanti[c] = (self.quanti[c] + peso).max(0.0);
        for p in parole {
            let l = self.parole.entry(*p).or_default();
            match l.iter_mut().find(|x| x.0 as usize == c) { Some(x) => x.1 = (x.1 + peso).max(0.0), None if peso > 0.0 => l.push((c as u16, peso)), None => {} }
        }
        if self.parole.len() > MAX_PAROLE + MAX_PAROLE / 4 { self.asciuga() }
    }
    pub(super) fn peso(l: &[(u16, f32)]) -> f32 { l.iter().map(|x| x.1).sum() }
    /// The rarest words say the least and take most of the room.
    pub(super) fn asciuga(&mut self) {
        let mut pesi: Vec<f32> = self.parole.values().map(|l| Self::peso(l)).collect();
        pesi.sort_unstable_by(f32::total_cmp);
        let soglia = pesi[pesi.len() - MAX_PAROLE];
        self.parole.retain(|_, l| Self::peso(l) > soglia);
        self.parole.shrink_to_fit();
    }
    pub(super) fn dimentica(&mut self, classe: &str) {
        let Some(c) = self.classi.iter().position(|x| x == classe) else { return };
        // Its number stays taken, by a name nobody has.
        (self.classi[c], self.quanti[c]) = ("-".into(), 0.0);
        self.parole.retain(|_, l| { l.retain(|x| x.0 as usize != c); !l.is_empty() });
    }
    pub(super) fn dice(&self, parole: &[u32]) -> Option<&str> {
        let tutti: f32 = self.quanti.iter().sum();
        let note: Vec<(f32, &Vec<(u16, f32)>)> = parole.iter().filter_map(|p| self.parole.get(p)).map(|w| (Self::peso(w), w))
            // Seen only once a word says nothing yet.
            .filter(|x| x.0 >= 2.0).map(|(p, w)| (p / tutti, w)).collect();
        if note.len() < 3 { return None }
        let quante = |w: &[(u16, f32)], c: usize| w.iter().find(|x| x.0 as usize == c).map_or(0.0, |x| x.1);
        let mut l: Vec<(usize, f32)> = self.quanti.iter().enumerate().filter(|(_, q)| **q >= 3.0).map(|(c, q)| {
            // Against how common the word is everywhere: with a fixed floor the categories with few messages would take all the rest.
            let s: f32 = note.iter().map(|(p, w)| ((quante(w, c) + 2.0 * p) / ((q + 2.0) * p)).ln()).sum();
            // The words of a message go together: counted in full they would always give certainties.
            (c, (q / tutti).ln() + s * 0.35)
        }).collect();
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (primo, alto) = *l.first()?;
        let p = 1.0 / l.iter().map(|x| (x.1 - alto).exp()).sum::<f32>();
        // Most of its words must have been seen there: being unlike everything else isn't enough.
        let sue = note.iter().filter(|(_, w)| quante(w, primo) >= 1.0).count();
        (!self.classi[primo].is_empty() && p >= SICURO && sue * 3 >= note.len() * 2).then(|| self.classi[primo].as_str())
    }
}
