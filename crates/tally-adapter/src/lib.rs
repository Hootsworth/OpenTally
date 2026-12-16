//! Protocol-independent Tally adapter interface, capability model, and safe endpoint config.

pub mod capabilities;
pub mod config;
pub mod traits;

pub use capabilities::{CapabilitySet, TallyReleaseProfile};
pub use config::EndpointConfig;
pub use traits::{
    AdapterFormat, ConnectionTestResult, ImportResponseSummary, PreparedPayload,
    ResponseOutcomeKind, TallyAdapter,
};
