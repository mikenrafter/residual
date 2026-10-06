// @component: structure-definition-lexicon
//! Lexicon schema — terms (+ aliases).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Term {
    pub term: String,
    pub definition: String,
    pub domain: String,
    pub aliases: String,
}
