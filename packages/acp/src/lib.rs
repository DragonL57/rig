//! The Agent Client Protocol's messages as its specification types them (ARCHITECTURE.md L11):
//! the types flowapi makes at build time from the schemas in `schema/` (build.rs), v1 and v2.
//! What rig sends an editor is built from them, so it follows the specification. Where flowapi
//! cannot type a definition yet, the type is written by hand beside them (`elicitation`), and a
//! test holds it to the same schemas.

// S5: this crate calls no operating system, so the compiler holds it to no `unsafe`.
#![forbid(unsafe_code)]

mod elicitation;

pub use elicitation::{
    CreateElicitationRequest, CreateElicitationResponse, ElicitationContentValue, ElicitationMode,
    ElicitationScope,
};

pub use generated::{v1, v2};

/// The two versions as flowapi prints them, under one `expect`: rig cannot reword the generator's
/// output.
#[expect(
    clippy::large_enum_variant,
    clippy::cast_possible_truncation,
    clippy::lossy_float_literal,
    reason = "flowapi's output for the whole schema: its unions sized as the specification has \
              them, and its `Integer` casting an `f64` only inside the range it checks first"
)]
mod generated {
    /// ACP v1: the stable protocol, `protocolVersion` 1.
    pub mod v1 {
        include!(concat!(env!("OUT_DIR"), "/acp_v1.rs"));
    }

    /// ACP v2, its unstable schema: the stable protocol and the drafts rig serves.
    pub mod v2 {
        include!(concat!(env!("OUT_DIR"), "/acp_v2.rs"));
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
