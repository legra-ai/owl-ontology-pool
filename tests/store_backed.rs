//! The worked example of `docs/reuse.md`: a pool over a store, with a
//! composite content identity and declarations that stay in the store.
//!
//! The store is a type parameter of the loader, as it is in a real
//! database, and the pool's type does not mention it: a stub keeps the
//! content identity and the header, nothing else. Declarations are read
//! through the loader each time a scope's context is built. It needs none
//! of this crate's Cargo features.

use std::{
    collections::BTreeMap,
    convert::Infallible,
    sync::{Arc, Mutex},
};

use futures_util::{StreamExt, stream, stream::BoxStream};
use iri_rfc3987::Iri;
use owl_ontology_pool::{
    ContentPool, FaultResponse, LoaderDeclarations, MemoryBudget, PoolConfig, SessionRegistry,
};
use owl_structural_model::{
    Axiom, ClassExpression, DeclarationContext, DeclarationLookupError, DocumentItem,
    DocumentLocation, DocumentSource, DocumentSummary, DocumentSyntax, Entity, EntityKind,
    EntityKinds, ImportIri, OntologyHandle, OntologyHeader, OntologyId, OntologyLoader,
    OntologyPool, OntologyRegistry, OpenedDocument, RegistryError,
};

// --- The store -----------------------------------------------------------

/// One graph at one immutable commit: the content identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct GraphAtCommit {
    commit: u64,
    graph: u64,
}

/// What the example needs of a store. A real one awaits storage here.
trait GraphStore: Send + Sync + 'static {
    /// The commit `graph` is at now.
    fn commit_of(&self, graph: u64) -> impl Future<Output = Option<u64>> + Send;
    /// The graphs `graph` imports.
    fn imports_of(&self, graph: u64) -> impl Future<Output = Vec<u64>> + Send;
    /// Whether `graph` declares `class`.
    fn declares(&self, graph: u64, class: &str) -> impl Future<Output = bool> + Send;
    /// The class `graph` declares, and the class it says is its superclass.
    fn body_of(&self, graph: u64) -> impl Future<Output = (String, Option<String>)> + Send;
}

// --- The loader ----------------------------------------------------------

/// The declarations of one stored graph: a reader of the store and the
/// graph's number. It lives as long as the scope's context that asked for
/// it, never on a stub.
struct GraphDeclarations<S> {
    store: Arc<S>,
    graph: u64,
}

impl<S: GraphStore> DeclarationContext for GraphDeclarations<S> {
    async fn declared_kinds(
        &self,
        entity: &Iri<String>,
    ) -> Result<EntityKinds, DeclarationLookupError> {
        let declared = self.store.declares(self.graph, entity.as_str()).await;
        Ok(if declared {
            EntityKinds::empty().with(EntityKind::Class)
        } else {
            EntityKinds::empty()
        })
    }
}

/// Reads ontologies from a store of any type `S`.
struct GraphLoader<S> {
    store: Arc<S>,
}

impl<S: GraphStore> GraphLoader<S> {
    fn graph(source: &DocumentSource) -> u64 {
        let name = source.location().iri().as_str();
        name.rsplit('/')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    }

    async fn header(&self, graph: u64) -> OntologyHeader {
        let imports = self.store.imports_of(graph).await;
        OntologyHeader::new(
            OntologyId::named(graph_iri(graph)),
            imports
                .into_iter()
                .map(|g| ImportIri::new(graph_iri(g)))
                .collect(),
        )
    }
}

impl<S: GraphStore> OntologyLoader for GraphLoader<S> {
    type Error = Infallible;
    // The store already identifies content: the fingerprint is the identity.
    type Fingerprint = GraphAtCommit;
    type Declarations = GraphDeclarations<S>;
    type Items<D: DeclarationContext + 'static> =
        BoxStream<'static, Result<DocumentItem, Infallible>>;

    async fn locate(&self, import: &ImportIri) -> Result<Option<DocumentSource>, Infallible> {
        let location = DocumentLocation::new(import.iri().clone());
        let source = DocumentSource::new(location, DocumentSyntax::StoredGraph);
        let known = self.store.commit_of(Self::graph(&source)).await.is_some();
        Ok(known.then_some(source))
    }

    async fn fingerprint(&self, source: &DocumentSource) -> Result<GraphAtCommit, Infallible> {
        let graph = Self::graph(source);
        let commit = self.store.commit_of(graph).await.unwrap_or(0);
        Ok(GraphAtCommit { commit, graph })
    }

