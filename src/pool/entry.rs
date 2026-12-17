//! One content's stub and its decoded copies.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use owl_structural_model::{DeclarationFacts, OntologyHeader, OntologyId};

use super::{ContextIdentity, decoding::Decoding};

/// The pool's record of one content. The stub (identity, header, summary
/// facts, pins) outlives eviction; so do the counters of each decoding.
#[derive(Debug)]
pub(super) struct Entry {
    id: OntologyId,
    header: Option<OntologyHeader>,
    facts: Arc<DeclarationFacts>,
    pins: Arc<AtomicUsize>,
    // bounded: one per distinct declaration context this content was read
    // under (one for context-insensitive syntaxes).
    decodings: HashMap<Option<ContextIdentity>, Decoding>,
}

impl Entry {
    /// A stub with nothing decoded.
    pub(super) fn stub(id: OntologyId) -> Self {
        Self {
            id,
            header: None,
            facts: Arc::default(),
            pins: Arc::default(),
            decodings: HashMap::new(),
        }
    }

    pub(super) fn id(&self) -> &OntologyId {
        &self.id
    }

    /// The header recorded at admission, once summarized.
    pub(super) fn header(&self) -> Option<&OntologyHeader> {
        self.header.as_ref()
    }

    pub(super) fn facts(&self) -> &Arc<DeclarationFacts> {
        &self.facts
    }

    /// Record what the loader's summary read.
    pub(super) fn summarize(&mut self, header: OntologyHeader, facts: DeclarationFacts) {
        self.header = Some(header);
        self.facts = Arc::new(facts);
    }

    pub(super) fn pins(&self) -> &Arc<AtomicUsize> {
        &self.pins
    }

    pub(super) fn is_pinned(&self) -> bool {
        self.pins.load(Ordering::Acquire) > 0
    }

    /// The decoding under `context`, created empty on first use.
    pub(super) fn decoding(&mut self, context: Option<ContextIdentity>) -> &mut Decoding {
        self.decodings.entry(context).or_default()
    }

    pub(super) fn decoding_mut(
        &mut self,
        context: Option<ContextIdentity>,
    ) -> Option<&mut Decoding> {
        self.decodings.get_mut(&context)
    }

    pub(super) fn decodings(&self) -> impl Iterator<Item = (Option<ContextIdentity>, &Decoding)> {
        self.decodings
            .iter()
            .map(|(context, decoding)| (*context, decoding))
    }

    /// Whether any decoding is resident.
    pub(super) fn is_resident(&self) -> bool {
        self.decodings
            .values()
            .any(|decoding| decoding.axioms().is_some())
    }
}
