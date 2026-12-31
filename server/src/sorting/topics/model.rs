//! The model that learns from the mail as it goes by.
use super::*;

/// FNV-1a. What was learned stays on disk: it must give the same number forever, which the standard library doesn't promise.
pub(crate) fn hash(p: &str) -> u32 {
    let h = p.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    (h ^ (h >> 32)) as u32
}

/// Multinomial Bayes over the same clues as the spam filter. The class with an empty name is "none".
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Model {
    #[serde(rename = "classi")]
    pub(super) classes: Vec<String>,
    #[serde(rename = "quanti")]
    pub(super) how_many: Vec<f32>,
    #[serde(rename = "parole")]
    pub(super) words: HashMap<u32, Vec<(u16, f32)>>,
}

impl Model {
    pub(super) fn words_of(r: &Summary) -> Vec<u32> {
        spam::hints(r).iter().map(|p| hash(p)).chain([hash(&format!("v:{}", domain(r)))]).collect()
    }
    /// With a negative weight it forgets.
    pub(super) fn learn(&mut self, class: &str, words: &[u32], weight: f32) {
        let c = self.classes.iter().position(|x| x == class).unwrap_or_else(|| {
            self.classes.push(class.into());
            self.how_many.push(0.0);
            self.classes.len() - 1
        });
        self.how_many[c] = (self.how_many[c] + weight).max(0.0);
        for p in words {
            let l = self.words.entry(*p).or_default();
            match l.iter_mut().find(|x| x.0 as usize == c) {
                Some(x) => x.1 = (x.1 + weight).max(0.0),
                None if weight > 0.0 => l.push((c as u16, weight)),
                None => {}
            }
        }
        if self.words.len() > MAX_WORDS + MAX_WORDS / 4 {
            self.trim_text()
        }
    }
    pub(super) fn weight(l: &[(u16, f32)]) -> f32 {
        l.iter().map(|x| x.1).sum()
    }
    /// The rarest words say the least and take most of the room.
    pub(super) fn trim_text(&mut self) {
        let mut weights: Vec<f32> = self.words.values().map(|l| Self::weight(l)).collect();
        weights.sort_unstable_by(f32::total_cmp);
        let threshold = weights[weights.len() - MAX_WORDS];
        self.words.retain(|_, l| Self::weight(l) > threshold);
        self.words.shrink_to_fit();
    }
    pub(super) fn forget(&mut self, class: &str) {
        let Some(c) = self.classes.iter().position(|x| x == class) else { return };
        // Its number stays taken, by a name nobody has.
        (self.classes[c], self.how_many[c]) = ("-".into(), 0.0);
        self.words.retain(|_, l| {
            l.retain(|x| x.0 as usize != c);
            !l.is_empty()
        });
    }
    pub(super) fn predict(&self, words: &[u32]) -> Option<&str> {
        let total: f32 = self.how_many.iter().sum();
        let known: Vec<(f32, &Vec<(u16, f32)>)> = words
            .iter()
            .filter_map(|p| self.words.get(p))
            .map(|w| (Self::weight(w), w))
            // Seen only once a word says nothing yet.
            .filter(|x| x.0 >= 2.0)
            .map(|(p, w)| (p / total, w))
            .collect();
        if known.len() < 3 {
            return None;
        }
        let how_many = |w: &[(u16, f32)], c: usize| w.iter().find(|x| x.0 as usize == c).map_or(0.0, |x| x.1);
        let mut l: Vec<(usize, f32)> = self
            .how_many
            .iter()
            .enumerate()
            .filter(|(_, q)| **q >= 3.0)
            .map(|(c, q)| {
                // Against how common the word is everywhere: with a fixed floor the categories with few messages would take all the rest.
                let s: f32 = known.iter().map(|(p, w)| ((how_many(w, c) + 2.0 * p) / ((q + 2.0) * p)).ln()).sum();
                // The words of a message go together: counted in full they would always give certainties.
                (c, (q / total).ln() + s * 0.35)
            })
            .collect();
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (first, height) = *l.first()?;
        let p = 1.0 / l.iter().map(|x| (x.1 - height).exp()).sum::<f32>();
        // Most of its words must have been seen there: being unlike everything else isn't enough.
        let own_words = known.iter().filter(|(_, w)| how_many(w, first) >= 1.0).count();
        (!self.classes[first].is_empty() && p >= SAFE && own_words * 3 >= known.len() * 2)
            .then(|| self.classes[first].as_str())
    }
}