    async fn summarize(
        &self,
        source: &DocumentSource,
    ) -> Result<DocumentSummary<GraphDeclarations<S>>, Infallible> {
        let header = self.header(Self::graph(source)).await;
        Ok(DocumentSummary::new(
            header,
            self.declarations(source).await?,
        ))
    }

    // The pool asks for this when it builds a scope's context. A reference
    // costs nothing to build, so the header is not read again.
    async fn declarations(
        &self,
        source: &DocumentSource,
    ) -> Result<GraphDeclarations<S>, Infallible> {
        Ok(GraphDeclarations {
            store: Arc::clone(&self.store),
            graph: Self::graph(source),
        })
    }

    async fn open<D: DeclarationContext + 'static>(
        &self,
        source: &DocumentSource,
        declarations: D,
    ) -> Result<OpenedDocument<Self::Items<D>>, Infallible> {
        let graph = Self::graph(source);
        let header = self.header(graph).await;
        let (class, superclass) = self.store.body_of(graph).await;
        let own = Axiom::declaration(Entity::class(class_iri(&class)));
        // The subclass axiom is typed from the imports closure, as the RDF
        // reverse mapping would require: the lookup runs when it is pulled.
        let typed = stream::once(async move {
            let superclass = class_iri(&superclass?);
            let kinds = declarations.declared_kinds(&superclass).await.ok()?;
            kinds.contains(EntityKind::Class).then(|| {
                DocumentItem::from(Axiom::sub_class_of(
                    ClassExpression::named(class_iri(&class)),
                    ClassExpression::named(superclass),
                ))
            })
        })
        .filter_map(std::future::ready);
        let body = stream::iter([DocumentItem::from(own)]).chain(typed).map(Ok);
        Ok(OpenedDocument::new(header, body.boxed()))
    }
}

// --- The pool and your own named types -----------------------------------

/// The pool: keyed by the composite identity, with stubs that keep no
/// declarations. The store's type does not appear.
type GraphPool = ContentPool<GraphAtCommit, LoaderDeclarations>;

/// The application's own configuration.
struct AppConfig {
    ontology_cache_mebibytes: u64,
}

impl PoolConfig for AppConfig {
    fn memory_budget(&self) -> MemoryBudget {
        MemoryBudget::mebibytes(self.ontology_cache_mebibytes)
    }
}

/// The application's own named type: a newtype that owns the pool and
/// hands out sessions. No trait of the contracts is implemented for it.
#[derive(Clone)]
struct OntologyCache(GraphPool);

impl OntologyCache {
    fn new(config: &AppConfig) -> Self {
        Self(GraphPool::from_config(config))
    }

    /// One session over `store`, sharing this cache's memory.
    fn session<S: GraphStore>(&self, store: &Arc<S>) -> SessionRegistry<GraphLoader<S>, GraphPool> {
        let loader = GraphLoader {
            store: Arc::clone(store),
        };
        SessionRegistry::new(self.0.clone(), loader)
    }
}

// --- Two stores of different types, for the tests -------------------------

fn graph_iri(graph: u64) -> Iri<String> {
    Iri::parse_owned(format!("http://example.org/graph/{graph}")).expect("IRI")
}

fn class_iri(name: &str) -> Iri<String> {
    Iri::parse_owned(name.to_owned()).expect("IRI")
}

/// (commit, imports, declared class, superclass) per graph.
type Graphs = BTreeMap<u64, (u64, Vec<u64>, String, Option<String>)>;

#[derive(Default)]
struct MemoryStore(Mutex<Graphs>);

/// A second store type over the same data, to show one pool serves both.
#[derive(Default)]
struct OtherStore(MemoryStore);

impl MemoryStore {
    /// Graph 1 imports graph 2 and says its class is a subclass of 2's.
    fn example() -> Self {
        let class = |graph: u64| format!("http://example.org/class/{graph}");
        let graphs = BTreeMap::from([
            (1, (7, vec![2], class(1), Some(class(2)))),
            (2, (7, vec![], class(2), None)),
        ]);
        Self(Mutex::new(graphs))
    }

    /// Write to `graph`: it moves to another commit.
    fn write(&self, graph: u64) {
        self.0.lock().unwrap().get_mut(&graph).unwrap().0 += 1;
    }
}

impl GraphStore for MemoryStore {
    async fn commit_of(&self, graph: u64) -> Option<u64> {
        tokio::task::yield_now().await;
        self.0.lock().unwrap().get(&graph).map(|stored| stored.0)
    }

    async fn imports_of(&self, graph: u64) -> Vec<u64> {
        self.0.lock().unwrap()[&graph].1.clone()
    }

