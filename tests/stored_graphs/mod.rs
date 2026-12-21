//! An in-memory stand-in for a graph store, and a loader over it.
//!
//! An ontology here is not a file: it is a named graph at a commit, read
//! through lookups. Its content identity is the pair (commit, graph), a
//! composite that is neither a digest nor 32 bytes long, and its
//! declarations are looked up in the store instead of being held on the
//! pool's stubs.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use futures_util::{StreamExt, stream, stream::BoxStream};
use iri_rfc3987::Iri;
use owl_structural_model::{
    Annotation, AnnotationValue, Axiom, ClassExpression, DeclarationContext,
    DeclarationLookupError, DocumentItem, DocumentLocation, DocumentSource, DocumentSummary,
    DocumentSyntax, Entity, EntityKind, EntityKinds, ImportIri, OntologyHeader, OntologyId,
    OntologyLoader, OpenedDocument,
};

pub const EX: &str = "http://example.org/";

pub fn iri(suffix: &str) -> Iri<String> {
    Iri::parse_owned(format!("{EX}{suffix}")).expect("IRI")
}

/// One graph at one immutable commit: the pool's content identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphAtCommit {
    pub commit: [u8; 36],
    pub graph: [u8; 32],
}

/// What the store holds for one graph.
#[derive(Debug, Clone, Default)]
pub struct StoredGraph {
    pub commit: u8,
    pub imports: Vec<&'static str>,
    /// Classes the graph declares, as IRI suffixes.
    pub classes: Vec<String>,
    /// IRIs the graph says are superclasses of its first class. The axiom
    /// is read only when the IRI is declared a class somewhere in the
    /// imports closure, as the RDF reverse mapping would require.
    pub uses: Vec<&'static str>,
}

#[derive(Debug, Default)]
pub struct Store {
    // bounded: test data.
    graphs: Mutex<BTreeMap<&'static str, StoredGraph>>,
    pub lookups: AtomicUsize,
}

impl Store {
    pub fn put(&self, name: &'static str, graph: StoredGraph) {
        self.graphs.lock().unwrap().insert(name, graph);
    }

    /// Move `name` to a new commit, as a write to the store would.
    pub fn commit(&self, name: &'static str) {
        self.graphs.lock().unwrap().get_mut(name).unwrap().commit += 1;
    }

    fn graph(&self, name: &str) -> Option<StoredGraph> {
        self.graphs.lock().unwrap().get(name).cloned()
    }

    /// One asynchronous lookup: is `entity` declared a class in `name`?
    async fn declared_kinds(&self, name: &str, entity: &Iri<String>) -> EntityKinds {
        tokio::task::yield_now().await;
        self.lookups.fetch_add(1, Ordering::Relaxed);
        let declared = self.graph(name).is_some_and(|graph| {
            graph
                .classes
                .iter()
                .any(|class| iri(class).as_str() == entity.as_str())
        });
        if declared {
            EntityKinds::empty().with(EntityKind::Class)
        } else {
            EntityKinds::empty()
        }
    }
}

/// The declarations of one stored graph: a reference to the store. Its
/// size does not depend on the graph.
#[derive(Debug, Clone)]
pub struct StoredDeclarations {
    store: Arc<Store>,
    graph: String,
}

impl DeclarationContext for StoredDeclarations {
    async fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> Result<EntityKinds, DeclarationLookupError> {
        Ok(self.store.declared_kinds(&self.graph, entity).await)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("graph {0} is not in the store")]
pub struct MissingGraph(String);

/// Reads ontologies from the store. No file, no parser.
#[derive(Debug)]
pub struct GraphLoader {
    pub store: Arc<Store>,
    pub summaries: AtomicUsize,
    pub opens: AtomicUsize,
}

impl GraphLoader {
    pub fn new(store: &Arc<Store>) -> Self {
        Self {
            store: Arc::clone(store),
            summaries: AtomicUsize::new(0),
            opens: AtomicUsize::new(0),
        }
    }

    fn name(source: &DocumentSource) -> String {
        source
            .location()
            .iri()
            .as_str()
            .trim_start_matches(EX)
            .to_owned()
    }

    fn stored(&self, source: &DocumentSource) -> Result<(String, StoredGraph), MissingGraph> {
        let name = Self::name(source);
        let graph = self.store.graph(&name);
        graph
            .map(|graph| (name.clone(), graph))
            .ok_or(MissingGraph(name))
    }

    fn header(name: &str, graph: &StoredGraph) -> OntologyHeader {
        OntologyHeader::new(
            OntologyId::named(iri(name)),
            graph
                .imports
                .iter()
                .map(|import| ImportIri::new(iri(import)))
                .collect(),
        )
    }
}

impl OntologyLoader for GraphLoader {
    type Error = MissingGraph;
    type Fingerprint = GraphAtCommit;
    type Declarations = StoredDeclarations;
    type Items<D: DeclarationContext + 'static> =
        BoxStream<'static, Result<DocumentItem, MissingGraph>>;

    async fn locate(&self, import: &ImportIri) -> Result<Option<DocumentSource>, MissingGraph> {
        let location = DocumentLocation::new(import.iri().clone());
        let source = DocumentSource::new(location, DocumentSyntax::StoredGraph);
        Ok(self.stored(&source).is_ok().then_some(source))
    }

    async fn fingerprint(&self, source: &DocumentSource) -> Result<GraphAtCommit, MissingGraph> {
        let (name, stored) = self.stored(source)?;
        let mut graph = [0; 32];
        for (slot, byte) in graph.iter_mut().zip(name.bytes()) {
            *slot = byte;
        }
        Ok(GraphAtCommit {
            commit: [stored.commit; 36],
            graph,
        })
    }

    async fn summarize(
        &self,
        source: &DocumentSource,
    ) -> Result<DocumentSummary<StoredDeclarations>, MissingGraph> {
        self.summaries.fetch_add(1, Ordering::Relaxed);
        let (name, stored) = self.stored(source)?;
        let declarations = StoredDeclarations {
            store: Arc::clone(&self.store),
            graph: name.clone(),
        };
        Ok(DocumentSummary::new(
            Self::header(&name, &stored),
            declarations,
        ))
    }

    async fn open<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<D>>, MissingGraph> {
        self.opens.fetch_add(1, Ordering::Relaxed);
        let (name, stored) = self.stored(source)?;
        let header = Self::header(&name, &stored);
        let own = stored.classes.clone();
        let first = own.first().cloned();
        let label = Annotation::new(
            iri("label"),
            AnnotationValue::Iri(iri(&format!("{name}-label"))),
        );
        // An axiom, then the ontology annotation, then the rest: a stored
        // graph has no reason to put annotations first.
        let declared = own
            .into_iter()
            .map(|class| DocumentItem::from(Axiom::declaration(Entity::class(iri(&class)))));
        let mut leading: Vec<DocumentItem> = declared.collect();
        leading.insert(leading.len().min(1), DocumentItem::from(label));
        let declarations = Arc::new(declarations);
        let typed = stream::iter(stored.uses).filter_map(move |used| {
            let (declarations, first) = (Arc::clone(&declarations), first.clone());
            async move {
                let used = iri(used);
                let kinds = declarations.declared_kinds(&used).await.ok()?;
                let first = first?;
                kinds.contains(EntityKind::Class).then(|| {
                    DocumentItem::from(Axiom::sub_class_of(
                        ClassExpression::named(iri(&first)),
                        ClassExpression::named(used),
                    ))
                })
            }
        });
        let body = stream::iter(leading).chain(typed).map(Ok).boxed();
        Ok(OpenedDocument::new(header, body))
    }
}
