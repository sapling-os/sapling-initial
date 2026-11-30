use crate::graft::{SemanticVersion, Source};

mod network_version_provider;
pub use network_version_provider::NetworkVersionProvider;

mod downloader;
pub use downloader::{
    FetchOptions, FetchedKind, FetchedSource, fetch_sources, resolve_package_version, resolve_available_version
};

// I did it this way to make tests easier to write in the future.
// Will I bother writing those tests? no. Do I maybe regret this? Yes.
// Is it too late to change? No. Am I going to change it? Also no.
pub trait VersionProvider {
    fn available_versions(
        &mut self,
        package: &str,
        sources: &[Source],
    ) -> Result<Vec<SemanticVersion>, String>;
}

pub enum VersionProviderError {
    Network {
        package: String,
        source: String,
        message: String,
    },
    NoUsableSource {
        package: String,
    },
    Parse {
        package: String,
        message: String,
    },
}