    async fn declares(&self, graph: u64, class: &str) -> bool {
        tokio::task::yield_now().await;
        self.0.lock().unwrap()[&graph].2 == class
    }

    async fn body_of(&self, graph: u64) -> (String, Option<String>) {
        let stored = self.0.lock().unwrap()[&graph].clone();
        (stored.2, stored.3)
    }
}

impl GraphStore for OtherStore {
    fn commit_of(&self, graph: u64) -> impl Future<Output = Option<u64>> + Send {
        self.0.commit_of(graph)
    }

    fn imports_of(&self, graph: u64) -> impl Future<Output = Vec<u64>> + Send {
        self.0.imports_of(graph)
    }

    fn declares(&self, graph: u64, class: &str) -> impl Future<Output = bool> + Send {
        self.0.declares(graph, class)
    }

    fn body_of(&self, graph: u64) -> impl Future<Output = (String, Option<String>)> + Send {
        self.0.body_of(graph)
    }
}

/// Resolve graph 1 and read it; returns its handle and its axiom count.
async fn read_root<S: GraphStore>(
    session: &SessionRegistry<GraphLoader<S>, GraphPool>,
) -> (OntologyHandle<GraphAtCommit>, usize) {
    let resolution = session
        .resolve(&ImportIri::new(graph_iri(1)))
        .await
        .expect("resolves");
    let root = resolution
        .graph()
        .root_component()
        .members()
        .next()
        .expect("root")
        .clone();
    let mut items = session.items(&root).await.expect("readable");
    let mut axioms = 0;
    while let Some(item) = items.next().await {
        axioms += usize::from(item.expect("item").as_axiom().is_some());
    }
    drop(items);
    (root, axioms)
}

#[tokio::test]
async fn declarations_are_read_through_the_loader_and_no_stub_holds_the_store() {
    let cache = OntologyCache::new(&AppConfig {
        ontology_cache_mebibytes: 16,
    });
    assert_eq!(cache.0.fault_response(), FaultResponse::Report);
    let store = Arc::new(MemoryStore::example());
    let session = cache.session(&store);
    let (root, axioms) = read_root(&session).await;
    assert_eq!(
        axioms, 2,
        "its declaration, and the axiom typed by the import"
    );
    assert_eq!(
        root.content(),
        &GraphAtCommit {
            commit: 7,
            graph: 1
        }
    );
    let stats = cache.0.stats();
    assert_eq!((stats.loads(), stats.refused_loads()), (1, 0), "{stats}");

    // The pool still holds both stubs, and they hold no reader of the store.
    drop(session);
    assert_eq!(cache.0.contents().len(), 2);
    assert_eq!(Arc::strong_count(&store), 1);
}

#[tokio::test]
async fn one_pool_serves_loaders_over_stores_of_different_types() {
    let cache = OntologyCache::new(&AppConfig {
        ontology_cache_mebibytes: 16,
    });
    let first = cache.session(&Arc::new(MemoryStore::example()));
    let second = cache.session(&Arc::new(OtherStore(MemoryStore::example())));
    let (one, _) = read_root(&first).await;
    let (other, axioms) = read_root(&second).await;
    assert_eq!(
        one.content(),
        other.content(),
        "the same graph at the same commit"
    );
    assert_eq!(axioms, 2);
    let stats = cache.0.stats();
    assert_eq!((stats.loads(), stats.deduplicated()), (1, 2), "{stats}");
}

#[tokio::test]
async fn a_scope_over_a_graph_that_moved_to_another_commit_is_refused() {
    let cache = OntologyCache::new(&AppConfig {
        ontology_cache_mebibytes: 16,
    });
    let store = Arc::new(MemoryStore::example());
    let session = cache.session(&store);
    let (root, _) = read_root(&session).await;
    store.write(2);
    let Err(RegistryError::ContentChanged {
        expected, found, ..
    }) = session.declarations(&root).await
    else {
        panic!("the import is no longer the content the stub describes");
    };
    assert_eq!((expected.commit, found.commit), (7, 8));
    // Building a context decodes nothing, so nothing is counted as a load.
    let stats = cache.0.stats();
    assert_eq!((stats.loads(), stats.refused_loads()), (1, 0), "{stats}");
    // A pool refuses a context another pool built.
    let other = GraphPool::new(MemoryBudget::mebibytes(1));
    let context = other
        .declarations(session.loader(), &[])
        .await
        .expect("empty scope");
    let foreign = cache.0.items(session.loader(), &root, context).await;
    assert!(
        matches!(foreign, Err(RegistryError::Pool(_))),
        "{foreign:?}"
    );
}
