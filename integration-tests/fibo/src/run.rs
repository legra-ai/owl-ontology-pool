//! One measured run: resolve the closure, then read it in dependency order.

use std::{
    env, fmt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use owl_ontology_pool::{
    ContentReport, DocumentDigest, FileLocation, InProcessPool, LocalLoader, MemoryBudget,
    PoolSettings, PoolStats, SessionRegistry, XmlCatalog,
};
use owl_rdf_mapping::{Limits, MappingRefusals, RefusalTally};
use owl_structural_model::{DocumentItem, ImportIri, OntologyRegistry};

use crate::{
    FiboRelease, PeakRss, StubbingLoader,
    formats::{Formats, RdfFormat},
};

const FIBO_PREFIX: &str = "https://spec.edmcouncil.org/fibo/ontology/";

/// Where FIBO comes from, which document is the root, and the budget.
#[derive(Debug, Clone)]
pub struct RunConfig {
    cache: PathBuf,
    tree: Option<PathBuf>,
    root: String,
    budget: MemoryBudget,
}

impl RunConfig {
    /// Read `FIBO_DIR`, `FIBO_ROOT` (default `AboutFIBOProd.rdf`) and
    /// `FIBO_BUDGET_MIB` (default 4); download into `cache` otherwise.
    #[must_use]
    pub fn from_env(cache: &Path) -> Self {
        let budget = env::var("FIBO_BUDGET_MIB")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(4);
        Self {
            cache: cache.to_path_buf(),
            tree: env::var_os("FIBO_DIR").map(PathBuf::from),
            root: env::var("FIBO_ROOT").unwrap_or_else(|_| "AboutFIBOProd.rdf".to_owned()),
            budget: MemoryBudget::mebibytes(budget),
        }
    }
}

/// What the run measured.
#[derive(Debug)]
pub struct FiboRun {
    /// The pool's counters after resolution.
    pub after_resolve: PoolStats,
    /// The pool's counters at the end.
    pub after_scan: PoolStats,
    /// Every content of the pool, in content order.
    pub contents: Vec<ContentReport<DocumentDigest>>,
    /// Strongly connected components and how many are cycles.
    pub components: (usize, usize),
    /// `DivergentOntology` diagnostics.
    pub divergent: usize,
    /// Ontology annotations streamed in dependency order.
    pub annotations: u64,
    /// Axioms streamed in dependency order.
    pub axioms: u64,
    /// Time to resolve and to scan.
    pub times: (Duration, Duration),
    /// Imports answered with empty stand-ins.
    pub stubbed: Vec<String>,
    /// RDF mapping refusals by kind.
    pub refusals: RefusalTally,
    /// The process's peak resident set size.
    pub peak_rss: Option<PeakRss>,
}

impl FiboRun {
    fn format<T: Default>(refusals: &MappingRefusals, limits: Limits) -> RdfFormat<T> {
        RdfFormat::new(T::default())
            .with_refusals(refusals.clone())
            .with_limits(limits)
    }

    /// Run the measurement.
    ///
    /// # Errors
    ///
    /// Returns a description of the first failure.
    pub async fn execute(config: RunConfig) -> Result<Self, String> {
        let tree = match config.tree {
            Some(tree) => tree,
            None => FiboRelease::PINNED
                .checkout(&config.cache)
                .map_err(|error| error.to_string())?,
        };
        let catalog = XmlCatalog::load(&tree.join("catalog-v001.xml"))
            .await
            .map_err(|error| error.to_string())?;
        let refusals = RefusalTally::default();
        let skip = MappingRefusals::Skip(refusals.clone());
        // This run reads one ontology after the other, so each gets all of it.
        let limits = Limits::within(config.budget);
        let formats: Formats = (
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
            Self::format(&skip, limits),
            Self::format(&skip, limits),
            Self::format(&skip, limits),
            Self::format(&skip, limits),
        );
        let inner = LocalLoader::reading(formats).catalog(catalog).build();
        let stubs = config.cache.join("fibo-stubs");
        let loader = StubbingLoader::new(inner, stubs);
        let pool = InProcessPool::from_config(&PoolSettings::for_tests(config.budget));
        let registry = SessionRegistry::builder(pool.clone(), loader).build();
        let root = FileLocation::try_from_path(&tree.join(&config.root))
            .and_then(|file| file.location())
            .map_err(|error| error.to_string())?;
        let root = ImportIri::new(root.iri().clone());

        let started = Instant::now();
        let resolution = registry.resolve(&root).await.map_err(|e| e.to_string())?;
        let resolved = started.elapsed();
        let after_resolve = pool.stats();

        let started = Instant::now();
        let (mut annotations, mut axioms) = (0, 0);
        let mut components = (0, 0);
        for component in resolution.graph().components_in_dependency_order() {
            components.0 += 1;
            components.1 += usize::from(component.is_cycle());
            for handle in component.members() {
                let mut stream = registry.items(handle).await.map_err(|e| e.to_string())?;
                while let Some(item) = stream.next().await {
                    match item.map_err(|e| e.to_string())? {
                        DocumentItem::OntologyAnnotation(_) => annotations += 1,
                        DocumentItem::Axiom(_) => axioms += 1,
                    }
                }
            }
        }
        let scanned = started.elapsed();
        Ok(Self {
            after_resolve,
            after_scan: pool.stats(),
            contents: pool.contents(),
            components,
            divergent: resolution.diagnostics().len(),
            annotations,
            axioms,
            times: (resolved, scanned),
            stubbed: registry.loader().stubbed().into_iter().collect(),
            refusals,
            peak_rss: PeakRss::now().ok(),
        })
    }

    /// The approximate size of the whole closure.
    #[must_use]
    pub fn closure_bytes(&self) -> u64 {
        self.contents.iter().map(|c| c.size().get()).sum()
    }
}

impl fmt::Display for FiboRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "FIBO {} through owl-ontology-pool",
            FiboRelease::PINNED.tag
        )?;
        writeln!(
            f,
            "ontologies {} ({} stubbed), components {} ({} cycles), divergent {}",
            self.contents.len(),
            self.stubbed.len(),
            self.components.0,
            self.components.1,
            self.divergent
        )?;
        writeln!(
            f,
            "closure ~{:.1} MiB, ontology annotations streamed {}, axioms streamed {}, \
             mapping refusals {}",
            self.closure_bytes() as f64 / 1_048_576.0,
            self.annotations,
            self.axioms,
            self.refusals.total()
        )?;
        writeln!(f, "resolve {:?}: {}", self.times.0, self.after_resolve)?;
        writeln!(f, "scan    {:?}: {}", self.times.1, self.after_scan)?;
        if let Some(rss) = self.peak_rss {
            writeln!(f, "peak RSS {:.1} MiB", rss.mebibytes())?;
        }
        for (kind, count) in self.refusals.by_kind() {
            writeln!(f, "  refused {count:>7}  {kind}")?;
        }
        writeln!(f, "loads reloads   size KiB  ontology")?;
        for content in &self.contents {
            let iri = content
                .id()
                .ontology_iri()
                .map_or("(anonymous)", |iri| iri.as_str());
            writeln!(
                f,
                "{:>5} {:>7} {:>10.1}  {}",
                content.loads(),
                content.reloads(),
                content.size().get() as f64 / 1024.0,
                iri.strip_prefix(FIBO_PREFIX).unwrap_or(iri)
            )?;
        }
        Ok(())
    }
}
